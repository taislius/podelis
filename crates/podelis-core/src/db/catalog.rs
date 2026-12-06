use super::*;

/// (schema, table, column, type, nullable, marks): the marks are "PRI" for
/// a primary key's column, and "virtual" or "stored" for a generated one's,
/// apart by spaces.
pub(super) type ColumnRow = (String, String, String, String, String, String);

/// (schema, table, type, estimated rows, estimated bytes). A Postgres
/// partition's type is `PARTITION OF <schema>\x1f<table>`, its parent.
pub(super) type TableRow = (String, String, String, Option<i64>, Option<i64>);

impl Database {
    /// Every table and view with its columns, in two queries (for the
    /// schema browser and autocomplete). `system` adds the database's own
    /// catalog tables.
    pub async fn catalog(&self, system: bool) -> Result<Vec<(TableInfo, Vec<ColumnInfo>)>> {
        let tables = self.tables(system).await?;
        let rows: Vec<ColumnRow> = on_driver!(self.0.engine, engine::queries::column_rows(self, system).await?);
        let mut by_table: std::collections::HashMap<(String, String), Vec<ColumnInfo>> =
            std::collections::HashMap::default();
        for (schema, table, name, data_type, nullable, key) in rows {
            let mut marks = key.split_whitespace();
            let primary_key = marks.clone().any(|m| m == "PRI");
            let generated = marks.find(|m| matches!(*m, "virtual" | "stored")).map(str::to_string);
            by_table.entry((schema, table)).or_default().push(ColumnInfo {
                primary_key,
                name,
                data_type,
                nullable: nullable == "YES",
                generated,
            });
        }
        Ok(tables
            .into_iter()
            .map(|t| {
                let cols = by_table.remove(&(t.schema.clone(), t.name.clone())).unwrap_or_default();
                (t, cols)
            })
            .collect())
    }

    pub async fn tables(&self, system: bool) -> Result<Vec<TableInfo>> {
        let rows: Vec<TableRow> = on_driver!(self.0.engine, engine::queries::table_rows(self, system).await?);
        let backend = self.0.engine.backend();
        Ok(rows
            .into_iter()
            .map(|(schema, name, kind, rows, bytes)| {
                // A partition's type is its parent's name (`reviews` would
                // read as a view).
                let partition_of = kind
                    .strip_prefix("PARTITION OF ")
                    .and_then(|parent| parent.split_once('\x1f'))
                    .map(|(s, t)| (s.to_string(), t.to_string()));
                TableInfo {
                    system: backend.is_system_table(&schema, &name)
                        || self.0.service.is_some_and(|s| s.is_internal_schema(&schema)),
                    schema,
                    name,
                    is_view: partition_of.is_none() && kind.to_ascii_uppercase().contains("VIEW"),
                    materialized: kind.eq_ignore_ascii_case("MATERIALIZED VIEW"),
                    partition_of,
                    // Postgres reports -1 for tables never analyzed.
                    rows: rows.filter(|n| *n >= 0),
                    bytes: bytes.filter(|n| *n >= 0),
                }
            })
            .collect())
    }

    #[cfg(test)]
    pub async fn columns(&self, schema: &str, table: &str) -> Result<Vec<ColumnInfo>> {
        let rows: Vec<(String, String, String)> =
            on_driver!(self.0.engine, engine::queries::column_info_rows(self, schema, table).await?);
        Ok(rows
            .into_iter()
            .map(|(name, data_type, nullable)| ColumnInfo {
                name,
                data_type,
                nullable: nullable == "YES",
                primary_key: false,
                generated: None,
            })
            .collect())
    }
}
