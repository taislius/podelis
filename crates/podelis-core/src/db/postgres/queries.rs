//! PostgreSQL: catalog, details and session queries.

use super::super::activity::{Activity, SLOW_STATEMENTS, SlowStatementRow};
use super::super::catalog::{ColumnRow, TableRow};
use super::super::details::{ForeignKey, IndexInfo};
use super::super::*;
use sqlx::{AssertSqlSafe, Row};
use sqlx::PgPool;

/// Stops a session's running query: for the activity monitor's stop and for
/// cancelling our own (one statement, so the two can't drift apart).
const CANCEL_BACKEND: &str = "SELECT pg_cancel_backend($1)";

use super::cells::pg_cell;
use super::DriverConnection;
use super::super::dialect::Scan;

type PgActivityRow = (String, String, String, String, String, Option<i64>, String, String, String);

/// Which materialized views (`pg_class` as `$c`, `c` if not said) the
/// user may see: as `information_schema.tables` decides for tables and
/// views, which leaves them out (owned, or some privilege on it or a
/// column of it).
macro_rules! matview_visible {
    () => {
        matview_visible!("c")
    };
    ($c:literal) => {
        concat!(
            "(pg_has_role(", $c, ".relowner, 'USAGE') \
              OR has_table_privilege(", $c, ".oid, 'SELECT, INSERT, UPDATE, DELETE, TRUNCATE, REFERENCES, TRIGGER') \
              OR has_any_column_privilege(", $c, ".oid, 'SELECT, INSERT, UPDATE, REFERENCES'))"
        )
    };
}

pub(in crate::db) async fn column_rows(db: &Database, system: bool) -> Result<Vec<ColumnRow>> {
    let Pool::Postgres(p) = &db.0.pool else { unreachable!("engine matches pool") };
    let rows: Vec<ColumnRow> = {
        sqlx::query_as(concat!(
            "SELECT s, t, col, ty, nul, k FROM (
                     SELECT c.table_schema::text, c.table_name::text, c.column_name::text,
                            c.udt_name::text || CASE
                                WHEN c.character_maximum_length IS NOT NULL
                                    THEN '(' || c.character_maximum_length || ')'
                                WHEN c.udt_name = 'numeric' AND c.numeric_precision IS NOT NULL
                                    THEN '(' || c.numeric_precision || ',' || c.numeric_scale || ')'
                                ELSE '' END,
                            c.is_nullable::text,
                            CASE WHEN pk.column_name IS NULL THEN '' ELSE 'PRI' END
                            -- A generated column's kind: 18's may be virtual.
                            -- (Looked up only for a generated one; never NULL,
                            -- which would fail the whole list.)
                            || CASE WHEN c.is_generated = 'ALWAYS' THEN
                                   -- (`attgenerated` read by name: it's 12's, and a
                                   -- column named outright fails 10 and 11's parse.)
                                   COALESCE((SELECT CASE to_jsonb(a) ->> 'attgenerated' WHEN 'v' THEN ' virtual' ELSE ' stored' END
                                             FROM pg_attribute a
                                             WHERE a.attrelid = to_regclass(format('%I.%I', c.table_schema, c.table_name))
                                               AND a.attname = c.column_name), ' stored')
                               ELSE '' END,
                            c.ordinal_position::int
                     FROM information_schema.columns c
                     LEFT JOIN (
                         SELECT k.table_schema, k.table_name, k.column_name
                         FROM information_schema.table_constraints tc
                         JOIN information_schema.key_column_usage k
                           ON k.constraint_schema = tc.constraint_schema
                          AND k.constraint_name = tc.constraint_name
                          AND k.table_name = tc.table_name
                         WHERE tc.constraint_type = 'PRIMARY KEY'
                     ) pk ON pk.table_schema = c.table_schema AND pk.table_name = c.table_name
                         AND pk.column_name = c.column_name
                     WHERE ($1 OR c.table_schema NOT IN ('pg_catalog', 'information_schema'))
                       AND c.table_schema NOT LIKE 'pg_toast%'
                     UNION ALL
                     SELECT n.nspname::text, m.relname::text, a.attname::text,
                            ty.typname::text || CASE
                                WHEN ty.typname IN ('varchar', 'bpchar') AND a.atttypmod > 4
                                    THEN '(' || (a.atttypmod - 4) || ')'
                                WHEN ty.typname IN ('bit', 'varbit') AND a.atttypmod > 0
                                    THEN '(' || a.atttypmod || ')'
                                WHEN ty.typname = 'numeric' AND a.atttypmod > 4
                                    THEN '(' || ((a.atttypmod - 4) >> 16) || ',' || ((a.atttypmod - 4) & 65535) || ')'
                                ELSE '' END,
                            CASE WHEN a.attnotnull THEN 'NO' ELSE 'YES' END,
                            '',
                            a.attnum::int
                     FROM pg_attribute a
                     JOIN pg_class m ON m.oid = a.attrelid AND m.relkind = 'm'
                     JOIN pg_namespace n ON n.oid = m.relnamespace
                     JOIN pg_type ty ON ty.oid = a.atttypid
                     WHERE a.attnum > 0 AND NOT a.attisdropped
                       AND ($1 OR n.nspname NOT IN ('pg_catalog', 'information_schema'))
                       AND ", matview_visible!("m"), "
                     ) AS x (s, t, col, ty, nul, k, ord)
                     ORDER BY s, t, ord"
        ))
        .bind(system)
        .fetch_all(p)
        .await?
    };
    // Array types are named `_int4` etc.; show them as `int4[]`. Lengths and
    // precision come along (`varchar(120)`, `numeric(10,2)`), so comparing
    // schemas sees them change, and `char(3)` is called that, not `bpchar`.
    Ok(rows
        .into_iter()
        .map(|(schema, table, column, ty, nullable, key)| {
            let ty = ty.strip_prefix('_').map_or_else(|| ty.clone(), |element| format!("{element}[]"));
            let ty = ty.strip_prefix("bpchar").map_or_else(|| ty.clone(), |rest| format!("char{rest}"));
            (schema, table, column, ty, nullable, key)
        })
        .collect())
}

