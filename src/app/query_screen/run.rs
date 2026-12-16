//! Running queries: the checks before (connection, guards), the run
//! itself, more rows, cancelling and disconnecting.

use crate::app::*;
use crate::language::statements;

mod effects;

use effects::{cancel_on_server, check_guarded_read, fetch_page, run_query};

/// A run after this long without one first checks the server answers.
const CHECK_AFTER_IDLE: Duration = Duration::from_secs(60);

/// How long the server has to answer that check.
const ANSWER_WITHIN: Duration = Duration::from_secs(5);

impl App {
    /// Runs the selection if there is one, otherwise the whole editor.
    pub(in crate::app) fn execute_all(&mut self) {
        let text = self.tab.editor.text();
        match self.tab.editor.selection_offsets() {
            Some((a, b)) => self.execute(text[a..b].to_string(), a),
            None => self.execute(text, 0),
        }
    }

    /// Runs the selection if there is one, otherwise the statement at the cursor.
    pub(in crate::app) fn execute_current(&mut self) {
        if self.tab.editor.selection().is_some() {
            return self.execute_all();
        }
        if self.cursor_on_empty_line() {
            return self.set_status(t!("editor.no_statement").to_string(), true);
        }
        let text = self.tab.editor.text();
        match crate::language::statement_at(&text, self.tab.editor.cursor_offset(), self.engine()) {
            Some(stmt) => {
                let offset = stmt.as_ptr() as usize - text.as_ptr() as usize;
                self.execute(stmt.to_string(), offset);
            }
            None => self.set_status(t!("editor.no_statement").to_string(), true),
        }
    }

    /// The cursor is on an empty line: the statement at it is none, not
    /// the nearest one (which may not be the one meant).
    pub(in crate::app) fn cursor_on_empty_line(&self) -> bool {
        let (row, _) = self.tab.editor.cursor();
        self.tab.editor.lines().get(row).is_some_and(|l| l.trim().is_empty())
    }

    /// Checks what `sql` would do against the connection's mode, asking for
    /// confirmation where needed. `offset`: where `sql` starts in the editor.
    pub(in crate::app) fn execute(&mut self, sql: String, offset: usize) {
        self.execute_with(sql, offset, RunPurpose::Query);
    }

    pub(in crate::app) fn execute_with(&mut self, sql: String, offset: usize, purpose: RunPurpose) {
        // One query at a time per session: here, or on another tab of the
        // same connection, which is where Esc stops it.
        if self.tab.run.executing {
            return self.set_status(self.running_elsewhere(t!("run.wait_or_esc")), true);
        }
        if self.busy_conn_tab().is_some() {
            return self.set_status(self.running_elsewhere(t!("run.wait_or_esc_there")), true);
        }
        // An export of every row reads on the session until it's done.
        if self.exporting_here() {
            return self.set_status(t!("run.exporting_here").to_string(), true);
        }
        if self.connection.database.is_none() {
            return self.set_status(self.not_connected_message(), true);
        }
        if sql.trim().is_empty() {
            self.set_status(t!("run.nothing").to_string(), true);
            return;
        }
        if matches!(purpose, RunPurpose::Query) && self.ask_for_params(&sql, offset, false) {
            return;
        }
        self.check_and_run(sql, offset, purpose, None);
    }

    pub(in crate::app) fn not_connected_message(&self) -> String {
        let opening = self.reconnecting();
        if opening.is_empty() {
            t!("run.not_connected").to_string()
        } else {
            t!("run.still_reconnecting", names = opening.join(", "))
        }
    }

