//! Comparing this tab's connection with another open one: their schemas,
//! or the rows the statement at the cursor returns on each.

use crate::app::*;
use crate::language::statements;
use crate::transfer::diff::{self, Side, TableShape};

/// The other side of a comparison, as it was when it started.
pub struct Other {
    pub id: ConnId,
    pub name: String,
    pub engine: Engine,
}

/// Both sides' tables for a schema comparison.
pub type Shapes = (Vec<TableShape>, Vec<TableShape>);

/// A schema with each table's indexes and foreign keys.
async fn shapes(db: &Database) -> Result<Vec<TableShape>, String> {
    let catalog = db.catalog(false).await.map_err(|e| crate::db::error_message(&e))?;
    let mut out = Vec::with_capacity(catalog.len());
    for (info, columns) in catalog {
        // Details may need privileges the user lacks: then only columns are compared.
        let details = db.table_details(&info.schema, &info.name).await.ok();
        out.push(TableShape { info, columns, details });
    }
    Ok(out)
}

impl App {
    /// The other tabs' open connections: id and name.
    pub(in crate::app) fn other_connections(&self) -> Vec<(ConnId, String)> {
        self.parked_connections()
            .into_iter()
            .filter(|(id, _, _)| Some(*id) != self.connection.slots.active)
            .map(|(id, _, form)| (id, form.short_name()))
            .collect()
    }

    /// The connection to compare with: `id`, or the only other one.
    fn compare_target(&mut self, id: Option<ConnId>) -> Option<(Database, Other)> {
        if self.connection.database.is_none() {
            self.set_status(self.not_connected_message(), true);
            return None;
        }
        let others = self.other_connections();
        let id = match (id, others.as_slice()) {
            (Some(id), _) => id,
            (None, [(id, _)]) => *id,
            (None, []) => {
                self.set_status(t!("compare.need_other").into(), true);
                return None;
            }
            (None, _) => {
                self.set_status(t!("compare.pick").into(), true);
                return None;
            }
        };
        let (_, db, form) = self.parked_connections().into_iter().find(|(i, _, _)| *i == id)?;
        let other = Other { id, name: form.short_name(), engine: db.engine() };
        Some((db.clone(), other))
    }

    /// Compares this tab's schema with another connection's.
    pub(in crate::app) fn compare_schema(&mut self, id: Option<ConnId>) {
        if self.tab.run.executing {
            return;
        }
        let Some(db) = self.connection.database.clone() else {
            return self.set_status(self.not_connected_message(), true);
        };
        let Some((there, other)) = self.compare_target(id) else { return };
        // An open stream holds this side's session.
        self.tab.run.set_stream(None);
        self.set_status(t!("compare.comparing_schema", name = other.name), false);
        let send = self.sender();
        tokio::spawn(async move {
            let (a, b) = tokio::join!(shapes(&db), shapes(&there));
            let result = match (a, b) {
                (Ok(a), Ok(b)) => Ok((a, b)),
                (Err(e), _) => Err(t!("compare.read_failed_here", e = e)),
                (_, Err(e)) => Err(t!("compare.read_failed_there", name = other.name, e = e)),
            };
            send(DbEventKind::SchemaCompared { other, result });
        });
    }

    pub(in crate::app) fn schema_compared(&mut self, other: &Other, result: Result<Shapes, String>) {
        let (here, there) = match result {
            Ok(shapes) => shapes,
            Err(e) => return self.set_status(e, true),
        };
        let this = self.connection.form.short_name();
        let diff = diff::schema_diff(
            &here,
            &there,
            Side { name: &this, engine: self.engine() },
            Side { name: &other.name, engine: other.engine },
        );
        let status = if diff.differences == 0 {
            t!("compare.schemas_match", this = this, name = other.name)
        } else {
            tn!("compare.differences", diff.differences, this = this, name = other.name)
        };
        self.log(status.clone(), false);
        self.set_status(status, false);
        let mut text = diff.report;
        if !diff.sql.is_empty() {
            text = format!("{text}\n\n{}", diff.sql);
        }
        let sql = (!diff.sql.is_empty()).then_some((diff.sql, other.id));
        self.popups.cell_view = Some(CellView {
            sql,
            ..CellView::new(format!("{} · {this} ↔ {}", t!("compare.schema_title"), other.name), text)
        });
    }