/// Every table with `$kind` as its type, then its row estimate and size;
/// materialized views too, which `information_schema` leaves out.
macro_rules! tables {
    ($kind:literal) => {
        concat!(
            "SELECT t.table_schema::text, t.table_name::text, ",
            $kind,
            ",
                    c.reltuples::bigint,
                    ((c.relpages::bigint
                      + COALESCE((SELECT tc.relpages FROM pg_class tc WHERE tc.oid = c.reltoastrelid), 0)
                      + COALESCE((SELECT sum(i.relpages) FROM pg_index x
                                  JOIN pg_class i ON i.oid = x.indexrelid
                                  WHERE x.indrelid = c.oid), 0))
                     * current_setting('block_size')::bigint)::bigint
             FROM information_schema.tables t
             LEFT JOIN pg_namespace n ON n.nspname = t.table_schema
             LEFT JOIN pg_class c ON c.relnamespace = n.oid AND c.relname = t.table_name
             WHERE ($1 OR t.table_schema NOT IN ('pg_catalog', 'information_schema'))
               AND t.table_schema NOT LIKE 'pg_toast%'
             UNION ALL
             SELECT n.nspname::text, c.relname::text, 'MATERIALIZED VIEW', c.reltuples::bigint,
                    ((c.relpages::bigint
                      + COALESCE((SELECT tc.relpages FROM pg_class tc WHERE tc.oid = c.reltoastrelid), 0)
                      + COALESCE((SELECT sum(i.relpages) FROM pg_index x
                                  JOIN pg_class i ON i.oid = x.indexrelid
                                  WHERE x.indrelid = c.oid), 0))
                     * current_setting('block_size')::bigint)::bigint
             FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
             WHERE c.relkind = 'm'
               AND ($1 OR n.nspname NOT IN ('pg_catalog', 'information_schema'))
               AND n.nspname NOT LIKE 'pg_toast%'
               AND ", matview_visible!(), "
             ORDER BY 1, 2"
        )
    };
}

/// A partition's type names its parent (a partitioned table: `relkind`
/// `'p'`, PostgreSQL 10 on; older servers have none, and an inheritance
/// child isn't one). Sizes come from `relpages` (the table, its TOAST
/// table and indexes), which the catalog keeps: reading each table's files
/// instead would be slow with tens of thousands of tables.
///
/// A server may refuse `pg_inherits` to a restricted user (EBI's public
/// RNA sequence database does): then the tables are listed without their
/// partitions' parents rather than not at all.
pub(in crate::db) async fn table_rows(db: &Database, system: bool) -> Result<Vec<TableRow>> {
    let Pool::Postgres(p) = &db.0.pool else { unreachable!("engine matches pool") };
    let run = |sql: &'static str| sqlx::query_as(sql).bind(system).fetch_all(p);
    let with_partitions = tables!(
        "COALESCE((SELECT 'PARTITION OF ' || pn.nspname || chr(31) || pc.relname
                   FROM pg_inherits i JOIN pg_class pc ON pc.oid = i.inhparent
                   JOIN pg_namespace pn ON pn.oid = pc.relnamespace
                   WHERE i.inhrelid = c.oid AND pc.relkind = 'p'),
                  t.table_type::text)"
    );
    match run(with_partitions).await {
        Err(sqlx::Error::Database(e)) => {
            tracing::debug!(error = %e, "postgres: tables listed without partitions");
            Ok(run(tables!("t.table_type::text")).await?)
        }
        rows => Ok(rows?),
    }
}

#[cfg(test)]
pub(in crate::db) async fn column_info_rows(
    db: &Database,
    schema: &str,
    table: &str,
) -> Result<Vec<(String, String, String)>> {
    let Pool::Postgres(p) = &db.0.pool else { unreachable!("engine matches pool") };
    Ok({
        sqlx::query_as(
            "SELECT column_name::text, data_type::text, is_nullable::text
                     FROM information_schema.columns
                     WHERE table_schema = $1 AND table_name = $2
                     ORDER BY ordinal_position",
        )
        .bind(schema)
        .bind(table)
        .fetch_all(p)
        .await?
    })
}