    /// Runs `sql` unless the connection's mode forbids it or it needs
    /// confirming first. `filled`: the parameters substituted into it.
    pub(in crate::app) fn check_and_run(
        &mut self,
        sql: String,
        offset: usize,
        purpose: RunPurpose,
        filled: Option<Filled>,
    ) {
        let infos = statements::analyze(&parse(&sql, self.engine()));
        if let Some(msg) = self.write_refusal(&sql, &infos, &purpose) {
            return self.set_status(msg, true);
        }
        let writes: Vec<&StatementInfo> = infos.iter().filter(|i| i.modifies()).collect();
        let risky: Vec<String> = infos.iter().filter_map(|i| i.risk.map(|r| format!("{r}: {}", i.summary))).collect();
        let production = self.connection.mode == ConnectionMode::Production && !writes.is_empty();
        if production || !risky.is_empty() {
            let message =
                if production { tn!("run.production_writes", writes.len()) } else { t!("run.destructive").to_string() };
            let mut details = risky;
            if production {
                details.extend(writes.iter().filter(|w| w.risk.is_none()).map(|w| w.summary.clone()));
            }
            details.truncate(6);
            // Writes can instead run in a transaction, to review first.
            let offer_transaction = !writes.is_empty()
                && self.connection.tx_mode == TxMode::AutoCommit
                && self.connection.txn == TxnState::Idle
                && matches!(purpose, RunPurpose::Query | RunPurpose::RowChange(_));
            let action = ConfirmAction::Run { sql, offset, infos, purpose, filled };
            self.popups.confirm = Some(Confirm { message, details, danger: true, action, offer_transaction });
            return;
        }
        // A read on production that would read a whole big table asks
        // first: planned (not run) in the background, then run or asked.
        let guarded = self.connection.mode == ConnectionMode::Production
            && self.settings.guard_rows > 0
            && matches!(purpose, RunPurpose::Query)
            && !infos.is_empty()
            && infos.iter().all(|i| i.kind == Kind::Read);
        if guarded && let Some(db) = self.connection.database.clone() {
            self.set_result_status(t!("run.checking_plan").to_string(), false);
            // Running, as far as the rest of the app goes: nothing else
            // starts, and Esc stops it.
            self.tab.run.executing = true;
            self.tab.run.extra.on_session = false;
            self.tab.run.since = Some(Instant::now());
            self.tab.run.holds_tabs = true;
            let send = self.sender();
            tokio::spawn(check_guarded_read(db, sql, offset, infos, filled, send));
            return;
        }
        self.run_writes(sql, offset, infos, purpose, filled);
    }

    /// After the plan of a read on production: runs it, or asks first when
    /// it would read a whole table of at least `guard_rows` rows.
    pub(in crate::app) fn guarded(
        &mut self,
        sql: String,
        offset: usize,
        infos: Vec<StatementInfo>,
        filled: Option<Filled>,
        scans: &Result<Vec<(String, f64)>, String>,
    ) {
        self.tab.run.executing = false;
        if std::mem::take(&mut self.tab.run.cancelling) {
            return self.set_status(t!("run.cancelled").to_string(), false);
        }
        #[expect(clippy::cast_precision_loss, reason = "a threshold")]
        let limit = self.settings.guard_rows as f64;
        // Its plan couldn't be had: how much it reads isn't known, so it's
        // asked, not let through.
        let (message, details) = match scans {
            Ok(scans) => (
                t!("run.big_read").to_string(),
                scans
                    .iter()
                    .filter(|(_, rows)| *rows >= limit)
                    .map(|(table, rows)| t!("run.full_scan", table = table, rows = crate::db::human_rows(*rows)))
                    .collect::<Vec<String>>(),
            ),
            Err(why) => (t!("run.unplanned_read").to_string(), vec![why.clone()]),
        };
        if details.is_empty() {
            return self.run_writes(sql, offset, infos, RunPurpose::Query, filled);
        }
        self.set_status(String::new(), false);
        self.popups.confirm = Some(Confirm {
            message,
            details,
            danger: true,
            action: ConfirmAction::RunHeavy { sql, offset, infos, filled },
            offer_transaction: false,
        });
    }

    /// Re-runs the last query with a larger row limit (read-only queries only,
    /// since it executes them again).
    pub(in crate::app) fn load_more(&mut self) {
        if self.tab.run.executing || self.busy_conn_tab().is_some() {
            return self.set_status(self.running_elsewhere(t!("run.load_more_after")), true);
        }
        if self.tab.run.stream.is_some() {
            if self.tab.run.fetching_more {
                self.tab.run.more_wanted = true;
                return self.set_status(t!("run.page_coming").to_string(), false);
            }
            return self.fetch_more(self.settings.row_limit * 10, true);
        }
        let Some(results) = &self.tab.grid.results else { return };
        if !results.truncated() && !self.tab.grid.cut_short {
            return self.set_status(t!("run.all_loaded").to_string(), false);
        }
        if !self.tab.last_query_infos.iter().all(|i| i.kind == Kind::Read) {
            return self.set_status(t!("run.reads_only_more").to_string(), true);
        }
        let Some((sql, offset)) = self.tab.last_sql.clone() else { return };
        self.tab.run.next.row_limit = Some((results.rows.len() * 10).min(MAX_ROW_LIMIT));
        let infos = self.tab.last_query_infos.clone();
        self.rerun_shown(sql, offset, infos);
    }

