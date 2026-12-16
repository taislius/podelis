//! The query screen's tabs: each one's editor, results and run, kept while
//! another is shown, and their prompts (renaming, the tab list).
//!
//! The active tab's state is `App::tab`; inactive tabs are "parked" as a
//! [`TabState`] and swapped in on switching.

use crate::config::store::ProjectId;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::app::*;
use crate::config::library::{self, Library, SavedQueryId};

/// A tab's state: the active tab's is `App::tab`, the others are parked.
#[derive(Default)]
pub struct TabState {
    pub editor: TextEditor,
    pub grid: ResultGrid,
    /// The last SQL run and its editor offset, for "load more rows" and
    /// cell editing, with what its statements do.
    pub(in crate::app) last_sql: Option<(String, usize)>,
    pub(in crate::app) last_query_infos: Vec<StatementInfo>,
    /// Editor text when the last query was sent.
    pub(in crate::app) last_run_text: String,
    /// Byte offset in the editor where the SQL last sent to the server
    /// starts, so error positions can be mapped back.
    pub(in crate::app) last_run_offset: usize,
    /// Range the server reported an error at, underlined in the editor.
    pub error_marker: Option<(Pos, Pos)>,
    /// A possible syntax problem found by `sqlparser` (advisory only).
    pub syntax_hint: Option<SyntaxHint>,
    /// The last EXPLAIN output, formatted, for the QUERY PLAN tab.
    pub plan: Option<crate::db::Plan>,
    /// What that plan is for, and when it was made.
    pub plan_source: Option<PlanSource>,
    pub result_tab: ResultTab,
    /// Scroll offset of the MESSAGES / QUERY PLAN tabs, down and across.
    pub tab_scroll: u16,
    /// Lines of the plan's text selected (where it started, where it is
    /// now; from 0): kept by line, so scrolling keeps it whole.
    pub plan_selected: Option<(usize, usize)>,
    pub tab_hscroll: u16,
    /// A plan that's a table (MySQL's classic EXPLAIN) as a grid, so the
    /// results' keys work on it. While QUERY PLAN shows it, it's swapped
    /// into `grid` and this holds the result's grid.
    pub plan_grid: Option<Box<ResultGrid>>,
    pub plan_swapped: bool,
    /// The results kept from its runs, oldest first (`runs.rs`); the one
    /// shown is `run_at`, and how many have been made numbers the next.
    pub runs: Vec<super::results::runs::KeptRun>,
    pub run_at: usize,
    pub(in crate::app) runs_made: usize,
    /// Why the run shown has no result: its error…
    pub run_error: Option<String>,
    /// …and whose fault it is, as the error said when it came…
    pub run_error_cause: ErrorCause,
    /// …whether the server has answered a check since (the link's fault,
    /// over now: no longer said in red)…
    pub run_error_answered: bool,
    /// …and where in the editor it failed, if the server said.
    pub run_error_place: Option<(Pos, Pos)>,
    /// The parameters the shown result's query ran with, to run it again.
    pub(in crate::app) last_filled: Option<Filled>,
    /// Its query: running, or the last one's state. Each tab has its own,
    /// so tabs on different connections run at the same time.
    pub run: Run,
    /// Vim's mode and what's typed of a command, in this tab.
    pub(in crate::app) vim: crate::app::query_screen::editor::vim::VimTab,
}

/// Whose fault a run's error is: what the results say to do about it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ErrorCause {
    /// The statement's: fix it in the editor.
    #[default]
    Sql,
    /// The link's (no answer, couldn't reconnect): check the network.
    Link,
    /// The link dropped and a new session is open: nothing to fix in the
    /// SQL; whether it ran may not be known.
    Reconnected,
    /// Given up on without the server's word (Esc twice): the query may
    /// still run there. A server answering again doesn't make that untrue,
    /// so a connection check leaves it.
    StoppedWaiting,
}

/// The statement a plan or a result was made for.
#[derive(Clone, Debug)]
pub struct PlanSource {
    pub sql: String,
    /// EXPLAIN ANALYZE (it ran) rather than EXPLAIN.
    pub analyzed: bool,
    /// The editor line it started on then (from 0).
    pub line: usize,
    pub at: chrono::DateTime<chrono::Local>,
    /// `find_in` for an editor version, drawn every frame.
    found: std::cell::Cell<Option<(u64, Option<Found>)>>,
    /// A script's statements, each a source of its own: split once.
    parts: std::cell::OnceCell<Vec<PlanSource>>,
    /// The engine it ran on, which says how it splits (`None`: unknown).
    engine: Option<Engine>,
}

