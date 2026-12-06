//! Following a foreign key from a result cell (`f`): the row it points
//! to, in a pop-over (one `column  value` line each), without leaving the
//! result; `e` there opens it in a tab of its own and runs it.

use crate::app::*;

/// The rows a followed key found, kept with its pop-over for `y` to copy
/// whole.
pub struct FollowedRows {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Option<String>>>,
    /// More rows than are shown.
    pub more: bool,
}

impl FollowedRows {
    /// The rows as `column  value` lines: `cut` as the pop-over shows
    /// them, else whole.
    pub fn text(&self, cut: bool) -> String {
        if self.rows.is_empty() {
            return t!("follow.no_row").to_string();
        }
        let rows: Vec<&[Option<String>]> = self.rows.iter().take(MAX_ROWS).map(Vec::as_slice).collect();
        let mut text = rows_text(&self.columns, &rows, cut);
        if self.more {
            let _ = write!(text, "\n{}", t!("follow.and_more"));
        }
        text
    }
}

/// What `f` found to look up.
pub(in crate::app) struct Followed {
    /// The referenced table, and the key and value: `customers · id = 1`.
    pub title: String,
    /// A tab's name, if it's opened in one.
    pub tab_name: String,
    pub sql: String,
    /// The tab that asked, on its connection then: the row is for it only.
    pub asked_from: (TabId, Option<ConnId>),
}

/// The most rows a lookup shows (a key that isn't unique may match more).
const MAX_ROWS: usize = 20;

impl App {
    /// Says what following is waiting for, kept to take back once it's
    /// done (by what was said, whatever the language is by then).
    fn say_following(&mut self, said: String) {
        self.notes.following = Some(said.clone());
        self.set_status(said, false);
    }

    pub(in crate::app) fn follow_foreign_key(&mut self) {
        match self.foreign_key_query() {
            Ok(Some(found)) => self.look_up(found),
            // Waiting for the tables' foreign keys; tried again when they arrive.
            Ok(None) => self.say_following(t!("follow.loading").to_string()),
            Err(why) => self.set_status(t!("follow.cant", why = why), true),
        }
    }

    /// Runs the lookup on the tab's connection (it sees what the tab sees,
    /// its open transaction too) and shows the row when it comes.
    fn look_up(&mut self, found: Followed) {
        if self.conn_busy() {
            return self.set_status(t!("follow.wait_for_query").into(), true);
        }
        let Some(db) = self.connection.database.clone() else { return };
        // Rows still streaming hold the session: they stop here (as on
        // switching tabs), or the lookup would wait for the last of them.
        self.close_stream();
        let send = self.sender();
        self.say_following(t!("follow.looking_up", what = found.title));
        tokio::spawn(async move {
            let result = db.run(&found.sql, MAX_ROWS + 1).await.map_err(|e| crate::db::error_message(&e));
            send(DbEventKind::Followed(Box::new((found, result))));
        });
    }

    pub(in crate::app) fn followed(&mut self, found: Followed, result: Result<QueryOutcome, String>) {
        // Another tab (or connection) since: its pop-over, and `e` there,
        // would be for the wrong database.
        if found.asked_from != (self.tabs[self.active_tab].id, self.tabs[self.active_tab].conn) {
            return;
        }
        let outcome = match result {
            Ok(outcome) => outcome,
            Err(e) => return self.set_status(t!("follow.lookup_failed", what = found.title, e = e), true),
        };
        // "Loading foreign keys…", "Looking up…": done.
        let said = self.notes.following.take();
        if said.is_some() && self.notes.results_note.as_ref().map(|(m, _)| m) == said.as_ref() {
            self.notes.results_note = None;
        }
        self.set_status(String::new(), false);
        // Only those shown are kept (and copied).
        let more = outcome.rows.len() > MAX_ROWS;
        let rows =
            FollowedRows { more, columns: outcome.columns, rows: outcome.rows.into_iter().take(MAX_ROWS).collect() };
        let text = rows.text(true);
        self.popups.cell_view = Some(CellView {
            follow: Some((found.tab_name, found.sql)),
            followed: Some(rows),
            ..CellView::new(format!("→ {}", found.title), text)
        });
    }

    /// `e` in the pop-over: the lookup in a tab of its own, run.
    pub(in crate::app) fn open_followed(&mut self, tab: String, sql: &str) {
        self.popups.cell_view = None;
        self.new_tab(Some(tab), sql, None);
        self.execute_all();
    }