    /// Another tab whose query runs on this tab's connection: a session
    /// runs one statement at a time (and a cancel stops whatever runs on
    /// it), so this tab waits for it.
    pub(in crate::app) fn busy_conn_tab(&self) -> Option<usize> {
        let conn = self.tabs.get(self.active_tab)?.conn?;
        self.running_tabs().into_iter().find(|&i| i != self.active_tab && self.tabs[i].conn == Some(conn))
    }

    /// "One query at a time per session", naming the tab running it when
    /// that isn't this one (one
    /// on this tab's connection): which tab, on which connection, how to
    /// get there, then `then`.
    pub(in crate::app) fn running_elsewhere(&self, then: &str) -> String {
        let Some(t) = self.busy_conn_tab().filter(|_| !self.tab.run.executing) else {
            return t!("run.running", then = then);
        };
        let Some(tab) = self.tabs.get(t) else { return t!("run.running", then = then) };
        let on = tab.conn.and_then(|id| self.conn_name(id)).map(|n| format!(" on {n}")).unwrap_or_default();
        let go = if t < 9 {
            format!(
                "{}, ",
                t!(
                    "run.alt_goes",
                    key = format!("{} {}", self.keymap.first_label(crate::config::keys::Action::Palette), t + 1)
                )
            )
        } else {
            String::new()
        };
        t!("run.tab_running", tab = tab.name, on = on, go = go, then = then)
    }

    /// Settings changed by the last run (`USE`, `SET`…) are the session's
    /// alone: from then on plans aren't made on another connection.
    pub(in crate::app) fn note_session_changes(&mut self) {
        if self.tab.run.infos.iter().any(|i| i.kind == Kind::Session)
            && let Some(db) = &self.connection.database
        {
            db.mark_session_changed();
        }
    }