impl PlanSource {
    /// For `sql`, on editor line `line`, made now.
    pub fn new(sql: String, analyzed: bool, line: usize) -> Self {
        PlanSource {
            sql,
            analyzed,
            line,
            at: chrono::Local::now(),
            found: std::cell::Cell::default(),
            parts: std::cell::OnceCell::new(),
            engine: None,
        }
    }

    /// Written for `engine`: its statements can be told apart (see
    /// [`Self::statement`]).
    pub fn on(self, engine: Engine) -> Self {
        PlanSource { engine: Some(engine), ..self }
    }

    /// Statement `n` (from 1) of this script, which ran as `of` statements:
    /// what a script's result set was made by. `None` for one statement, or
    /// when the script splits otherwise than it ran (a `CALL`'s extra
    /// result), so `n` can't be trusted to point into it.
    pub fn statement(&self, n: usize, of: usize) -> Option<&PlanSource> {
        let engine = self.engine?;
        let parts = self.parts.get_or_init(|| {
            // Where each is in the script, not a search (a repeat would fool it).
            crate::language::statement_ranges(&self.sql, engine)
                .into_iter()
                .map(|range| {
                    let line = self.line + self.sql[..range.start].matches('\n').count();
                    let sql = self.sql[range].to_string();
                    PlanSource { at: self.at, ..PlanSource::new(sql, self.analyzed, line).on(engine) }
                })
                .collect()
        });
        if parts.len() < 2 || parts.len() != of || n == 0 {
            return None;
        }
        parts.get(n - 1)
    }

    /// `find_in` the editor's text, worked out again only once it changed.
    pub fn find_in_editor(&self, editor: &TextEditor) -> Option<Found> {
        if let Some((version, found)) = self.found.get()
            && version == editor.version()
        {
            return found;
        }
        let found = self.find_in(&editor.text());
        self.found.set(Some((editor.version(), found)));
        found
    }

    /// Where the statement is in `text` now: the copy nearest the line it
    /// was on (lines above it may have come or gone), laid out maybe
    /// otherwise (its line breaks and indents). `None` once it's been
    /// edited.
    pub fn find_in(&self, text: &str) -> Option<Found> {
        let sql = self.sql.trim();
        let first = sql.split_whitespace().next()?;
        let nearest = |at: &mut dyn Iterator<Item = (usize, usize)>| {
            let mut line = 0;
            let mut counted = 0;
            at.map(|(start, len)| {
                line += text[counted..start].matches('\n').count();
                counted = start;
                let end = start + len;
                Found { start, end, line, last_line: line + text[start..end].matches('\n').count() }
            })
            .min_by_key(|f| f.line.abs_diff(self.line))
        };
        // As it was written, the quick way; else laid out otherwise, tried
        // only where its first word is (a long script has its first
        // character everywhere).
        nearest(&mut text.match_indices(sql).map(|(start, _)| (start, sql.len()))).or_else(|| {
            nearest(&mut text.match_indices(first).filter_map(|(start, _)| {
                // A backslash escapes in a MySQL string, not in a
                // standard one (PostgreSQL's 'C:\'): both tried.
                let rest = &text[start..];
                Some((start, laid_out_as(sql, rest, true).or_else(|| laid_out_as(sql, rest, false))?))
            }))
        })
    }
}