/// Functions, procedures and aggregates (a window function is listed as
/// a function), not those of extensions.
const ROUTINE_FUNCTIONS: &str = "SELECT n.nspname::text,
                            p.proname::text || '(' || pg_get_function_identity_arguments(p.oid) || ')',
                            CASE p.prokind WHEN 'p' THEN 'procedure' WHEN 'a' THEN 'aggregate' ELSE 'function' END,
                            p.oid::text
                     FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace
                     WHERE n.nspname NOT IN ('pg_catalog', 'information_schema')
                       AND n.nspname NOT LIKE 'pg_toast%'
                       AND p.prokind IN ('f', 'p', 'a', 'w')
                       AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.objid = p.oid AND d.deptype = 'e')";

/// Triggers, not internal ones nor a partition's copy of its parent's.
const ROUTINE_TRIGGERS: &str = "SELECT n.nspname::text, tg.tgname::text || ' (' || c.relname::text || ')', 'trigger', tg.oid::text
                     FROM pg_trigger tg
                     JOIN pg_class c ON c.oid = tg.tgrelid
                     JOIN pg_namespace n ON n.oid = c.relnamespace
                     WHERE NOT tg.tgisinternal
                       AND n.nspname NOT IN ('pg_catalog', 'information_schema')
                       -- A partition's copy of its parent's trigger: the
                       -- parent's is listed (by name: tgparentid is 13's).
                       AND NOT (c.relispartition AND EXISTS (
                           SELECT 1 FROM pg_inherits i
                           JOIN pg_trigger pt ON pt.tgrelid = i.inhparent AND pt.tgname = tg.tgname
                           WHERE i.inhrelid = c.oid))";

/// Sequences, not a serial or identity column's own.
const ROUTINE_SEQUENCES: &str = "SELECT n.nspname::text, c.relname::text, 'sequence', c.oid::text
                     FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
                     WHERE c.relkind = 'S'
                       AND n.nspname NOT IN ('pg_catalog', 'information_schema')
                       -- Not a serial or identity column's own.
                       AND NOT EXISTS (SELECT 1 FROM pg_depend d
                                       WHERE d.objid = c.oid AND d.deptype IN ('a', 'i', 'e'))";

/// Enums, domains, range types and composite types, not those of
/// extensions (a range's multirange is the server's, made with it).
const ROUTINE_TYPES: &str = "SELECT n.nspname::text, t.typname::text,
                            CASE t.typtype WHEN 'e' THEN 'enum' WHEN 'd' THEN 'domain' WHEN 'r' THEN 'range'
                                 ELSE 'type' END,
                            t.oid::text
                     FROM pg_type t JOIN pg_namespace n ON n.oid = t.typnamespace
                     WHERE (t.typtype IN ('e', 'd', 'r')
                            OR (t.typtype = 'c'
                                AND (SELECT relkind FROM pg_class WHERE oid = t.typrelid) = 'c'))
                       AND n.nspname NOT IN ('pg_catalog', 'information_schema')
                       AND n.nspname NOT LIKE 'pg_toast%'
                       AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.objid = t.oid AND d.deptype = 'e')";

pub(in crate::db) async fn routine_rows(db: &Database) -> Result<Vec<(String, String, String, String)>> {
    let Pool::Postgres(p) = &db.0.pool else { unreachable!("engine matches pool") };
    // Each kind by itself: one a server or a user can't read (a catalog
    // column it hasn't, a privilege) leaves only that kind out.
    let mut rows: Vec<(String, String, String, String)> = sqlx::query_as(ROUTINE_FUNCTIONS).fetch_all(p).await?;
    for (kind, sql) in [("triggers", ROUTINE_TRIGGERS), ("sequences", ROUTINE_SEQUENCES), ("types", ROUTINE_TYPES)] {
        match sqlx::query_as(sql).fetch_all(p).await {
            Ok(more) => rows.extend(more),
            Err(e) => tracing::debug!(error = %e, kind, "postgres: not listed"),
        }
    }
    rows.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    Ok(rows)
}

/// A sequence as a CREATE SEQUENCE, its last value after it.
const SEQUENCE_DEFINITION: &str = "SELECT format(
        E'CREATE SEQUENCE %I.%I AS %s INCREMENT BY %s MINVALUE %s MAXVALUE %s START WITH %s CACHE %s%s;%s',
        s.schemaname, s.sequencename, s.data_type, s.increment_by, s.min_value, s.max_value,
        s.start_value, s.cache_size, CASE WHEN s.cycle THEN ' CYCLE' ELSE '' END,
        coalesce(E'\\n-- last value: ' || s.last_value, ''))
     FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
     JOIN pg_sequences s ON s.schemaname = n.nspname AND s.sequencename = c.relname
     WHERE c.oid = $1::text::oid";

/// An enum as a CREATE TYPE, its labels in their order.
const ENUM_DEFINITION: &str = "SELECT format('CREATE TYPE %I.%I AS ENUM (%s);', n.nspname, t.typname,
        string_agg(quote_literal(e.enumlabel), ', ' ORDER BY e.enumsortorder))
     FROM pg_type t JOIN pg_namespace n ON n.oid = t.typnamespace
     LEFT JOIN pg_enum e ON e.enumtypid = t.oid
     WHERE t.oid = $1::text::oid
     GROUP BY n.nspname, t.typname";