    pub(in crate::app) fn run_now(
        &mut self,
        sql: String,
        offset: usize,
        infos: Vec<StatementInfo>,
        purpose: RunPurpose,
        filled: Option<Filled>,
    ) {
        // A query's own result, unless it's the shown one run again.
        // (Taken whatever runs, so it can't outlive the run it was for.)
        let same_result = std::mem::take(&mut self.tab.run.next.same_result);
        let new_result = matches!(purpose, RunPurpose::Query) && !self.tab.run.next.watch && !same_result;
        // Anything else run stops watch mode.
        if !self.tab.run.next.watch {
            self.stop_watch(&format!(": {}", t!("run.another_query")));
            // The tab for what's coming, while it runs.
            match purpose {
                RunPurpose::Query => self.set_result_tab(ResultTab::Rows),
                RunPurpose::Explain => self.set_result_tab(ResultTab::Plan),
                _ => {}
            }
        }
        let Some(db) = self.connection.database.clone() else { return };
        // A still-open streamed result holds the session: close it (which
        // cancels it on the server) so this run can start; so does an export.
        self.stop_export();
        self.close_stream();
        self.popups.completion = None;
        // One read-only statement can be streamed page by page.
        let stream = matches!(purpose, RunPurpose::Query) && infos.len() == 1 && infos[0].kind == Kind::Read;
        self.tab.run.infos = infos;
        self.tab.run.purpose = purpose;
        self.tab.run.extra.vertical = false;
        if matches!(self.tab.run.purpose, RunPurpose::Query) {
            self.tab.run.extra.vertical = sql::ends_vertical(&sql, self.engine());
            let original = filled.as_ref().map_or(&sql, |f| &f.original);
            if new_result {
                self.open_run(Some((original, offset)));
            }
            // Remembered for "load more" and error locations; helper runs
            // (EXPLAIN, cell edits) don't replace them.
            self.tab.last_sql = Some((sql.clone(), offset));
            self.tab.last_filled.clone_from(&filled);
            self.tab.last_query_infos.clone_from(&self.tab.run.infos);
            // History keeps the placeholders, not the values, and no
            // statement that sets a password.
            if !sql::sets_password(original, self.engine()) {
                let conn = self.connection.form.label();
                self.history.push(original, Some(&conn));
            }
            self.tab.last_run_text = self.tab.editor.text();
        } else {
            self.tab.last_run_text.clear();
        }
        self.tab.last_run_offset = offset;
        self.tab.run.filled = filled;
        self.tab.run.sql.clone_from(&sql);
        // After a quiet while (or a lost connection), the server is asked
        // to answer first: a link that died meanwhile fails in seconds
        // rather than leaving the run waiting.
        let idle = self.connection.database.as_ref().map_or(Duration::ZERO, crate::db::Database::idle_for);
        let check_first = self.connection.state.is_lost() || idle >= CHECK_AFTER_IDLE;
        self.tab.run.extra.timed_out = None;
        self.tab.run.extra.started = Some(Instant::now());
        // The connection's own timeout (0 there lets its queries run), else
        // the one for every connection.
        let timeout = if self.connection.form.timeout.trim().is_empty() {
            (self.settings.query_timeout > 0).then(|| Duration::from_secs(self.settings.query_timeout))
        } else {
            self.connection.form.query_timeout().ok().flatten()
        };
        self.tab.run.extra.deadline = timeout.and_then(|limit| Some((Instant::now().checked_add(limit)?, limit)));
        self.tab.run.extra.offered_cancel = false;
        self.tab.run.extra.added_statements = 0;
        self.tab.run.extra.session_asked = None;
        self.tab.run.extra.session_asking = false;
        self.tab.run.extra.on_session = true;
        self.tab.error_marker = None;
        self.tab.run.executing = true;
        self.tab.run.db = Some(db.clone());
        self.tab.run.since = Some(Instant::now());
        // A read leaves the other tabs free meanwhile (see `in_tab`).
        self.tab.run.id = self.next_run_id();
        let reads = !self.tab.run.infos.is_empty() && self.tab.run.infos.iter().all(|i| i.kind == Kind::Read);
        let plan = self.tab.run.plan_request.as_ref().is_some_and(|(_, analyzed, _)| !analyzed);
        let free = match self.tab.run.purpose {
            RunPurpose::Query => reads,
            RunPurpose::Explain => plan,
            _ => false,
        };
        self.tab.run.holds_tabs = !free;
        self.set_result_status(t!("tabs.running").to_string(), false);
        let send = self.run_sender();
        let row_limit = self.tab.run.next.row_limit.take().unwrap_or(self.settings.row_limit);
        tracing::debug!(statements = self.tab.run.infos.len(), stream, row_limit, "run");
        let sql = if self.tab.run.extra.vertical { sql::without_vertical(&sql, self.engine()) } else { sql };
        self.tab.run.compared_with = None;
        self.tab.run.task = Some(tokio::spawn(run_query(db, sql, row_limit, stream, check_first, send)));
    }

    /// Asks the open stream for `rows` more rows (once at a time).
    /// `shown`: asked for with `M` (see [`RunEvent::MoreRows`]).
    pub(in crate::app) fn fetch_more(&mut self, rows: usize, shown: bool) {
        let Some(stream) = self.tab.run.stream.clone() else { return };
        if self.tab.run.fetching_more {
            return;
        }
        self.tab.run.fetching_more = true;
        let send = self.run_sender();
        let db = self.connection.database.clone();
        tokio::spawn(fetch_page(stream, db, rows, shown, send));
    }

