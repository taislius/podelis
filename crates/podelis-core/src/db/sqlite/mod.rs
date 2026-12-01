//! SQLite.

use std::fmt::Write as _;

mod agent_constraints;
#[cfg(feature = "sqlite")]
pub(super) mod cells;
#[cfg(feature = "sqlite")]
pub(super) mod connect;
#[cfg(feature = "sqlite")]
pub(super) mod driver;
#[cfg(all(any(test, feature = "test-support"), feature = "sqlite"))]
pub(in crate::db) mod db_tests;
#[cfg(feature = "sqlite")]
pub(super) mod passwords;
#[cfg(feature = "sqlite")]
pub(super) mod queries;
#[cfg(feature = "sqlite")]
pub(super) mod session;

use super::backend::{Backend, Capabilities};
use super::dialect::{SqlDialect, LexerRules, Placeholders, Plan, PlanNote, hex_digits};

pub struct Sqlite;

/// A row's value as text: what `db::run` reads results with.
#[cfg(feature = "sqlite")]
pub(super) use cells::sqlite_cell as cell;

/// What `db::Pool` and `db::Session` hold for this engine (see build.rs).
#[cfg(feature = "sqlite")]
pub(super) type DriverPool = sqlx::SqlitePool;
#[cfg(feature = "sqlite")]
pub(super) type DriverConnection = sqlx::pool::PoolConnection<sqlx::Sqlite>;

/// Its SQL dialect, for its own modules (`Engine::dialect` is an `Option`
/// for the rest).
#[cfg(any(test, feature = "sqlite"))]
fn sql() -> &'static dyn SqlDialect {
    &DIALECT
}

/// This engine's dialect, for `Engine::dialect`.
pub(super) static DIALECT: Sqlite = Sqlite;

impl Backend for Sqlite {
    /// SQLite keeps any name it's given; these are the ones its
    /// documentation lists (Datatypes In SQLite, 3.1.1) beside the
    /// standard's.
    fn type_kind(&self, ty: &str) -> Option<crate::db::TypeKind> {
        use crate::db::TypeKind as Kind;
        use crate::db::types::{arguments, base};
        let length = arguments(ty).first().copied();
        Some(match base(ty) {
            "tinyint" => Kind::Int(1),
            "int2" => Kind::Int(2),
            "mediumint" => Kind::Int(3),
            "int8" | "unsigned big int" => Kind::Int(8),
            "double" => Kind::Float8,
            "varying character" | "nvarchar" => Kind::Varchar(length),
            "nchar" | "native character" => Kind::Char(length),
            "datetime" => Kind::Timestamp,
            _ => return None,
        })
    }
    fn version_query(&self) -> &'static str {
        "SELECT sqlite_version()"
    }
    fn is_system_table(&self, _schema: &str, table: &str) -> bool {
        table.starts_with("sqlite_")
    }
    fn agent_constraints(&self) -> &'static crate::db::agent_constraints::AgentConstraints {
        &agent_constraints::AGENT_CONSTRAINTS
    }
    /// SQLite reports no position, only `near "token": syntax error`.
    fn position_in_message(&self, message: &str) -> Option<super::ErrorPos> {
        let start = message.find("near \"")? + "near \"".len();
        let token = &message[start..start + message[start..].find('"')?];
        Some(super::ErrorPos::Token(token.to_string()))
    }
    fn language(&self) -> crate::language::Language {
        crate::language::Language::Sql(&DIALECT)
    }
    fn label(&self) -> &'static str {
        "SQLite"
    }
    fn url_schemes(&self) -> &'static [&'static str] {
        &["sqlite", "sqlite3"]
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            file_based: true,
            cancel: true,
            activity: false,
            schemas: false,
            routines: false,
            server_txn_state: false,
            ddl_commits: false,
            reads_open_transactions: false,
            stores_create_sql: true,
            server_ddl: false,
            table_sizes: false,
            plan_as_grid: false,
            copy_in: false,
            transactions: crate::db::Transactions::Scripts,
        }
    }
    fn connect_hint(&self, message: &str) -> Option<&'static str> {
        message
            .contains("unable to open database file")
            .then_some("can't open that file: check the path and that you may write to its folder")
    }
}