    /// The project's schema snapshots, newest first.
    pub(in crate::app) fn snapshots(&self) -> Vec<crate::transfer::snapshots::Saved> {
        match (&self.data_dir, &self.current_project) {
            (Some(dir), Some(id)) => crate::transfer::snapshots::list(&crate::transfer::snapshots::dir(dir, id)),
            _ => Vec::new(),
        }
    }

    /// Saves this connection's schema to a file, to compare with later.
    pub(in crate::app) fn snapshot_schema(&mut self) {
        let Some(db) = self.connection.database.clone() else {
            return self.set_status(self.not_connected_message(), true);
        };
        let (Some(dir), Some(id)) = (&self.data_dir, &self.current_project) else { return };
        let dir = crate::transfer::snapshots::dir(dir, id);
        let connection = self.connection.form.short_name();
        self.tab.run.set_stream(None);
        self.set_status(t!("compare.saving_snapshot", connection = connection), false);
        let send = self.sender();
        tokio::spawn(async move {
            let saved = async {
                let tables = shapes(&db).await?;
                let now = chrono::Local::now();
                let taken = now.to_rfc3339_opts(chrono::SecondsFormat::Secs, false);
                let snapshot = crate::transfer::snapshots::Snapshot {
                    connection,
                    engine: db.engine(),
                    taken,
                    tables,
                    fk_rules: true,
                };
                let path = crate::transfer::snapshots::save(&dir, &snapshot, now).map_err(|e| format!("{e:#}"))?;
                Ok((path, snapshot.tables.len()))
            }
            .await;
            send(DbEventKind::SnapshotSaved(saved));
        });
    }

    pub(in crate::app) fn snapshot_saved(&mut self, result: Result<(PathBuf, usize), String>) {
        match result {
            Ok((path, tables)) => {
                let status = t!("compare.snapshot_saved", tables = tables, path = path.display());
                self.log(status.clone(), false);
                self.set_status(status, false);
            }
            Err(e) => self.set_status(t!("compare.snapshot_failed", e = e), true),
        }
    }

    /// Compares this connection's schema now with snapshot `index` (in
    /// [`Self::snapshots`]): what changed since.
    pub(in crate::app) fn compare_snapshot(&mut self, index: usize) {
        let Some(db) = self.connection.database.clone() else {
            return self.set_status(self.not_connected_message(), true);
        };
        let Some(saved) = self.snapshots().into_iter().nth(index) else { return };
        self.tab.run.set_stream(None);
        self.set_status(t!("compare.comparing_snapshot", connection = saved.connection, taken = saved.taken), false);
        let send = self.sender();
        tokio::spawn(async move {
            let result = async {
                let snapshot = crate::transfer::snapshots::load(&saved.path).map_err(|e| format!("{e:#}"))?;
                let now = shapes(&db).await?;
                // One taken before keys kept their rules: not a change.
                let snapshot = snapshot.without_unknown_rules(&now);
                Ok((now, snapshot))
            }
            .await;
            send(DbEventKind::SnapshotCompared(result));
        });
    }

    pub(in crate::app) fn snapshot_compared(
        &mut self,
        result: Result<(Vec<TableShape>, crate::transfer::snapshots::Snapshot), String>,
    ) {
        let (now, snapshot) = match result {
            Ok(both) => both,
            Err(e) => return self.set_status(e, true),
        };
        let this = t!("compare.now", name = self.connection.form.short_name());
        let then =
            t!("compare.the_snapshot", connection = snapshot.connection, taken = snapshot.taken.replace('T', " "));
        let diff = diff::schema_diff(
            &now,
            &snapshot.tables,
            Side { name: &this, engine: self.engine() },
            Side { name: &then, engine: snapshot.engine },
        );
        let status = if diff.differences == 0 {
            t!("compare.no_changes", then = then)
        } else {
            tn!("compare.changes_since", diff.differences, then = then)
        };
        self.log(status.clone(), false);
        self.set_status(status, false);
        // "Only here" is what was added since; the SQL would bring a copy of
        // the database as it was then up to now.
        let mut text = diff.report;
        if !diff.sql.is_empty() {
            text = format!("{text}\n\n{}\n\n{}", t!("compare.changes_as_sql"), diff.sql);
        }
        self.popups.cell_view = Some(CellView::new(format!("{} · {this} ↔ {then}", t!("compare.schema_title")), text));
    }