    /// Adds a fetched page to the results, keeping the selection.
    /// `show`: asked for with `M`, so the first new row is selected.
    pub(in crate::app) fn append_rows(&mut self, page: Page, show: bool) {
        self.tab.run.fetching_more = false;
        // `M` pressed while this page came: before the stream may end with
        // it (then these were the last rows, and they're what it shows).
        let wanted = std::mem::take(&mut self.tab.run.more_wanted);
        let show = show || (wanted && page.done);
        let Some(results) = &mut self.tab.grid.results else { return };
        let start = results.rows.len();
        results.total_rows += page.rows.len() as u64;
        self.tab.grid.col_widths = widen_columns(std::mem::take(&mut self.tab.grid.col_widths), &page.rows);
        results.rows.extend(page.rows);
        if page.done {
            self.tab.run.set_stream(None);
        }
        let loaded = results.rows.len();
        if self.tab.grid.sort.is_some() || !self.tab.grid.filter.is_empty() {
            let selected = self.tab.grid.table_state.selected();
            self.tab.grid.view = compute_view(results, self.tab.grid.filter.text(), self.tab.grid.sort);
            // Sorted or filtered, the new rows are among the others: to
            // the first place one of them is (none may pass the filter).
            let first_new = show.then(|| self.tab.grid.view.iter().position(|&r| r >= start)).flatten();
            let kept = selected.map(|s| s.min(self.tab.grid.view.len().saturating_sub(1)));
            self.tab.grid.table_state.select(first_new.or(kept));
        } else {
            self.tab.grid.view.extend(start..loaded);
            if show && start < loaded {
                self.tab.grid.table_state.select(Some(start));
            }
        }
        let more = if self.tab.run.stream.is_some() { t!("run.more_as_you_scroll") } else { t!("run.all_rows_loaded") };
        self.set_status(format!("{} · {more}", t!("run.rows_loaded", n = loaded)), false);
        // `M`'s own rows, now that this page is in.
        if wanted && !page.done {
            self.fetch_more(self.settings.row_limit * 10, true);
        }
    }

    /// Near the end of the loaded rows of a streamed result, fetch more.
    pub(in crate::app) fn maybe_fetch_more(&mut self) {
        const LOOKAHEAD: usize = 50;
        // The stream's rows are the result's, not the plan's.
        if self.tab.plan_swapped {
            return;
        }
        let near_end = self.tab.grid.table_state.selected().is_some_and(|s| s + LOOKAHEAD >= self.tab.grid.view.len());
        if near_end {
            self.fetch_more(self.settings.row_limit, false);
        }
    }

    pub(in crate::app) fn cancel_query(&mut self) {
        // Cancelling failed (the server can't be reached to be told): Esc
        // again stops waiting here.
        if self.tab.run.cancel_failed {
            return self.stop_waiting();
        }
        if self.tab.run.cancelling {
            return;
        }
        // The run's own connection: another tab's may be shown now.
        let Some(db) = self.tab.run.db.clone().or_else(|| self.connection.database.clone()) else { return };
        let also = self.tab.run.compared_with.take();
        let behind_proxysql =
            db.ends_session_to_cancel() || also.as_ref().is_some_and(crate::db::Database::ends_session_to_cancel);
        // Behind ProxySQL with the run under way: its session ended.
        if behind_proxysql && self.tab.run.task.is_some() {
            return self.end_session_to_cancel(&db, also.as_ref());
        }
        self.tab.run.cancelling = true;
        self.tab.run.queued_plan = None;
        self.set_result_status(t!("run.cancelling").to_string(), false);
        // Behind ProxySQL before it (its plan check): stopped here, nothing
        // on the server ended.
        if behind_proxysql {
            return;
        }
        if let Some(also) = also {
            let cancel = also.cancel();
            tokio::spawn(async move { drop(cancel.await) });
        }
        let send = self.run_sender();
        tokio::spawn(cancel_on_server(db, send));
    }

    /// Behind ProxySQL: the run's given up on, and, if its statement is on
    /// the server, its session ended, which the ProxySQL running it stops
    /// it on (a cancel sent over another connection may reach another
    /// ProxySQL behind the same address), and a new one opened. Asked for
    /// before this returns, so a run started right after finds the new
    /// session, not the old. What the old one had is the reconnect's to
    /// say (on its own connection's report).
    /// A comparison's other connection (`also`) stops the same way, or by a
    /// cancel where it isn't behind ProxySQL.
    fn end_session_to_cancel(&mut self, db: &crate::db::Database, also: Option<&crate::db::Database>) {
        if let Some(task) = self.tab.run.task.take() {
            task.abort();
        }
        let stop = |db: &crate::db::Database| {
            if db.ends_session_to_cancel() {
                return db.end_to_cancel();
            }
            let cancel = db.cancel();
            tokio::spawn(async move { drop(cancel.await) });
            false
        };
        let ended = stop(db) | also.is_some_and(stop);
        self.tab.run.cancel_failed = false;
        self.tab.run.session_lost = false;
        self.tab.run.cancelling = true;
        self.tab.run.queued_plan = None;
        let why = if ended { t!("run.session_ended_to_cancel") } else { t!("run.cancelled_unsent") };
        // On the run's own result, not on one browsed meanwhile.
        self.show_running_result();
        self.on_query_failed(why, None, None);
        // What the run sent before it was given up isn't taken for this.
        self.tab.run.id = self.next_run_id();
    }