/// How long `sql` is at the start of `text`, laid out maybe otherwise:
/// the same characters, a run of whitespace (a line break, an indent)
/// wherever it has one and nowhere else; inside quotes (a string, a quoted
/// name) every character as it was, a backslash escaping the next one if
/// `escapes`. `None` if it isn't there.
fn laid_out_as(sql: &str, text: &str, escapes: bool) -> Option<usize> {
    /// Where the statement's text is: in code, a quote (and right after a
    /// backslash in one), or a comment.
    #[derive(Clone, Copy, PartialEq)]
    enum In {
        Code,
        Quote(char),
        Escaped(char),
        LineComment,
        BlockComment,
    }
    let (mut want, mut have) = (sql.chars().peekable(), text.char_indices().peekable());
    let mut at = In::Code;
    let mut previous = ' ';
    while let Some(c) = want.next() {
        let next = want.peek().copied();
        let was = at;
        at = match at {
            In::Code if matches!(c, '\'' | '"' | '`') => In::Quote(c),
            In::Code if c == '-' && next == Some('-') => In::LineComment,
            In::Code if c == '/' && next == Some('*') => In::BlockComment,
            // A doubled quote leaves and comes back in.
            In::Quote(q) if c == q => In::Code,
            In::Quote(q) if escapes && c == '\\' => In::Escaped(q),
            In::Escaped(q) => In::Quote(q),
            In::LineComment if c == '\n' => In::Code,
            In::BlockComment if previous == '*' && c == '/' => In::Code,
            other => other,
        };
        previous = c;
        // Spaces inside a quote are its own; elsewhere (comments too) any
        // run of them may be laid out otherwise, but a line comment's end
        // stays a line's end.
        if c.is_whitespace() && !matches!(was, In::Quote(_) | In::Escaped(_)) {
            let mut ends_comment = was == In::LineComment && c == '\n';
            while let Some(w) = want.next_if(|w| w.is_whitespace() && !(at == In::LineComment && *w == '\n')) {
                ends_comment |= at == In::LineComment && w == '\n';
            }
            let mut run = String::new();
            // (In a line comment both stop at its end, the line break
            // compared on its own next.)
            while let Some((_, h)) = have.next_if(|(_, h)| h.is_whitespace() && !(at == In::LineComment && *h == '\n'))
            {
                run.push(h);
            }
            // Spaces ending a line comment may be gone (or come) with its
            // line break.
            let trailing =
                at == In::LineComment && want.peek() == Some(&'\n') && have.peek().is_none_or(|(_, h)| *h == '\n');
            if (run.is_empty() && !trailing) || (ends_comment && !run.contains('\n')) {
                return None;
            }
        } else if have.next()?.1 != c {
            return None;
        }
    }
    Some(have.peek().map_or(text.len(), |(i, _)| *i))
}

/// Where a result's statement is in the editor now (`PlanSource::find_in`):
/// its bytes and its first and last lines (from 0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Found {
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub last_line: usize,
}

fn swap_tab(app: &mut App, state: &mut TabState) {
    std::mem::swap(&mut app.tab, state);
}

/// A tab's name and the saved query it belongs to, if any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabMeta {
    pub(in crate::app) id: TabId,
    pub name: String,
    pub saved_id: Option<SavedQueryId>,
    /// The tab's connection (an id into the app's connections).
    pub conn: Option<ConnId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TabPromptKind {
    /// Save the active tab to the library as "group/name".
    SaveAs,
    /// Rename the active tab (and its saved query, if any).
    Rename,
    /// Rename a saved query from the library window.
    RenameSaved(SavedQueryId),
    /// Save this SQL (a statement or the selection) to the library as a
    /// query of its own: the tab stays as it is.
    SaveStatement(String),
}

pub struct TabPrompt {
    pub kind: TabPromptKind,
    pub text: LineInput,
}

/// Numbers the tabs-file writes so the newest always wins.
#[derive(Default)]
pub struct Drafts {
    /// The last ticket handed out.
    next: std::sync::atomic::AtomicU64,
    /// The newest ticket written; held while writing.
    written: Arc<std::sync::Mutex<u64>>,
}

/// One write of the tabs file.
pub(in crate::app) struct DraftJob {
    path: PathBuf,
    /// The pre-tabs draft file, superseded by this one.
    old: Option<PathBuf>,
    file: TabsFile,
    ticket: u64,
    written: Arc<std::sync::Mutex<u64>>,
}

impl DraftJob {
    pub(in crate::app) fn write(self) {
        let Ok(mut written) = self.written.lock() else { return };
        if *written > self.ticket {
            return;
        }
        if let Ok(json) = serde_json::to_string_pretty(&self.file) {
            let _ = store::write_atomic(&self.path, &json);
        }
        if let Some(old) = self.old {
            let _ = std::fs::remove_file(old);
        }
        *written = self.ticket;
    }
}

/// What's stored per project so tabs come back after a restart.
#[derive(Serialize, Deserialize)]
struct TabsFile {
    active: usize,
    tabs: Vec<SavedTab>,
    #[serde(default)]
    session: session::SessionUi,
}

#[derive(Serialize, Deserialize)]
struct SavedTab {
    name: String,
    sql: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    saved_id: Option<SavedQueryId>,
    /// Name of the saved connection the tab used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    connection: Option<String>,
    /// Cursor (row, column) and first visible line.
    #[serde(default)]
    cursor: (usize, usize),
    #[serde(default)]
    scroll: usize,
}