/// A domain as a CREATE DOMAIN: its type, NOT NULL, default and checks
/// (only CHECKs from `pg_constraint`: PostgreSQL 17 keeps a domain's NOT
/// NULL there too, written already from `typnotnull`).
const DOMAIN_DEFINITION: &str = "SELECT format('CREATE DOMAIN %I.%I AS %s%s%s%s;', n.nspname, t.typname,
        format_type(t.typbasetype, t.typtypmod),
        CASE WHEN t.typnotnull THEN ' NOT NULL' ELSE '' END,
        coalesce(' DEFAULT ' || t.typdefault, ''),
        coalesce((SELECT string_agg(' CONSTRAINT ' || quote_ident(c.conname) || ' '
                                    || pg_get_constraintdef(c.oid, true), '' ORDER BY c.conname)
                  FROM pg_constraint c WHERE c.contypid = t.oid AND c.contype = 'c'), ''))
     FROM pg_type t JOIN pg_namespace n ON n.oid = t.typnamespace
     WHERE t.oid = $1::text::oid";

/// An aggregate as a CREATE AGGREGATE: its state function and type, and
/// what it has of its final and combine functions and initial state. An
/// ordered-set or hypothetical one (`WITHIN GROUP`) is said to be, in a
/// comment: its own form isn't written.
const AGGREGATE_DEFINITION: &str = "SELECT format(E'%sCREATE AGGREGATE %I.%I(%s) (\\n  SFUNC = %s,\\n  STYPE = %s%s%s%s\\n);',
        CASE WHEN a.aggkind <> 'n' THEN E'-- an ordered-set aggregate (WITHIN GROUP): its form differs\\n' ELSE '' END,
        n.nspname, p.proname, pg_get_function_identity_arguments(p.oid),
        a.aggtransfn::regproc, format_type(a.aggtranstype, NULL),
        CASE WHEN a.aggfinalfn <> 0 THEN E',\\n  FINALFUNC = ' || a.aggfinalfn::regproc ELSE '' END,
        CASE WHEN a.aggcombinefn <> 0 THEN E',\\n  COMBINEFUNC = ' || a.aggcombinefn::regproc ELSE '' END,
        CASE WHEN a.agginitval IS NOT NULL THEN E',\\n  INITCOND = ' || quote_literal(a.agginitval) ELSE '' END)
     FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace
     JOIN pg_aggregate a ON a.aggfnoid = p.oid
     WHERE p.oid = $1::text::oid";

/// A range type as a CREATE TYPE … AS RANGE: its subtype, and its
/// difference function where it has one.
const RANGE_DEFINITION: &str = "SELECT format('CREATE TYPE %I.%I AS RANGE (SUBTYPE = %s%s);', n.nspname, t.typname,
        format_type(r.rngsubtype, NULL),
        CASE WHEN r.rngsubdiff <> 0 THEN ', SUBTYPE_DIFF = ' || r.rngsubdiff::regproc ELSE '' END)
     FROM pg_type t JOIN pg_namespace n ON n.oid = t.typnamespace
     JOIN pg_range r ON r.rngtypid = t.oid
     WHERE t.oid = $1::text::oid";

/// A composite type as a CREATE TYPE, a field a line.
const COMPOSITE_DEFINITION: &str = "SELECT format(E'CREATE TYPE %I.%I AS (\\n%s\\n);', n.nspname, t.typname,
        string_agg('  ' || quote_ident(a.attname) || ' ' || format_type(a.atttypid, a.atttypmod),
                   E',\\n' ORDER BY a.attnum))
     FROM pg_type t JOIN pg_namespace n ON n.oid = t.typnamespace
     JOIN pg_attribute a ON a.attrelid = t.typrelid AND a.attnum > 0 AND NOT a.attisdropped
     WHERE t.oid = $1::text::oid
     GROUP BY n.nspname, t.typname";

pub(in crate::db) async fn routine_definition(db: &Database, routine: &RoutineInfo) -> Result<String> {
    let Pool::Postgres(p) = &db.0.pool else { unreachable!("engine matches pool") };
    {
        let sql = match routine.kind.as_str() {
            "trigger" => "SELECT pg_get_triggerdef($1::text::oid, true) || ';'",
            "sequence" => SEQUENCE_DEFINITION,
            "enum" => ENUM_DEFINITION,
            "domain" => DOMAIN_DEFINITION,
            "type" => COMPOSITE_DEFINITION,
            "aggregate" => AGGREGATE_DEFINITION,
            "range" => RANGE_DEFINITION,
            _ => "SELECT pg_get_functiondef($1::text::oid)",
        };
        let (def,): (Option<String>,) = sqlx::query_as(sql).bind(&routine.id).fetch_one(p).await?;
        def.context("The server didn't show the definition (missing privilege?)")
    }
}

pub(in crate::db) async fn link_rows(
    db: &Database,
) -> Result<Vec<(String, String, String, String, String, Option<String>)>> {
    let Pool::Postgres(p) = &db.0.pool else { unreachable!("engine matches pool") };
    Ok(sqlx::query_as(
        "SELECT n.nspname::text, t.relname::text, a.attname::text, fn.nspname::text, ft.relname::text, fa.attname::text
             FROM pg_constraint c
             JOIN pg_class t ON t.oid = c.conrelid
             JOIN pg_namespace n ON n.oid = t.relnamespace
             JOIN pg_class ft ON ft.oid = c.confrelid
             JOIN pg_namespace fn ON fn.oid = ft.relnamespace
             CROSS JOIN LATERAL unnest(c.conkey, c.confkey) AS k(col, fcol)
             JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = k.col
             JOIN pg_attribute fa ON fa.attrelid = c.confrelid AND fa.attnum = k.fcol
             WHERE c.contype = 'f' AND n.nspname NOT IN ('pg_catalog', 'information_schema')
             ORDER BY n.nspname, t.relname, c.conname",
    )
    .fetch_all(p)
    .await?)
}