    /// Gives up on the running query without the server's word: its task is
    /// dropped, and the session with it (the next run opens a new one). The
    /// query may still run on the server until it notices.
    pub(in crate::app) fn stop_waiting(&mut self) {
        self.tab.run.cancel_failed = false;
        self.tab.run.session_lost = false;
        self.tab.run.cancelling = false;
        if let Some(task) = self.tab.run.task.take() {
            task.abort();
        }
        if let Some(db) = self.tab.run.db.as_ref().or(self.connection.database.as_ref()) {
            db.abandon_session();
        }
        self.show_running_result();
        self.on_query_failed(
            "stopped waiting: the server doesn't answer, so it couldn't be told to cancel (the query may still \
             run there); the next run reconnects",
            None,
            None,
        );
        self.tab.run_error_cause = ErrorCause::StoppedWaiting;
    }

    /// Disconnects, always asking first while connected (`d` is also the
    /// navigator's "definition"): that a transaction would be rolled back,
    /// when one is open.
    pub(in crate::app) fn request_disconnect(&mut self) {
        if !self.connected() {
            return self.disconnect();
        }
        // Always asked: Ctrl+K d is easily pressed for the navigator's own
        // `d` (a table's definition), and it drops the session.
        let idle = self.connection.txn == TxnState::Idle;
        let running = self.running_here();
        self.popups.confirm = Some(Confirm {
            message: if idle {
                t!("run.disconnect_ask", name = self.connection.form.short_name())
            } else {
                t!("run.disconnect_rollback").to_string()
            },
            details: if running { vec![t!("run.disconnect_cancels").to_string()] } else { vec![] },
            danger: !idle || running,
            action: ConfirmAction::Disconnect,
            offer_transaction: false,
        });
    }
}

impl Run {
    /// A new stream of rows, or none: an `M` waiting for the old one's
    /// page is forgotten with it.
    pub(in crate::app) fn set_stream(&mut self, stream: Option<RowStream>) {
        self.stream = stream;
        self.more_wanted = false;
    }
}

/// The query running, one at a time across the tabs: whose it is, on
/// which connection, since when, and what it's for.
#[derive(Default)]
pub struct Run {
    /// One-shot options consumed by the next run.
    pub(in crate::app) next: NextRun,
    /// A query (or check, or comparison) is running.
    pub executing: bool,
    /// The kept result the running query fills (its id, the result's
    /// place), noted when another is shown meanwhile: its outcome goes
    /// there, shown again.
    pub(in crate::app) slot: Option<(RunId, usize)>,
    /// Which run the events in flight are for.
    pub(in crate::app) id: RunId,
    /// When the running query (or check, or comparison) started.
    pub(in crate::app) since: Option<Instant>,
    /// A write, a check or a comparison: every tab stays where it is until
    /// it ends. (A read leaves the others free, and runs on in its tab.)
    pub(in crate::app) holds_tabs: bool,
    /// The connection the running query runs on: cancelled there, whichever
    /// tab (and connection) is shown meanwhile.
    pub(in crate::app) db: Option<Database>,
    /// Purpose of the next run, and of the one in flight.
    pub(in crate::app) purpose: RunPurpose,
    /// Timeout and review state of the running query.
    pub(in crate::app) extra: RunExtra,
    /// Its cancel was asked for and hasn't come back yet.
    pub cancelling: bool,
    /// Cancelling the running query failed: Esc again stops waiting.
    pub cancel_failed: bool,
    /// Why Esc stops waiting now: the server no longer runs the session
    /// (no cancel was refused), said so where the run's shown.
    pub session_lost: bool,
    /// Further rows of the current (streamed) result, fetched on demand.
    pub stream: Option<RowStream>,
    /// More rows of the stream are on their way.
    pub fetching_more: bool,
    /// `M` was pressed while they were: its rows are fetched once they've
    /// come (for this stream only; [`Run::set_stream`] forgets it).
    pub(in crate::app) more_wanted: bool,
    /// What the statements of the running query do (for transaction tracking).
    pub(in crate::app) infos: Vec<StatementInfo>,
    /// Parameter substitutions in the last run, for mapping error positions.
    pub(in crate::app) filled: Option<Filled>,
    /// The SQL running: a failure says if it uses what the server is too
    /// old for.
    pub(in crate::app) sql: String,
    /// The failure that came is a syntax error or an unknown function
    /// (`db::missing_feature`), for `on_query_failed`.
    pub(in crate::app) missing_feature: bool,
    /// The running connect or query task, aborted on cancel/disconnect.
    pub(in crate::app) task: Option<JoinHandle<()>>,
    /// A comparison's other connection, running the same statement: its
    /// query's stopped with this one's.
    pub(in crate::app) compared_with: Option<crate::db::Database>,
    /// The statement of the EXPLAIN on its way, and whether it's ANALYZE.
    /// And the editor line it starts on.
    pub(in crate::app) plan_request: Option<(String, bool, usize)>,
    /// F7 while a query ran: the statement to plan (and its line) next.
    pub(in crate::app) queued_plan: Option<(String, usize)>,
}