impl App {
    pub(in crate::app) fn tabs_path(&self, project_id: &ProjectId) -> Option<PathBuf> {
        Some(self.data_dir.as_ref()?.join("drafts").join(format!("{project_id}.json")))
    }

    fn library_path(&self, project_id: &ProjectId) -> Option<PathBuf> {
        Some(self.data_dir.as_ref()?.join("queries").join(format!("{project_id}.json")))
    }

    /// Loads a project's tabs (or its pre-tabs draft) and saved queries.
    pub(in crate::app) fn load_tabs(&mut self, project_id: &ProjectId) {
        let (library, warning) = Library::load_from(self.library_path(project_id));
        self.library = library;
        if let Some(warning) = warning.as_ref().map(crate::app::windows::library::warning_said) {
            self.log(warning.clone(), true);
            self.set_status(warning, true);
        }
        let file: Option<TabsFile> = self
            .tabs_path(project_id)
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|text| serde_json::from_str(&text).ok());
        let saved = match file {
            Some(f) if !f.tabs.is_empty() => f,
            _ => {
                // Before tabs there was one draft per project.
                let draft = self.draft_path(project_id).and_then(|p| std::fs::read_to_string(p).ok());
                TabsFile {
                    active: 0,
                    tabs: vec![SavedTab {
                        name: default_tab_name(1),
                        sql: draft.unwrap_or_default(),
                        saved_id: None,
                        connection: None,
                        cursor: (0, 0),
                        scroll: 0,
                    }],
                    session: session::SessionUi::default(),
                }
            }
        };
        let active = saved.active.min(saved.tabs.len() - 1);
        self.tabs.clear();
        self.parked.clear();
        self.connection.slots.tab_connections.clear();
        self.connection.slots.saved_session = saved.session;
        for (i, tab) in saved.tabs.into_iter().enumerate() {
            // Links to saved queries that were deleted elsewhere are dropped;
            // not while the library's file couldn't be read (they're in it).
            let saved_id = tab.saved_id.filter(|id| self.library.incomplete() || self.library.get(id).is_some());
            let id = self.next_tab_id();
            self.tabs.push(TabMeta { id, name: tab.name, saved_id, conn: None });
            self.connection.slots.tab_connections.push(tab.connection);
            let mut editor = TextEditor::with_text(&tab.sql);
            editor.restore_cursor(tab.cursor, tab.scroll);
            let state = TabState { editor, ..TabState::default() };
            if i == active {
                let mut state = state;
                swap_tab(self, &mut state);
                self.parked.push(None);
            } else {
                self.parked.push(Some(state));
            }
        }
        self.active_tab = active;
        // An open connection stays with the active tab.
        self.tabs[active].conn = self.connection.slots.active;
        self.release_unused_conns();
    }

    /// Writes every tab of the open project, so they survive a restart.
    pub fn save_draft(&self) {
        if let Some(job) = self.draft_job() {
            job.write();
        }
    }

    /// Saves the tabs on a background thread: after every typing pause, and
    /// writing a long script took a while. Where there is no runtime (some
    /// tests), right away.
    pub(in crate::app) fn save_draft_in_background(&self) {
        let Some(job) = self.draft_job() else { return };
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => drop(runtime.spawn_blocking(move || job.write())),
            Err(_) => job.write(),
        }
    }

    /// The tabs file to write, captured now (with a ticket so an older write
    /// that finishes late can't replace a newer one).
    pub(in crate::app) fn draft_job(&self) -> Option<DraftJob> {
        let id = self.current_project.as_ref()?;
        let path = self.tabs_path(id)?;
        let tabs = self
            .tabs
            .iter()
            .enumerate()
            .map(|(i, meta)| {
                let editor = if i == self.active_tab {
                    Some(&self.tab.editor)
                } else {
                    self.parked[i].as_ref().map(|s| &s.editor)
                };
                SavedTab {
                    name: meta.name.clone(),
                    sql: self.tab_text(i),
                    saved_id: meta.saved_id.clone(),
                    connection: self.tab_connection_name(i),
                    cursor: editor.map_or((0, 0), |e| (e.cursor_row, e.cursor_col)),
                    scroll: editor.map_or(0, |e| e.scroll_row),
                }
            })
            .collect();
        let file = TabsFile { active: self.active_tab, tabs, session: self.session_ui() };
        let ticket = self.drafts.next.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        Some(DraftJob { path, old: self.draft_path(id), file, ticket, written: Arc::clone(&self.drafts.written) })
    }

    pub fn tab_text(&self, i: usize) -> String {
        self.tab_editor(i).map(TextEditor::text).unwrap_or_default()
    }

    /// Tab `i`'s editor, shown or parked.
    fn tab_editor(&self, i: usize) -> Option<&TextEditor> {
        if i == self.active_tab { Some(&self.tab.editor) } else { self.parked.get(i)?.as_ref().map(|s| &s.editor) }
    }

    /// Unsaved changes: differs from its saved query, or (never saved) not
    /// empty. Asked for every tab on every frame: compared without a copy.
    pub fn tab_dirty(&self, i: usize) -> bool {
        let saved = self.tabs.get(i).and_then(|t| t.saved_id.as_ref()).and_then(|id| self.library.get(id));
        // No editor (a slot taken for a moment): its text is empty.
        match (self.tab_editor(i), saved) {
            (Some(editor), Some(saved)) => !editor.has_text(&saved.sql),
            (Some(editor), None) => !editor.is_blank(),
            (None, Some(saved)) => !saved.sql.is_empty(),
            (None, None) => false,
        }
    }

    /// Does `visit` as if tab `i` were shown (its editor, results and
    /// connection), then shows the one that was: for a run's outcome
    /// arriving while another tab is shown.
    pub(in crate::app) fn in_tab(&mut self, i: usize, visit: impl FnOnce(&mut Self)) {
        if i == self.active_tab {
            return visit(self);
        }
        let Some(mut parked) = self.parked.get_mut(i).and_then(Option::take) else { return };
        let (shown, shown_conn, focus) = (self.active_tab, self.connection.slots.active, self.focus);
        swap_tab(self, &mut parked);
        self.active_tab = i;
        self.swap_conns(self.tabs[i].conn);
        visit(self);
        self.close_stream();
        self.swap_conns(shown_conn);
        self.active_tab = shown;
        swap_tab(self, &mut parked);
        self.parked[i] = Some(parked);
        self.focus = focus;
    }

    /// Closes an open stream (which holds the session) as its tab is
    /// hidden; the rows left can be loaded again with `M`.
    pub(in crate::app) fn close_stream(&mut self) {
        if self.tab.run.stream.is_some() {
            self.tab.grid.cut_short = true;
        }
        self.tab.run.set_stream(None);
        self.tab.run.fetching_more = false;
    }

    pub(in crate::app) fn switch_tab(&mut self, i: usize) {
        if i == self.active_tab || i >= self.tabs.len() {
            return;
        }
        if self.blocks_tabs() {
            return self.set_status(t!("tabs.wait_switch").into(), true);
        }
        self.stop_watch(&format!(": {}", t!("tabs.another_tab")));
        // An open stream would hold the session while its tab is hidden.
        self.close_stream();
        self.popups.completion = None;
        self.popups.cell_view = None;
        self.cell_edit = None;
        // A command half typed is the keys just before: not for another tab.
        // The local leader's `\…` in the status bar goes with it.
        if !self.tab.vim.pending.is_empty() && self.notes.status == format!("{}…", self.tab.vim.pending) {
            self.notes.status.clear();
        }
        self.tab.vim.pending.clear();
        let mut incoming = self.parked[i].take().unwrap_or_default();
        swap_tab(self, &mut incoming);
        self.parked[self.active_tab] = Some(incoming);
        self.active_tab = i;
        self.focus = Focus::Editor;
        self.switch_conn(self.tabs[i].conn);
        // A query running in one tab: said in its results, else in the bar.
        if self.running_here() {
            self.set_result_status(t!("tabs.running").to_string(), false);
        } else if self.busy_conn_tab().is_some() {
            self.notes.status = self.running_elsewhere(t!("tabs.outcome_here"));
            (self.notes.status_is_error, self.notes.status_in_results) = (false, false);
        }
    }

    /// A fresh id, not reused if the tab is removed or the project changes.
    pub(in crate::app) fn next_tab_id(&mut self) -> TabId {
        self.tab_ids.next()
    }

    /// "Query N" with the smallest N not in use (one of the first
    /// `tabs.len() + 1` numbers is always free).
    fn unused_tab_name(&self) -> String {
        (1..=self.tabs.len() + 1)
            .map(default_tab_name)
            .find(|name| self.tabs.iter().all(|t| t.name != *name))
            .unwrap_or_else(|| default_tab_name(0))
    }

    /// Opens a new tab with `sql` and switches to it.
    pub(in crate::app) fn new_tab(&mut self, name: Option<String>, sql: &str, saved_id: Option<SavedQueryId>) {
        if self.blocks_tabs() {
            return self.set_status(t!("tabs.wait_open").into(), true);
        }
        let name = name.unwrap_or_else(|| self.unused_tab_name());
        // A new tab shares the current tab's connection.
        let id = self.next_tab_id();
        self.tabs.push(TabMeta { id, name, saved_id, conn: self.connection.slots.active });
        self.parked.push(Some(TabState { editor: TextEditor::with_text(sql), ..TabState::default() }));
        self.switch_tab(self.tabs.len() - 1);
        self.save_draft();
    }

    /// Opens a new tab with `sql` on connection `conn` (another tab's), so
    /// SQL meant for that connection runs there.
    pub(in crate::app) fn open_tab_on(&mut self, conn: ConnId, sql: &str) {
        if self.blocks_tabs() {
            return self.set_status(t!("tabs.wait_open").into(), true);
        }
        let name = self.unused_tab_name();
        let id = self.next_tab_id();
        self.tabs.push(TabMeta { id, name, saved_id: None, conn: Some(conn) });
        self.parked.push(Some(TabState { editor: TextEditor::with_text(sql), ..TabState::default() }));
        self.switch_tab(self.tabs.len() - 1);
        self.save_draft();
        self.set_status(t!("tabs.opened_other").into(), false);
    }

    /// Closes the active tab, asking first if it has unsaved changes.
    pub(in crate::app) fn request_close_tab(&mut self) {
        if self.tab_dirty(self.active_tab) {
            self.popups.confirm = Some(Confirm {
                message: t!("tabs.close_unsaved", name = self.tabs[self.active_tab].name),
                details: vec![t!("tabs.save_first", key = self.keymap.label(crate::config::keys::Action::SaveTab))],
                danger: false,
                action: ConfirmAction::CloseTab,
                offer_transaction: false,
            });
        } else {
            self.close_tab();
        }
    }

    pub(in crate::app) fn close_tab(&mut self) {
        if self.tab.run.executing {
            return self.set_status(t!("tabs.wait_close").into(), true);
        }
        let closing = self.active_tab;
        // A question asked from this tab stops; one from a later tab follows
        // its place.
        self.tab_closing(closing);
        if self.tabs.len() == 1 {
            // Keep one (empty) tab.
            self.tabs[0] =
                TabMeta { id: self.tabs[0].id, name: default_tab_name(1), saved_id: None, conn: self.tabs[0].conn };
            let mut fresh = TabState::default();
            swap_tab(self, &mut fresh);
            self.tab.run.set_stream(None);
            // Its text goes from the tabs file too: it mustn't come back
            // on the next start.
            self.save_draft();
            return;
        }
        let next = if closing + 1 < self.tabs.len() { closing + 1 } else { closing - 1 };
        self.switch_tab(next);
        self.tabs.remove(closing);
        self.parked.remove(closing);
        // Each tab's connection from the last session, kept in step.
        if closing < self.connection.slots.tab_connections.len() {
            self.connection.slots.tab_connections.remove(closing);
        }
        if self.active_tab > closing {
            self.active_tab -= 1;
        }
        self.release_unused_conns();
        self.save_draft();
    }

    /// Ctrl+S: update the tab's saved query, or ask for a name.
    pub(in crate::app) fn save_tab(&mut self) {
        let text = self.tab.editor.text();
        let Some(id) = self.tabs[self.active_tab].saved_id.clone() else {
            let name = self.tabs[self.active_tab].name.clone();
            let text = if is_default_tab_name(&name) { String::new() } else { name };
            self.popups.tab_prompt = Some(TabPrompt { kind: TabPromptKind::SaveAs, text: LineInput::new(text) });
            return;
        };
        let saved = self.library.update_sql(&id, &text);
        self.name_tabs_as_saved();
        match saved {
            Ok(()) => {
                let path = self.library.get(&id).map(library::SavedQuery::path).unwrap_or_default();
                self.set_status(t!("tabs.saved", path = path), false);
            }
            Err(e) => {
                self.let_go_if_gone(&id, &e);
                self.set_status(crate::app::windows::library::said(&e), true);
            }
        }
    }

    /// The selected text, else the statement at the cursor, trimmed.
    pub(in crate::app) fn statement_or_selection(&self) -> Option<String> {
        if let Some(selected) = self.tab.editor.selected_text().filter(|s| !s.trim().is_empty()) {
            return Some(selected.trim().to_string());
        }
        let text = self.tab.editor.text();
        let range = crate::language::statement_range(&text, self.tab.editor.cursor_offset(), self.engine())?;
        Some(text[range].trim().to_string())
    }

    /// The statement at the cursor (or the selection) into the library,
    /// under a name asked for; the tab isn't tied to it.
    pub(in crate::app) fn save_statement(&mut self) {
        let Some(sql) = self.statement_or_selection() else {
            return self.set_status(t!("editor.no_statement_here").into(), true);
        };
        self.popups.tab_prompt =
            Some(TabPrompt { kind: TabPromptKind::SaveStatement(sql), text: LineInput::default() });
    }

    /// Ctrl+K t: rename the tab (and its saved query, as "group/name").
    pub(in crate::app) fn rename_tab(&mut self) {
        let meta = &self.tabs[self.active_tab];
        let text = meta
            .saved_id
            .as_ref()
            .and_then(|id| self.library.get(id))
            .map_or_else(|| meta.name.clone(), library::SavedQuery::path);
        self.popups.tab_prompt = Some(TabPrompt { kind: TabPromptKind::Rename, text: LineInput::new(text) });
    }

    pub(in crate::app) fn handle_tab_prompt_key(&mut self, key: KeyEvent) {
        let Some(prompt) = &mut self.popups.tab_prompt else { return };
        match prompt.text.handle(key) {
            InputResult::Cancel => self.popups.tab_prompt = None,
            InputResult::Submit => {
                let Some(prompt) = self.popups.tab_prompt.take() else { return };
                if let Err(e) = self.submit_tab_prompt(&prompt) {
                    self.set_status(e, true);
                    self.popups.tab_prompt = Some(prompt);
                } else {
                    self.save_draft();
                }
            }
            InputResult::Changed | InputResult::Moved | InputResult::Ignored => {}
        }
    }

    fn submit_tab_prompt(&mut self, prompt: &TabPrompt) -> Result<(), String> {
        let text = prompt.text.text().trim();
        match &prompt.kind {
            TabPromptKind::SaveAs => {
                let id = self.library.add(text, &self.tab.editor.text())?;
                let (_, name) = library::split_path(text);
                self.tabs[self.active_tab] = TabMeta { name, saved_id: Some(id), ..self.tabs[self.active_tab].clone() };
                self.set_status(t!("tabs.saved_to_library", name = text), false);
            }
            TabPromptKind::Rename => match self.tabs[self.active_tab].saved_id.clone() {
                Some(id) => self.rename_saved(&id, text)?,
                None if text.is_empty() => return Err(t!("tabs.need_name").into()),
                None => self.tabs[self.active_tab].name = text.to_string(),
            },
            TabPromptKind::SaveStatement(sql) => {
                self.library.add(text, sql)?;
                self.set_status(t!("tabs.saved_to_library", name = text), false);
            }
            TabPromptKind::RenameSaved(id) => self.rename_saved(id, text)?,
        }
        Ok(())
    }

    // ------------------------------------------------------------- library

    /// Ctrl+K i: the library, with Enter inserting a saved query's SQL (or a
    /// history entry) at the cursor. Starts with the snippets group, if
    /// there is one: else with everything (a search for a group that isn't
    /// there showed nothing to pick until it was cleared).
    pub(in crate::app) fn open_snippets(&mut self) {
        self.refresh_library();
        let snippets = self.library.has_snippets();
        let query = if snippets { library::SNIPPETS } else { "" };
        self.popups.library_view = Some(LibraryView::new(query, true, !self.library.is_empty()));
        self.focus = Focus::Editor;
    }

    /// Puts `sql` in the current tab if it's empty and unsaved, otherwise
    /// in a new tab.
    /// The shown tab is empty, unsaved and idle: something opened can take it.
    pub(in crate::app) fn tab_is_blank(&self) -> bool {
        self.tab.editor.is_empty() && self.tabs[self.active_tab].saved_id.is_none() && !self.running_here()
    }

    pub(in crate::app) fn open_sql_in_tab(&mut self, name: Option<String>, sql: &str, saved_id: Option<SavedQueryId>) {
        if self.tab_is_blank() {
            let name = name.unwrap_or_else(|| self.tabs[self.active_tab].name.clone());
            self.tabs[self.active_tab] = TabMeta { name, saved_id, ..self.tabs[self.active_tab].clone() };
            self.tab.editor.set_text(sql);
            self.edited();
        } else {
            self.new_tab(name, sql, saved_id);
        }
        self.focus = Focus::Editor;
    }
}