impl SqlDialect for Sqlite {
    fn load_queries(&self) -> &'static [(&'static str, &'static str)] {
        &[
            ("Size (bytes)", "SELECT page_count * page_size FROM pragma_page_count(), pragma_page_size()"),
            ("Free pages", "SELECT freelist_count FROM pragma_freelist_count()"),
            ("Journal mode", "SELECT journal_mode FROM pragma_journal_mode()"),
        ]
    }
    fn copy_into(&self, path: &str) -> Option<String> {
        Some(format!("VACUUM INTO {}", crate::db::sql_literal(path, crate::db::Engine::Sqlite)))
    }

    fn hidden_columns(&self) -> &'static [&'static str] {
        &["rowid", "oid", "_rowid_"]
    }

    /// Any name is taken (another engine's too: it keeps its affinity).
    fn type_name(&self, kind: &crate::db::TypeKind) -> Option<String> {
        use crate::db::TypeKind as Kind;
        use crate::db::types::{decimal, sized};
        Some(match kind {
            Kind::Int(_) => "INTEGER".into(),
            Kind::Bool => "BOOLEAN".into(),
            Kind::Decimal(ps) => decimal("NUMERIC", *ps).unwrap_or_else(|| "NUMERIC".into()),
            Kind::Float4 | Kind::Float8 => "REAL".into(),
            Kind::Varchar(n) => sized("VARCHAR", *n),
            Kind::Char(n) => sized("CHAR", *n),
            Kind::Text | Kind::Json | Kind::Uuid | Kind::TimestampTz => "TEXT".into(),
            Kind::Date => "DATE".into(),
            Kind::Time => "TIME".into(),
            Kind::Timestamp => "TIMESTAMP".into(),
            Kind::Binary => "BLOB".into(),
            Kind::Other(other) => other.clone(),
        })
    }

    fn keeps_only_affinity(&self) -> bool {
        true
    }



    /// `X'DEADBEEF'`, as SQLite's `quote()` writes it.
    fn hex(&self, bytes: &[u8]) -> String {
        format!("X'{}'", hex_digits(bytes, true))
    }
    fn is_binary_type(&self, ty: &str) -> bool {
        ty.eq_ignore_ascii_case("BLOB")
    }
    fn binary_literal(&self, shown: &str) -> Option<String> {
        let digits = shown.strip_prefix("X'")?.strip_suffix('\'')?;
        (digits.len() % 2 == 0 && digits.chars().all(|c| c.is_ascii_hexdigit())).then(|| shown.to_string())
    }
    fn lexer(&self) -> LexerRules {
        LexerRules {
            hash_comments: false,
            dash_comment_needs_space: false,
            nested_comments: false,
            backslash_escapes: false,
            double_quoted_strings: false,
            backtick_identifiers: true,
            dollar_quotes: false,
        }
    }

    fn keywords(&self) -> &'static [&'static str] {
        &["FULL", "PRAGMA", "RETURNING"]
    }
    fn placeholders(&self) -> Placeholders {
        Placeholders { question: true, question_number: true, at_name: true, dollar_name: true, ..Placeholders::default() }
    }
    fn parser(&self) -> Box<dyn sqlparser::dialect::Dialect> {
        Box::new(sqlparser::dialect::SQLiteDialect {})
    }
    fn explain(&self, stmt: &str, _version: &str) -> String {
        format!("EXPLAIN QUERY PLAN {stmt}")
    }
    /// `SCAN t` (or `SCAN TABLE t`) without an index.
    fn full_scans(&self, _columns: &[String], rows: &[Vec<Option<String>>]) -> Vec<crate::db::dialect::Scan> {
        rows.iter()
            .filter_map(|r| r.get(3).cloned().flatten())
            .filter(|d| d.starts_with("SCAN ") && !d.contains(" USING "))
            .filter_map(|d| {
                let rest = d.strip_prefix("SCAN ")?;
                let rest = rest.strip_prefix("TABLE ").unwrap_or(rest);
                Some(crate::db::dialect::Scan::new(rest.split_whitespace().next()?, None))
            })
            .collect()
    }
    fn format_plan(&self, _columns: &[String], rows: &[Vec<Option<String>>]) -> Option<Plan> {
        let notes = plan_notes(rows.iter().map(|r| r.get(3).cloned().flatten().unwrap_or_default()));
        Some(Plan { text: plan_tree(rows), notes })
    }
    fn integer_type(&self) -> &'static str {
        "INTEGER"
    }
    fn real_type(&self) -> &'static str {
        "REAL"
    }
    fn add_foreign_key(&self, _table: &str, _column: &str, _target: &str, _target_column: &str) -> Option<String> {
        None
    }
}