/// `COMMENT ON` descriptions of tables, views and their columns (the
/// column's name is null for a table's own).
pub(in crate::db) async fn comment_rows(db: &Database) -> Result<Vec<(String, String, Option<String>, String)>> {
    let Pool::Postgres(p) = &db.0.pool else { unreachable!("engine matches pool") };
    Ok(sqlx::query_as(
        "SELECT n.nspname::text, c.relname::text, a.attname::text, d.description
             FROM pg_description d
             JOIN pg_class c ON c.oid = d.objoid AND d.classoid = 'pg_class'::regclass
             JOIN pg_namespace n ON n.oid = c.relnamespace
             LEFT JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum = d.objsubid AND d.objsubid > 0
             WHERE c.relkind IN ('r', 'p', 'v', 'm', 'f')
               AND n.nspname NOT IN ('pg_catalog', 'information_schema') AND n.nspname NOT LIKE 'pg_toast%'
               AND (d.objsubid = 0 OR a.attname IS NOT NULL)
             ORDER BY n.nspname, c.relname, d.objsubid",
    )
    .fetch_all(p)
    .await?)
}

pub(in crate::db) async fn table_details(db: &Database, schema: &str, table: &str) -> Result<TableDetails> {
    let Pool::Postgres(p) = &db.0.pool else { unreachable!("engine matches pool") };
    let indexes: Vec<(String, bool, bool, String, String)> = sqlx::query_as(
        "SELECT i.relname::text, ix.indisunique, ix.indisprimary,
                    coalesce(string_agg(a.attname::text, ', ' ORDER BY k.ord), ''),
                    pg_get_indexdef(ix.indexrelid)
             FROM pg_index ix
             JOIN pg_class t ON t.oid = ix.indrelid
             JOIN pg_namespace n ON n.oid = t.relnamespace
             JOIN pg_class i ON i.oid = ix.indexrelid
             LEFT JOIN LATERAL unnest(ix.indkey) WITH ORDINALITY k(attnum, ord) ON true
             LEFT JOIN pg_attribute a ON a.attrelid = t.oid AND a.attnum = k.attnum
             WHERE n.nspname = $1 AND t.relname = $2
             GROUP BY i.relname, ix.indisunique, ix.indisprimary, ix.indexrelid
             ORDER BY ix.indisprimary DESC, i.relname",
    )
    .bind(schema)
    .bind(table)
    .fetch_all(p)
    .await?;
    // Column, its target's schema, table and column, its ON DELETE and ON
    // UPDATE (`confdeltype`, `confupdtype`) and, for SET NULL or SET
    // DEFAULT, the columns it sets (15's `confdelsetcols`: read by key, so
    // a server without it has none).
    type FkRow = (String, String, String, String, String, String, Option<String>);
    let fks: Vec<FkRow> = sqlx::query_as(
        "SELECT a.attname::text, fn.nspname::text, ft.relname::text, fa.attname::text,
                    c.confdeltype::text, c.confupdtype::text,
                    (SELECT string_agg(quote_ident(sa.attname), ', ' ORDER BY s.ord)
                       FROM jsonb_array_elements_text(CASE WHEN jsonb_typeof(to_jsonb(c) -> 'confdelsetcols') = 'array'
                                                           THEN to_jsonb(c) -> 'confdelsetcols' ELSE '[]' END)
                            WITH ORDINALITY AS s(num, ord)
                       JOIN pg_attribute sa ON sa.attrelid = c.conrelid AND sa.attnum = s.num::int)
             FROM pg_constraint c
             JOIN pg_class t ON t.oid = c.conrelid
             JOIN pg_namespace n ON n.oid = t.relnamespace
             JOIN pg_class ft ON ft.oid = c.confrelid
             JOIN pg_namespace fn ON fn.oid = ft.relnamespace
             CROSS JOIN LATERAL unnest(c.conkey, c.confkey) AS k(col, fcol)
             JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = k.col
             JOIN pg_attribute fa ON fa.attrelid = c.confrelid AND fa.attnum = k.fcol
             WHERE c.contype = 'f' AND n.nspname = $1 AND t.relname = $2
             ORDER BY c.conname",
    )
    .bind(schema)
    .bind(table)
    .fetch_all(p)
    .await?;
    let checks: Vec<(String, String)> = sqlx::query_as(
        "SELECT c.conname::text, pg_get_constraintdef(c.oid, true)
             FROM pg_constraint c
             JOIN pg_class t ON t.oid = c.conrelid
             JOIN pg_namespace n ON n.oid = t.relnamespace
             WHERE c.contype = 'c' AND n.nspname = $1 AND t.relname = $2
             ORDER BY c.conname",
    )
    .bind(schema)
    .bind(table)
    .fetch_all(p)
    .await?;
    let definition: Option<(Option<String>,)> = sqlx::query_as(
        "SELECT pg_get_viewdef(c.oid, true)
             FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
             WHERE n.nspname = $1 AND c.relname = $2 AND c.relkind IN ('v', 'm')",
    )
    .bind(schema)
    .bind(table)
    .fetch_optional(p)
    .await?;
    Ok(TableDetails {
        indexes: indexes
            .into_iter()
            .map(|(name, unique, primary, columns, def)| IndexInfo {
                name,
                columns,
                unique,
                primary,
                definition: Some(def),
            })
            .collect(),
        foreign_keys: fks
            .into_iter()
            .map(|(column, s, t, c, on_delete, on_update, sets)| ForeignKey {
                column,
                target: super::super::details::fk_target(schema, &s, &t, &c),
                target_schema: s,
                target_table: t,
                target_column: Some(c),
                on_delete: fk_action(&on_delete, sets.as_deref()),
                on_update: fk_action(&on_update, None),
            })
            .collect(),
        definition: definition.and_then(|(d,)| d).map(|d| d.trim().to_string()),
        checks: checks.into_iter().map(|(name, definition)| CheckInfo { name, definition }).collect(),
    })
}