/// A new tab's name: "Query 1", in the user's language.
pub(in crate::app) fn default_tab_name(n: usize) -> String {
    t!("tabs.default_name", n = n)
}

/// Whether `name` is one [`default_tab_name`] gives, in any language (a
/// tab made before the language changed): nothing to keep when it's saved
/// under a name of its own.
fn is_default_tab_name(name: &str) -> bool {
    crate::i18n::in_every_language("tabs.default_name").into_iter().any(|template| {
        let (before, after) = template.split_once("{n}").unwrap_or((template, ""));
        name.strip_prefix(before)
            .and_then(|rest| rest.strip_suffix(after))
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
    })
}

impl App {
    /// Tab `i`'s run: the shown tab's, or a parked one's.
    pub fn tab_run(&self, i: usize) -> Option<&Run> {
        if i == self.active_tab { Some(&self.tab.run) } else { self.parked.get(i)?.as_ref().map(|t| &t.run) }
    }

    /// Whether tab `i`'s query is running.
    pub fn tab_running(&self, i: usize) -> bool {
        self.tab_run(i).is_some_and(|r| r.executing)
    }

    /// The tabs whose queries are running, the shown one's too.
    pub fn running_tabs(&self) -> Vec<usize> {
        (0..self.tabs.len()).filter(|&i| self.tab_running(i)).collect()
    }