/// EXPLAIN QUERY PLAN rows (id, parent, _, detail), nested by parent.
fn plan_tree(rows: &[Vec<Option<String>>]) -> String {
    let mut depth_of: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut out = String::new();
    for row in rows {
        let field = |i: usize| row.get(i).cloned().flatten().unwrap_or_default();
        let (id, parent, detail) = (field(0), field(1), field(3));
        let depth = depth_of.get(&parent).map_or(0, |d| d + 1);
        depth_of.insert(id, depth);
        let _ = writeln!(out, "{}{}{detail}", "   ".repeat(depth), if depth == 0 { "" } else { "└─ " });
    }
    out.trim_end().to_string()
}

/// What stands out in a plan, by its detail lines (one per plan line).
/// SQLite reports no row counts, so a lone full scan isn't flagged: only a
/// table scanned again for every row of an outer loop.
fn plan_notes(details: impl Iterator<Item = String>) -> Vec<PlanNote> {
    let mut notes = Vec::new();
    let mut loops = 0;
    for (line, detail) in details.enumerate() {
        let note = |text: String| PlanNote { text, line: Some(line) };
        let table_loop = detail.starts_with("SCAN ") || detail.starts_with("SEARCH ");
        if let Some(table) = detail.strip_prefix("SCAN ")
            && loops > 0
            && !detail.contains(" USING ")
            && !table.starts_with('(')
            && !table.starts_with("CONSTANT")
        {
            let table = table.split_whitespace().next().unwrap_or(table);
            notes.push(note(format!(
                "Full scan of {table} for every row of the outer loop: an index on its join columns may help"
            )));
        }
        if let Some(what) = detail.strip_prefix("USE TEMP B-TREE FOR ") {
            notes.push(note(format!("Sorts in a temporary B-tree for {what}: an index matching it would avoid that")));
        }
        if detail.starts_with("CORRELATED ") {
            notes.push(note("Correlated subquery: it runs again for every outer row".to_string()));
        }
        loops += usize::from(table_loop);
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explain_statements() {
        let d = super::sql();
        assert!(d.explain_analyze("select 1", "").is_none());
        assert_eq!(d.explain("select 1", ""), "EXPLAIN QUERY PLAN select 1");
    }

    #[test]
    fn binary_literals() {
        use crate::db::{Engine, value_literal};
        assert_eq!(value_literal("X'00FF'", "BLOB", Engine::Sqlite), "X'00FF'");
        assert_eq!(value_literal("X'0FF'", "BLOB", Engine::Sqlite), "'X''0FF'''", "odd digits");
    }

    #[test]
    fn full_scans_in_plans() {
        use crate::db::dialect::Scan;
        let sqlite = vec![
            vec![Some("2".into()), Some("0".into()), Some("0".into()), Some("SCAN t".into())],
            vec![Some("3".into()), Some("0".into()), Some("0".into()), Some("SEARCH u USING INDEX i (x=?)".into())],
            vec![Some("4".into()), Some("0".into()), Some("0".into()), Some("SCAN v USING COVERING INDEX j".into())],
        ];
        assert_eq!(super::sql().full_scans(&[], &sqlite), [Scan::new("t", None)]);
    }

    #[test]
    fn sqlite_plan_nests_by_parent() {
        let row = |id: &str, parent: &str, detail: &str| {
            vec![Some(id.to_string()), Some(parent.to_string()), Some("0".into()), Some(detail.to_string())]
        };
        let rows = vec![
            row("2", "0", "SCAN orders"),
            row("5", "2", "SEARCH users USING INTEGER PRIMARY KEY"),
            row("9", "0", "USE TEMP B-TREE"),
        ];
        assert_eq!(plan_tree(&rows), "SCAN orders\n   └─ SEARCH users USING INTEGER PRIMARY KEY\nUSE TEMP B-TREE");
    }

    #[test]
    fn notes_nested_scans_temp_sorts_and_correlated_subqueries() {
        let notes = |details: &[&str]| -> Vec<(String, Option<usize>)> {
            plan_notes(details.iter().map(ToString::to_string)).into_iter().map(|n| (n.text, n.line)).collect()
        };
        // One scan on its own is fine; scanning b for every row of a isn't.
        assert!(notes(&["SCAN a"]).is_empty());
        assert!(notes(&["SCAN a", "SEARCH b USING INDEX b_a (a_id=?)"]).is_empty());
        let found = notes(&["SCAN a", "SCAN b", "USE TEMP B-TREE FOR ORDER BY", "CORRELATED SCALAR SUBQUERY 1"]);
        let lines: Vec<Option<usize>> = found.iter().map(|(_, line)| *line).collect();
        assert_eq!(lines, [Some(1), Some(2), Some(3)]);
        assert!(found[0].0.starts_with("Full scan of b for every row"));
    }
}