pub(in crate::db) async fn table_ddl(db: &Database, schema: &str, table: &str) -> Result<Option<String>> {
    let Pool::Postgres(p) = &db.0.pool else { unreachable!("engine matches pool") };
    super::ddl::table_ddl(p, schema, table).await
}

/// A foreign key's rule from `pg_constraint` (`confdeltype`), with the
/// columns a SET NULL or SET DEFAULT sets where it names them (`sets`):
/// `None` for NO ACTION, the default.
fn fk_action(code: &str, sets: Option<&str>) -> Option<String> {
    let rule = match code {
        "c" => "CASCADE",
        "n" => "SET NULL",
        "d" => "SET DEFAULT",
        "r" => "RESTRICT",
        _ => return None,
    };
    Some(match sets.filter(|s| !s.is_empty() && matches!(code, "n" | "d")) {
        Some(columns) => format!("{rule} ({columns})"),
        None => rule.to_string(),
    })
}

/// Each session with its blockers (`pg_blocking_pids`), `_locks` or not:
/// one query reads both.
pub(in crate::db) async fn activity(db: &Database, _locks: bool) -> Result<Vec<Activity>> {
    let Pool::Postgres(p) = &db.0.pool else { unreachable!("engine matches pool") };
    {
        let rows: Vec<PgActivityRow> = sqlx::query_as(
                    "SELECT pid::text, coalesce(usename::text, ''), coalesce(datname::text, ''),
                            coalesce(host(client_addr), 'local'), coalesce(state, ''),
                            extract(epoch FROM now() - coalesce(state_change, query_start, backend_start))::bigint,
                            CASE WHEN state = 'idle' THEN '' ELSE coalesce(wait_event_type || ': ' || wait_event, '') END,
                            coalesce(query, ''),
                            array_to_string(pg_blocking_pids(pid), ',')
                     FROM pg_stat_activity
                     WHERE backend_type = 'client backend' AND pid <> pg_backend_pid()
                     ORDER BY state = 'idle', state_change",
                )
                .fetch_all(p)
                .await?;
        Ok(rows
            .into_iter()
            .filter_map(|(id, user, database, client, state, seconds, wait, query, blocked)| {
                Some(Activity {
                    id: crate::db::SessionId::parse(&id)?,
                    user,
                    database,
                    client,
                    state,
                    seconds,
                    wait,
                    query,
                    blocked_by: blocked.split(',').filter_map(crate::db::SessionId::parse).collect(),
                    own: false,
                })
            })
            .collect())
    }
}

/// `pg_stat_statements`, in the schema it was installed in, with its
/// columns' names before 13 (`total_time`) or after (`total_exec_time`):
/// statements of every database, those of one id summed (it keeps one a
/// user, a database and, from 14, whether it ran in a function). Those
/// this user may not see (no `pg_read_all_stats`) have no id or text:
/// left out, not summed as one. The server stops the read itself before
/// the load's wait is up.
pub(in crate::db) async fn slow_statements(db: &Database) -> Result<Option<Vec<SlowStatement>>> {
    let Pool::Postgres(p) = &db.0.pool else { unreachable!("engine matches pool") };
    let found: Option<(String, bool)> = sqlx::query_as(
        "SELECT quote_ident(n.nspname), EXISTS (SELECT 1 FROM pg_attribute a JOIN pg_class c ON c.oid = a.attrelid \
                 WHERE c.relname = 'pg_stat_statements' AND c.relnamespace = n.oid AND a.attname = 'total_exec_time') \
         FROM pg_extension e JOIN pg_namespace n ON n.oid = e.extnamespace WHERE e.extname = 'pg_stat_statements'",
    )
    .fetch_optional(p)
    .await?;
    let Some((schema, exec)) = found else {
        anyhow::bail!(t!("info.slow_no_pgss").to_string())
    };
    let total = if exec { "total_exec_time" } else { "total_time" };
    let mut tx = p.begin().await?;
    sqlx::query(AssertSqlSafe(format!(
        "SET LOCAL statement_timeout = {}",
        crate::db::LOAD_SERVER_LIMIT.as_millis()
    )))
    .execute(&mut *tx)
    .await?;
    let rows: Vec<SlowStatementRow> = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT min(query), sum(calls)::bigint, sum({total}), \
                coalesce(sum({total}) / nullif(sum(calls), 0), 0), sum(rows)::bigint \
         FROM {schema}.pg_stat_statements WHERE queryid IS NOT NULL AND query IS NOT NULL \
         GROUP BY queryid ORDER BY 3 DESC LIMIT {SLOW_STATEMENTS}"
    )))
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Some(rows.into_iter().map(Into::into).collect()))
}