    /// The shown tab's query is running.
    pub(in crate::app) fn running_here(&self) -> bool {
        self.tab.run.executing
    }

    /// This tab's connection is running a query: its own, or another
    /// tab's on the same connection (a session runs one at a time).
    pub(in crate::app) fn conn_busy(&self) -> bool {
        self.tab.run.executing || self.busy_conn_tab().is_some() || self.exporting_here()
    }

    /// An export of every row reads on this tab's connection's session.
    pub(in crate::app) fn exporting_here(&self) -> bool {
        let conn = self.tabs.get(self.active_tab).and_then(|t| t.conn);
        conn.is_some() && self.exports.task.as_ref().is_some_and(|run| run.conn == conn)
    }

    /// A run that keeps every tab where it is: a write, a check, a comparison.
    pub(in crate::app) fn blocks_tabs(&self) -> bool {
        self.tab.run.executing && self.tab.run.holds_tabs
    }

    /// A fresh run id, unique across the tabs (events find their tab by it).
    pub(in crate::app) fn next_run_id(&mut self) -> RunId {
        self.run_ids.next()
    }

    /// Stops every tab's query (the project's tabs are being replaced):
    /// their tasks end, and anything they still send finds no tab.
    pub(in crate::app) fn stop_all_runs(&mut self) {
        self.invalidate_tasks();
        for tab in self.parked.iter_mut().flatten() {
            if let Some(task) = tab.run.task.take() {
                task.abort();
            }
            tab.run.set_stream(None);
            tab.run.executing = false;
            tab.run.db = None;
        }
    }

    /// What runs, for the results pane's title: with whole seconds once
    /// it's been one, so a long run is seen to go on.
    pub fn running_label(&self) -> Option<String> {
        if !self.running_here() {
            return None;
        }
        let secs = self.tab.run.since.map_or(0, |since| since.elapsed().as_secs());
        Some(match secs {
            0 => t!("run.running_label").to_string(),
            1..60 => format!("{} {secs} s", t!("run.running_label")),
            _ => format!("{} {}", t!("run.running_label"), mm_ss(secs)),
        })
    }

    /// The tab the running query (or check) is for: its own, or for a run
    /// that holds every tab (a write, a check) the shown one.
    pub(in crate::app) fn run_tab(&self) -> Option<usize> {
        self.tab.run.executing.then_some(self.active_tab)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    pub(in crate::app) fn default_tab_names_in_any_language() {
        for name in ["Query 1", "Query 12", "Užklausa 3"] {
            assert!(super::is_default_tab_name(name), "{name}");
        }
        for name in ["Query", "Query one", "Queries 1", "monthly report 1"] {
            assert!(!super::is_default_tab_name(name), "{name}");
        }
    }
}