/// Options consumed by the next query run only.
#[derive(Default)]
pub(in crate::app) struct NextRun {
    /// It's watch mode's (others stop it).
    pub(in crate::app) watch: bool,
    /// It's the shown result's again (`M`, after a row change): it
    /// replaces that result instead of keeping a new one.
    pub(in crate::app) same_result: bool,
    /// Its row limit, instead of the setting's.
    pub(in crate::app) row_limit: Option<usize>,
}

/// Extra state of the running query.
#[derive(Default)]
pub(in crate::app) struct RunExtra {
    /// When it hits the connection's timeout, and the timeout.
    pub(in crate::app) deadline: Option<(Instant, Duration)>,
    /// It was cancelled by the timeout.
    pub(in crate::app) timed_out: Option<Duration>,
    /// It was started by `run_in_transaction`.
    pub(in crate::app) reviewing: bool,
    /// It is a dry run, rolled back when it ends.
    pub(in crate::app) dry_run: Option<super::review::DryRun>,
    /// It's a sandbox step: added to the sandbox when it ends well.
    pub(in crate::app) sandbox_step: Option<super::sandbox::PendingStep>,
    /// Said before the next result's status (what an edit just did).
    pub(in crate::app) status_prefix: Option<String>,
    /// When it started, to announce a long run's end.
    pub(in crate::app) started: Option<Instant>,
    /// It ended a statement with `\G`: show the result one column per line.
    pub(in crate::app) vertical: bool,
    /// It ran past `long_query`, and the status bar said how to cancel it.
    pub(in crate::app) offered_cancel: bool,
    /// Statements the run put before yours (a review's `BEGIN`, a sandbox
    /// step's savepoint): not counted in the result's "n statements".
    pub(in crate::app) added_statements: usize,
    /// When the server was last asked whether it still runs this, and
    /// whether its answer is on its way (`App::watch_session_tick`).
    pub(in crate::app) session_asked: Option<Instant>,
    pub(in crate::app) session_asking: bool,
    /// What runs is a statement on the session, which the server can say
    /// it's running (not a plan checked first on another connection).
    pub(in crate::app) on_session: bool,
}

/// What a run's result is for.
#[derive(Default)]
pub enum RunPurpose {
    /// Show the result set.
    #[default]
    Query,
    /// Show the query plan in the QUERY PLAN tab.
    Explain,
    /// An UPDATE saving one edited cell; on success the cell is updated in
    /// place instead of replacing the results.
    CellEdit { row: usize, col: usize, value: Option<String> },
    /// COMMIT or ROLLBACK of a reviewed transaction: keeps the results.
    TxControl(TxEnd),
    /// An INSERT or DELETE from the result grid ("Added"/"Deleted"); the
    /// query runs again afterwards.
    RowChange(&'static str),
    /// Back to before sandbox step `number`: it failed, or (`undo`) the
    /// user undid it.
    SandboxBack { number: usize, undo: bool },
}