pub(in crate::db) async fn stop_session(db: &Database, id: i64, terminate: bool) -> Result<()> {
    let Pool::Postgres(p) = &db.0.pool else { unreachable!("engine matches pool") };
    let sql = if terminate { "SELECT pg_terminate_backend($1)" } else { CANCEL_BACKEND };
    let (done,): (bool,) = sqlx::query_as(sql).bind(id as i32).fetch_one(p).await?;
    anyhow::ensure!(done, "the server didn't stop it (no permission, or it already ended)");
    Ok(())
}

/// The session-info query and the name of each column it returns.
pub(in crate::db) const SESSION_INFO: (&str, &[&str]) = (
    "SELECT current_user::text, session_user::text, current_database()::text,
                        array_to_string(current_schemas(false), ', '),
                        current_setting('TimeZone'), current_setting('client_encoding'),
                        current_setting('transaction_isolation'), current_setting('statement_timeout'),
                        current_setting('default_transaction_read_only'), pg_backend_pid()::text,
                        coalesce(host(inet_server_addr()) || ':' || inet_server_port()::text, 'Unix socket'),
                        to_char(pg_postmaster_start_time(), 'YYYY-MM-DD HH24:MI')",
    &[
        "User",
        "Session user",
        "Database",
        "Schemas",
        "Time zone",
        "Encoding",
        "Isolation",
        "Statement timeout",
        "Read-only",
        "Backend PID",
        "Server address",
        "Server started",
    ],
);

/// The databases this user may connect to (templates and those that
/// take no connections left out), on a pool connection.
pub(in crate::db) async fn databases(db: &Database) -> Result<Option<Vec<String>>> {
    let Pool::Postgres(p) = &db.0.pool else { unreachable!("engine matches pool") };
    let names: Vec<String> = sqlx::query_scalar(
        "SELECT datname::text FROM pg_database \
         WHERE datallowconn AND NOT datistemplate AND has_database_privilege(datname, 'CONNECT') ORDER BY 1",
    )
    .fetch_all(p)
    .await?;
    Ok(Some(names))
}

/// Connections in use, and how many this user may open: the server's
/// limit, less what's kept back for superusers unless the user is one, and
/// PostgreSQL 16's reserved slots unless the user may use them (only the
/// result is said, never what's kept back); the role's and the database's
/// own limits where they're set. On a pool connection, not the session: a
/// query that fails there can't spoil an open transaction. Before
/// PostgreSQL 10 (no `backend_type`) every row of `pg_stat_activity` is a
/// client's.
pub(in crate::db) async fn connections(db: &Database) -> Option<String> {
    const SQL: &str = r"
        SELECT {in_use}::text
               || ' in use, up to '
               || (current_setting('max_connections')::int
                   - CASE WHEN r.rolsuper THEN 0
                          ELSE current_setting('superuser_reserved_connections')::int
                               -- A CASE in a CASE: PostgreSQL before 16 has no
                               -- such role, and pg_has_role would fail on it.
                               + CASE WHEN NOT EXISTS (SELECT 1 FROM pg_roles
                                                       WHERE rolname = 'pg_use_reserved_connections')
                                      THEN 0
                                      ELSE CASE WHEN pg_has_role(current_user, 'pg_use_reserved_connections', 'member')
                                                THEN 0
                                                ELSE coalesce(nullif(current_setting('reserved_connections', true), '')::int, 0)
                                           END
                                 END
                     END)::text
               || CASE WHEN r.rolconnlimit >= 0 THEN '; this user: up to ' || r.rolconnlimit ELSE '' END
               || CASE WHEN d.datconnlimit >= 0 THEN '; this database: up to ' || d.datconnlimit ELSE '' END
        FROM pg_roles r, pg_database d
        WHERE r.rolname = current_user AND d.datname = current_database()";
    let Pool::Postgres(p) = &db.0.pool else { unreachable!("engine matches pool") };
    for in_use in [
        "(SELECT count(*) FROM pg_stat_activity WHERE backend_type = 'client backend')",
        "(SELECT count(*) FROM pg_stat_activity)",
    ] {
        let sql = AssertSqlSafe(SQL.replace("{in_use}", in_use));
        if let Ok(said) = sqlx::query_scalar::<_, String>(sql).fetch_one(p).await {
            return Some(said);
        }
    }
    None
}


/// The session's TLS version and cipher, if it's encrypted.
pub(in crate::db) async fn tls_info(db: &Database) -> Option<String> {
    let o = db.run("SELECT version, cipher FROM pg_stat_ssl WHERE pid = pg_backend_pid() AND ssl", 1).await.ok()?;
    let row = o.rows.first()?;
    Some(format!("{}, {}", row[0].clone()?, row[1].clone().unwrap_or_default()))
}