    /// What to look up for the selected cell, or `None` while the tables'
    /// details are loading. The column is looked for among the foreign
    /// keys of the tables the query reads (a join's too): it must be one
    /// in exactly one of them.
    fn foreign_key_query(&mut self) -> Result<Option<Followed>, String> {
        let results = self.tab.grid.results.as_ref().ok_or(t!("rows.no_results"))?;
        let row = *self
            .tab
            .grid
            .view
            .get(self.tab.grid.table_state.selected().ok_or(t!("follow.no_row_selected"))?)
            .ok_or(t!("follow.no_row_selected"))?;
        let column = results.columns.get(self.tab.grid.selected_col).ok_or(t!("follow.no_column"))?.clone();
        let value = results.rows[row][self.tab.grid.selected_col].clone().ok_or(t!("follow.value_null"))?;
        let (sql, _) = self.tab.last_sql.as_ref().ok_or(t!("rows.no_query"))?;
        let engine = self.engine();
        let sources = query_tables(sql, engine);
        if sources.is_empty() {
            return Err(t!("follow.not_followable").into());
        }
        let panel = self.connection.schema.as_ref().ok_or(t!("rows.schema_loading"))?;
        let lower = |s: &str| s.to_lowercase();
        let mut found: Vec<usize> = sources
            .iter()
            .filter_map(|(schema, name)| {
                panel.tables.iter().position(|t| {
                    lower(&t.info.name) == lower(name)
                        && schema.as_ref().is_none_or(|s| lower(s) == lower(&t.info.schema))
                })
            })
            .collect();
        // One table written two ways (`public.t` and `t`) is one table.
        found.sort_unstable();
        found.dedup();
        if found.is_empty() {
            return Err(t!("follow.not_in_schema", table = sources[0].1));
        }
        // Each table's foreign keys, loaded first where they aren't yet.
        if let Some(&t) = found.iter().find(|&&t| panel.tables[t].details.is_none()) {
            // Loading them needs the session: rows still streaming stop.
            self.close_stream();
            self.pending_follow = true;
            self.request_details(t);
            return Ok(None);
        }
        let mut keys = Vec::new();
        for &t in &found {
            let table = &panel.tables[t];
            let details = table.details.as_ref().expect("loaded above");
            keys.extend(details.foreign_keys.iter().map(|fk| (t, fk)));
        }
        let matching: Vec<_> = keys.iter().filter(|(_, fk)| lower(&fk.column) == lower(&column)).collect();
        let (t, fk) = match matching.as_slice() {
            [one] => **one,
            [] if keys.is_empty() => return Err(t!("follow.no_keys", column = column)),
            [] => {
                let some: Vec<String> =
                    keys.iter().take(4).map(|(_, fk)| format!("{} → {}", fk.column, fk.target_table)).collect();
                return Err(t!("follow.not_a_key", column = column, keys = some.join(", ")));
            }
            _ => {
                let tables: Vec<&str> = matching.iter().map(|(t, _)| panel.tables[*t].info.name.as_str()).collect();
                return Err(t!("follow.several_tables", column = column, tables = tables.join(", ")));
            }
        };
        // SQLite may leave the target column unnamed: the primary key.
        let target_column = match &fk.target_column {
            Some(c) => c.clone(),
            None => panel
                .tables
                .iter()
                .find(|t| t.info.name == fk.target_table)
                .and_then(|t| t.columns.iter().find(|c| c.primary_key))
                .map_or_else(|| "rowid".to_string(), |c| c.name.clone()),
        };
        let source_schema = &panel.tables[t].info.schema;
        let qualified = sources.iter().any(|(s, _)| s.is_some()) || fk.target_schema != *source_schema;
        let table = if qualified {
            format!("{}.{}", engine.quote_ident(&fk.target_schema), engine.quote_ident(&fk.target_table))
        } else {
            engine.quote_ident(&fk.target_table)
        };
        let literal = crate::sql::params::literal(&value, engine);
        let filter = format!("{} = {literal}", engine.quote_ident(&target_column));
        let Some(dialect) = engine.dialect() else {
            return Err(t!("editor.no_sql", engine = engine.label()));
        };
        let sql = format!("{};", dialect.select_rows(&table, Some(&filter), None));
        Ok(Some(Followed {
            title: format!("{} · {target_column} = {}", fk.target_table, truncate_value(&value)),
            tab_name: format!("→ {}", fk.target_table),
            sql,
            asked_from: (self.tabs[self.active_tab].id, self.tabs[self.active_tab].conn),
        }))
    }
}

/// The tables `sql`'s last statement reads, as written (schema, name),
/// each once: its `FROM` and joins, CTEs left out.
fn query_tables(sql: &str, engine: crate::db::Engine) -> Vec<(Option<String>, String)> {
    let parsed = parse(sql, engine);
    let Some(Ok(statements)) = parsed.statements.last().map(|s| s.ast.as_ref()) else { return Vec::new() };
    let mut tables: Vec<(Option<String>, String)> = Vec::new();
    for scope in crate::sql::scope::lower(statements) {
        for table in &scope.tables {
            if let crate::sql::scope::Source::Table { schema, name } = &table.source
                && !scope.is_cte(&name.to_lowercase())
                && !tables.iter().any(|(s, n)| s == schema && n == name)
            {
                tables.push((schema.clone(), name.clone()));
            }
        }
    }
    tables
}

/// A value short enough for a title.
fn truncate_value(value: &str) -> String {
    let value = value.lines().next().unwrap_or_default();
    if value.chars().count() > 30 { value.chars().take(29).collect::<String>() + "…" } else { value.to_string() }
}