    /// Runs the selection, or the statement at the cursor, on this and
    /// another connection and shows the rows that differ.
    pub(in crate::app) fn compare_rows(&mut self, id: Option<ConnId>) {
        if self.tab.run.executing {
            return;
        }
        let Some(db) = self.connection.database.clone() else {
            return self.set_status(self.not_connected_message(), true);
        };
        let Some(sql) = self.statement_or_selection() else {
            return self.set_status(t!("compare.no_statement").to_string(), true);
        };
        let infos = statements::analyze(&parse(&sql, self.engine()));
        if infos.is_empty() || infos.iter().any(|i| i.kind != Kind::Read) {
            return self.set_status(t!("compare.reads_only").into(), true);
        }
        let Some((there, other)) = self.compare_target(id) else { return };
        self.tab.run.set_stream(None);
        self.tab.run.executing = true;
        // Two servers' sessions at once: not one to watch.
        self.tab.run.extra.on_session = false;
        self.tab.run.since = Some(Instant::now());
        self.tab.run.holds_tabs = true;
        self.set_result_status(t!("compare.running_both", name = other.name), false);
        self.tab.run.compared_with = Some(there.clone());
        let send = self.sender();
        let limit = self.settings.row_limit;
        self.tab.run.task = Some(tokio::spawn(async move {
            let (a, b) = tokio::join!(db.run(&sql, limit), there.run(&sql, limit));
            let result = match (a, b) {
                (Ok(a), Ok(b)) => Ok((a, b)),
                (Err(e), _) => Err(t!("compare.here_failed", e = crate::db::error_message(&e))),
                (_, Err(e)) => Err(format!("On {}: {}", other.name, crate::db::error_message(&e))),
            };
            send(DbEventKind::RowsCompared { other, result: Box::new(result) });
        }));
    }

    pub(in crate::app) fn rows_compared(
        &mut self,
        other: &Other,
        result: Result<(QueryOutcome, QueryOutcome), String>,
    ) {
        self.tab.run.executing = false;
        self.tab.run.task = None;
        self.tab.run.compared_with = None;
        // A plan asked for meanwhile: the comparison is shown instead.
        self.tab.run.queued_plan = None;
        let compared = result.and_then(|(here, there)| {
            let truncated = here.truncated() || there.truncated();
            diff::row_diff(&here, &there).map(|d| (d, truncated, here.rows.len()))
        });
        let (diff, truncated, rows) = match compared {
            Ok(d) => d,
            Err(e) => {
                self.log(e.clone(), true);
                self.set_result_status(e, true);
                return;
            }
        };
        // Kept as a result of its own.
        self.open_run(None);
        self.show_results(diff.outcome);
        // The rows are a comparison, not a table's: nothing to edit or re-run.
        self.tab.last_sql = None;
        self.tab.last_query_infos.clear();
        let by = diff.key.map(|k| format!(" {}", t!("compare.by_key", key = k))).unwrap_or_default();
        let mut status = if diff.only_here + diff.only_there + diff.changed == 0 {
            t!("compare.rows_match", same = diff.same, name = other.name)
        } else {
            t!(
                "compare.rows_differ",
                by = by,
                name = other.name,
                here = diff.only_here,
                there = diff.only_there,
                changed = diff.changed,
                same = diff.same
            )
        };
        if truncated {
            let _ = write!(status, " ({})", t!("compare.first_rows", rows = rows));
        }
        self.log(status.clone(), false);
        self.set_result_status(status, false);
        self.set_result_tab(ResultTab::Rows);
        self.focus = Focus::Results;
    }
}