/// Cancels backend `id`'s running query.
pub(in crate::db) async fn cancel(db: &Database, backend: crate::db::BackendId) -> Result<()> {
    let id = backend.id;
    let Pool::Postgres(p) = &db.0.pool else { unreachable!("engine matches pool") };
    sqlx::query(CANCEL_BACKEND).bind(id as i32).execute(p).await?;
    Ok(())
}

/// The JSON plan of `statement` for the heavy-query guard, made on a pool
/// connection (a failure there can't abort the session's transaction),
/// with schemas (`VERBOSE`).
/// The full scans `statement` would make, planned on a pool connection of
/// its own: one that fails would otherwise abort the session's open
/// transaction.
pub(in crate::db) async fn full_scans_of(db: &Database, statement: &str) -> Result<Vec<Scan>> {
    let Pool::Postgres(p) = &db.0.pool else { unreachable!("engine matches pool") };
    let json = match guard_plan(p, statement).await {
        Ok(json) => json,
        // A connection of the pool's hasn't what the session has (its
        // temporary tables, `search_path`, role): planned on the session,
        // with no transaction open there for a failing plan to abort.
        Err(e) if !db.in_transaction() => {
            let plan = db.run_own(&format!("{GUARD_EXPLAIN} {statement}"), 1).await.map_err(|_| e)?;
            plan.rows.first().and_then(|r| r.first().cloned().flatten()).unwrap_or_default()
        }
        Err(e) => return Err(e),
    };
    Ok(super::sql().full_scans(&[], &[vec![Some(json)]]))
}

/// Each scan's rows: the plan's, else the catalog's estimate for that
/// table alone (a catalog can be huge).
pub(in crate::db) async fn estimated_rows(db: &Database, scans: Vec<Scan>) -> Vec<(String, f64)> {
    let Pool::Postgres(p) = &db.0.pool else { unreachable!("engine matches pool") };
    let mut out = Vec::new();
    for scan in scans {
        let rows = match scan.rows {
            Some(rows) => Some(rows),
            None => table_estimate(p, scan.schema.as_deref(), &scan.table).await,
        };
        if let Some(rows) = rows {
            out.push((scan.name(), rows));
        }
    }
    out
}

/// How the guard asks for a plan.
const GUARD_EXPLAIN: &str = "EXPLAIN (FORMAT JSON, VERBOSE)";

async fn guard_plan(p: &PgPool, statement: &str) -> Result<String> {
    let sql = format!("{GUARD_EXPLAIN} {statement}");
    let row = sqlx::raw_sql(AssertSqlSafe(sql)).fetch_one(p).await?;
    Ok(row.try_get::<serde_json::Value, _>(0)?.to_string())
}

/// A table's row count as the planner estimates it (none before it was
/// first analyzed). Without a schema, as the search path finds it.
async fn table_estimate(p: &PgPool, schema: Option<&str>, table: &str) -> Option<f64> {
    let query = match schema {
        Some(schema) => sqlx::query_scalar::<_, f64>(
            "SELECT c.reltuples::float8 FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
             WHERE n.nspname = $1 AND c.relname = $2",
        )
        .bind(schema)
        .bind(table),
        None => sqlx::query_scalar::<_, f64>(
            "SELECT reltuples::float8 FROM pg_class WHERE oid = to_regclass(quote_ident($1))",
        )
        .bind(table),
    };
    query.fetch_optional(p).await.ok().flatten().filter(|rows| *rows >= 0.0)
}

/// Whether the session is inside a transaction, asked: `now()` is frozen
/// at the transaction's start.
pub(in crate::db) async fn transaction_state(c: &mut DriverConnection, _proxied: bool) -> Option<TxnState> {
    // Simple protocol, so the "statement" is exactly this query.
    let probe = sqlx::raw_sql("SELECT now() <> statement_timestamp()").fetch_one(&mut **c).await;
    match probe {
        Ok(row) => Some(if pg_cell(&row, 0).as_deref() == Some("true") { TxnState::Open } else { TxnState::Idle }),
        Err(sqlx::Error::Database(e)) if e.code().as_deref() == Some("25P02") => Some(TxnState::Aborted),
        Err(_) => None,
    }
}

/// `COPY … FROM STDIN` (see `copy.rs`).
pub(in crate::db) async fn copy_in(
    db: &Database,
    statement: &str,
    first_line: u64,
    chunks: impl Iterator<Item = Result<Vec<u8>>>,
) -> Result<u64> {
    super::copy::copy_in(db, statement, first_line, chunks).await
}

#[cfg(test)]
mod fk_rule_tests {
    #[test]
    fn a_keys_rules_are_read_from_the_catalog() {
        assert_eq!(super::fk_action("c", None).as_deref(), Some("CASCADE"));
        assert_eq!(super::fk_action("n", Some("a, \"B\"")).as_deref(), Some("SET NULL (a, \"B\")"));
        assert_eq!(super::fk_action("c", Some("a")).as_deref(), Some("CASCADE"), "only SET NULL/DEFAULT name columns");
        assert_eq!(super::fk_action("a", None), None);
    }
}
