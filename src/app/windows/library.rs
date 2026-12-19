//! The library (Ctrl+K l): saved queries and, a `]` away, the history,
//! searched as you type; `Enter` opens one in a tab (inserts it at the
//! cursor, from Ctrl+K e i).

use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

use crate::app::mouse::{DOUBLE_CLICK, inside};
use crate::app::*;
use crate::config::library::{self, LibraryError, LoadWarning, SavedQueryId};

/// One row of the library window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LibraryItem {
    Saved(SavedQueryId),
    /// A history entry, when it ran and on which connection (if known).
    History(String, Option<i64>, Option<String>),
}

/// The library's two tabs: what was saved, and what ran.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LibraryTab {
    Saved,
    History,
}

pub struct LibraryView {
    pub query: LineInput,
    /// Which tab is shown: the search is of it.
    pub tab: LibraryTab,
    pub selected: usize,
    /// Asking "delete this saved query?".
    pub confirm_delete: bool,
    /// Enter inserts the SQL at the cursor instead of opening it (Ctrl+K e i).
    pub insert: bool,
    /// The first row in sight (kept from frame to frame).
    pub offset: usize,
    /// A part of the preview picked with the mouse: from where the drag
    /// began to where it is (line, character), to copy.
    pub preview_sel: Option<((usize, usize), (usize, usize))>,
    /// The history entry stepped back to (Alt+↑) when the library opened:
    /// listed even past the newest 300.
    pub recalled: Option<(String, Option<String>)>,
}

/// How many of the selected query's lines the library shows under the list.
pub const PREVIEW_LINES: usize = 5;

/// With Ctrl: copies the selected query's SQL.
pub const COPY_KEY: char = 'c';
/// With Ctrl: deletes the selected saved query.
pub const DELETE_KEY: char = 'd';
/// With Ctrl: renames or moves it (to another group). Not F4, which a
/// Mac's system can take (Launchpad, Spotlight).
pub const RENAME_CTRL: char = 'r';

impl LibraryView {
    /// On the saved queries, or on the history while nothing's saved.
    pub fn new(query: &str, insert: bool, anything_saved: bool) -> Self {
        LibraryView {
            query: LineInput::new(query),
            tab: if anything_saved { LibraryTab::Saved } else { LibraryTab::History },
            selected: 0,
            confirm_delete: false,
            insert,
            offset: 0,
            preview_sel: None,
            recalled: None,
        }
    }

    /// The other tab, from its top, the search kept.
    pub fn switch_tab(&mut self) {
        self.tab = if self.tab == LibraryTab::Saved { LibraryTab::History } else { LibraryTab::Saved };
        self.selected = 0;
        self.offset = 0;
        self.confirm_delete = false;
        self.preview_sel = None;
    }
}

impl App {
    pub(in crate::app) fn open_library(&mut self) {
        // What another Podėlis on the project saved meanwhile, shown too.
        self.refresh_library();
        self.popups.library_view = Some(LibraryView::new("", false, !self.library.is_empty()));
        // Stepping through the queries run (Alt+↑): the whole list, on the
        // one shown.
        let recalled = self.editing.recalled == Some(self.tab.editor.version());
        if let Some((i, _)) = self.history.shown().filter(|_| recalled) {
            let (sql, conn) = (self.history.entries()[i].clone(), self.history.conn(i).map(str::to_string));
            if let Some(view) = &mut self.popups.library_view {
                view.tab = LibraryTab::History;
                view.recalled = Some((sql.clone(), conn.clone()));
            }
            let at = self
                .library_items()
                .iter()
                .position(|item| matches!(item, LibraryItem::History(s, _, c) if *s == sql && *c == conn));
            if let Some(view) = &mut self.popups.library_view {
                view.selected = at.unwrap_or(0);
            }
        }
    }

    #[cfg(test)]
    pub fn push_history_for_tests(&mut self, sql: &str) {
        self.history.push(sql, None);
    }

    #[cfg(test)]
    pub fn push_history_for_tests_on(&mut self, sql: &str, conn: &str) {
        self.history.push(sql, Some(conn));
    }

    /// The shown tab's rows for the search text.
    pub fn library_items(&self) -> Vec<LibraryItem> {
        let (saved, history) = self.library_matches();
        match self.popups.library_view.as_ref().map_or(LibraryTab::Saved, |v| v.tab) {
            LibraryTab::Saved => saved,
            LibraryTab::History => history,
        }
    }

    /// What the search text finds on each tab: saved queries, and the
    /// history (newest first, without duplicates).
    pub fn library_matches(&self) -> (Vec<LibraryItem>, Vec<LibraryItem>) {
        let query = self.popups.library_view.as_ref().map_or("", |v| v.query.text());
        // Kept by its text and connection: a run meanwhile can drop the
        // oldest entries and move every index.
        let mut recalled = self.popups.library_view.as_ref().and_then(|v| v.recalled.as_ref());
        let (words, when) = library::split_dates(query, chrono::Local::now());
        let saved: Vec<LibraryItem> =
            self.library.search_in(&words, when).into_iter().map(|q| LibraryItem::Saved(q.id.clone())).collect();
        let mut items = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut from_history = 0;
        for (i, sql) in self.history.entries().iter().enumerate().rev() {
            let conn = self.history.conn(i);
            let is_recalled = recalled.is_some_and(|(s, c)| s == sql && c.as_deref() == conn);
            if from_history >= 300 && recalled.is_none() {
                break;
            }
            if from_history >= 300 && !is_recalled {
                continue;
            }
            if is_recalled {
                recalled = None;
            }
            let in_span = when.is_none_or(|w| w.holds(self.history.time(i)));
            // Found by its connection's name too; the same query on another
            // connection is a row of its own.
            let found = library::matches(&words, &[sql, conn.unwrap_or_default()]);
            if in_span && found && seen.insert((sql.as_str(), conn)) {
                items.push(LibraryItem::History(sql.clone(), self.history.time(i), conn.map(str::to_string)));
                from_history += 1;
            }
        }
        (saved, items)
    }

    /// The selected query's first lines, as the preview under the list
    /// shows them (tabs as four spaces).
    pub fn library_preview(&self) -> Vec<String> {
        let Some(view) = &self.popups.library_view else { return Vec::new() };
        let items = self.library_items();
        let selected = view.selected.min(items.len().saturating_sub(1));
        let sql = items.get(selected).and_then(|item| self.library_item_sql(item)).unwrap_or_default();
        sql.trim().lines().take(PREVIEW_LINES).map(|l| l.replace('\t', "    ")).collect()
    }

    /// The part of the preview picked with the mouse, if any.
    fn library_preview_picked(&self) -> Option<String> {
        let ((l0, c0), (l1, c1)) = self.popups.library_view.as_ref()?.preview_sel?;
        let ((l0, c0), (l1, c1)) = if (l0, c0) <= (l1, c1) { ((l0, c0), (l1, c1)) } else { ((l1, c1), (l0, c0)) };
        let lines = self.library_preview();
        if lines.is_empty() {
            return None;
        }
        let picked: Vec<String> = (l0..=l1.min(lines.len().saturating_sub(1)))
            .map(|l| {
                let chars: Vec<char> = lines[l].chars().collect();
                let from = if l == l0 { c0.min(chars.len()) } else { 0 };
                let to = if l == l1 { c1.min(chars.len()) } else { chars.len() };
                chars[from..to.max(from)].iter().collect()
            })
            .collect();
        let text = picked.join("\n");
        (!text.is_empty()).then_some(text)
    }

    /// Ctrl+`COPY_KEY` (Ctrl+C) in the library: what's picked in the
    /// preview, else the selected query's SQL.
    pub(in crate::app) fn copy_from_library(&mut self) {
        if let Some(text) = self.library_preview_picked() {
            return self.copy_text(text, t!("copy.selection"));
        }
        let items = self.library_items();
        let selected = self.popups.library_view.as_ref().map_or(0, |v| v.selected);
        match items.get(selected).and_then(|item| self.library_item_sql(item)) {
            Some(sql) => self.copy_text(sql, t!("copy.sql")),
            None => self.set_status(t!("copy.nothing").to_string(), false),
        }
    }

    /// A library row's SQL.
    pub fn library_item_sql(&self, item: &LibraryItem) -> Option<String> {
        match item {
            LibraryItem::Saved(id) => self.library.get(id).map(|q| q.sql.clone()),
            LibraryItem::History(sql, ..) => Some(sql.clone()),
        }
    }

    /// Its letters go to the search: Ctrl+`DELETE_KEY` deletes the selected
    /// query, Ctrl+`RENAME_CTRL` renames or moves it.
    pub(in crate::app) fn handle_library_key(&mut self, key: KeyEvent) {
        let items = self.library_items();
        // `[` and `]` change the tab, as in the results (so they aren't
        // searched for).
        let tab_to = match key.code {
            KeyCode::Char('[') if !ctrl_or_alt(key) => Some(LibraryTab::Saved),
            KeyCode::Char(']') if !ctrl_or_alt(key) => Some(LibraryTab::History),
            _ => None,
        };
        let Some(view) = &mut self.popups.library_view else { return };
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        // What's picked in the preview is for copying: any other key lets go.
        if !(ctrl && key.code == KeyCode::Char(COPY_KEY)) {
            view.preview_sel = None;
        }
        if view.confirm_delete {
            view.confirm_delete = false;
            if crate::app::confirm::is_yes(key)
                && let Some(LibraryItem::Saved(id)) = items.get(view.selected)
            {
                let id = id.clone();
                if let Err(e) = self.delete_saved(&id) {
                    self.set_status(said(&e), true);
                }
            }
            return;
        }
        if let Some(i) = list::step(view.selected, items.len(), key, Nav::SEARCHED) {
            view.selected = i;
            return;
        }
        match key.code {
            KeyCode::Esc => self.popups.library_view = None,
            _ if tab_to.is_some_and(|to| to != view.tab) => view.switch_tab(),
            _ if tab_to.is_some() => {}
            KeyCode::Char(c) if ctrl && c == DELETE_KEY => {
                if matches!(items.get(view.selected), Some(LibraryItem::Saved(_))) {
                    view.confirm_delete = true;
                }
            }
            KeyCode::Char(c) if ctrl && c == RENAME_CTRL => {
                match items.get(view.selected) {
                    Some(LibraryItem::Saved(id)) => {
                        let text = self.library.get(id).map(library::SavedQuery::path).unwrap_or_default();
                        self.popups.tab_prompt = Some(TabPrompt {
                            kind: TabPromptKind::RenameSaved(id.clone()),
                            text: LineInput::new(text),
                        });
                    }
                    // A run, not a saved query: why nothing happens.
                    Some(LibraryItem::History(..)) => self.set_status(t!("library.rename_history").to_string(), false),
                    None => {}
                }
            }
            KeyCode::Enter => {
                let Some(item) = items.get(view.selected).cloned() else { return };
                let insert = view.insert;
                self.popups.library_view = None;
                if insert {
                    self.insert_library_item(&item);
                } else {
                    self.open_library_item(&item);
                }
            }
            _ => {
                if view.query.handle(key) == InputResult::Changed {
                    view.selected = 0;
                }
            }
        }
    }

    /// Deletes a saved query, and its tabs let go of it: only once that's
    /// saved, so a delete that fails leaves them tied to it.
    pub(in crate::app) fn delete_saved(&mut self, id: &SavedQueryId) -> Result<(), LibraryError> {
        let deleted = self.library.delete(id);
        self.name_tabs_as_saved();
        deleted.inspect_err(|e| self.let_go_if_gone(id, e))?;
        self.let_go_of(id);
        Ok(())
    }

    /// Renames (or regroups) a saved query from "group/name", and every tab
    /// tied to it takes its new name.
    pub(in crate::app) fn rename_saved(&mut self, id: &SavedQueryId, path: &str) -> Result<(), LibraryError> {
        let renamed = self.library.rename(id, path);
        self.name_tabs_as_saved();
        renamed.inspect_err(|e| self.let_go_if_gone(id, e))
    }

    /// Takes in what another Podėlis on the project saved meanwhile (see
    /// `Library::refresh`), its renames in the tabs too.
    pub(in crate::app) fn refresh_library(&mut self) {
        if self.library.refresh() {
            self.name_tabs_as_saved();
        }
    }

    /// Each tab tied to a saved query is called what it's saved as (a
    /// rename in another Podėlis on the project, taken in).
    pub(in crate::app) fn name_tabs_as_saved(&mut self) {
        for tab in &mut self.tabs {
            if let Some(q) = tab.saved_id.as_ref().and_then(|id| self.library.get(id))
                && tab.name != q.name
            {
                tab.name.clone_from(&q.name);
            }
        }
    }

    /// A saved query found gone: its tabs become plain ones, so Ctrl+S
    /// offers to save them anew. Not while the library's file couldn't be
    /// read, where it may only be missing here.
    pub(in crate::app) fn let_go_if_gone(&mut self, id: &SavedQueryId, e: &LibraryError) {
        if *e == LibraryError::Gone && !self.library.incomplete() {
            self.let_go_of(id);
        }
    }

    fn let_go_of(&mut self, id: &SavedQueryId) {
        for tab in self.tabs.iter_mut().filter(|t| t.saved_id.as_ref() == Some(id)) {
            tab.saved_id = None;
        }
    }

    /// Inserts a saved query's SQL (or a history entry) at the cursor.
    pub(in crate::app) fn insert_library_item(&mut self, item: &LibraryItem) {
        let sql = match item {
            LibraryItem::Saved(id) => match self.library.get(id) {
                Some(q) => q.sql.clone(),
                None => return,
            },
            LibraryItem::History(sql, ..) => sql.clone(),
        };
        self.tab.editor.insert_str(sql.trim_end());
        self.edited();
        self.focus = Focus::Editor;
    }

    /// Opens a saved query (or history entry): in the current tab if it's
    /// empty and unsaved, otherwise in a new tab. A saved query that's
    /// already open is switched to instead; a history entry run on another
    /// open connection opens in a tab on that one.
    pub(in crate::app) fn open_library_item(&mut self, item: &LibraryItem) {
        let (name, sql, saved_id) = match item {
            LibraryItem::Saved(id) => {
                if let Some(i) = self.tabs.iter().position(|t| t.saved_id.as_ref() == Some(id)) {
                    return self.switch_tab(i);
                }
                let Some(q) = self.library.get(id) else { return };
                (Some(q.name.clone()), q.sql.clone(), Some(id.clone()))
            }
            LibraryItem::History(sql, _, conn) => {
                // On the connection it ran on, while that's open and isn't
                // the tab's; an empty tab left for it goes.
                // Only one called that: two, and it isn't known which.
                let named = conn.as_deref().map(|name| self.conns_named(name)).unwrap_or_default();
                let on = if let [one] = named.as_slice() { Some(*one) } else { None };
                if let Some(id) = on.filter(|id| self.tabs[self.active_tab].conn != Some(*id)) {
                    // Given way only when it holds nothing: no text, and
                    // nothing run there.
                    let untouched = self.tab.grid.results.is_none() && self.tab.last_sql.is_none();
                    // And not the last tab on its connection: closing it
                    // would close that too.
                    let own = self.tabs[self.active_tab].conn;
                    let shared = own.is_none_or(|c| self.tabs.iter().filter(|t| t.conn == Some(c)).count() > 1);
                    let (was, blank) = (self.active_tab, self.tab_is_blank() && untouched && shared);
                    let count = self.tabs.len();
                    self.open_tab_on(id, sql);
                    // Only once the query has its tab (one may not open yet).
                    if blank && self.tabs.len() > count {
                        self.close_tab_at(was);
                    }
                    return;
                }
                (None, sql.clone(), None)
            }
        };
        self.open_sql_in_tab(name, &sql, saved_id);
        // A run from a connection that isn't open: said, so it isn't run
        // here unawares.
        // Two open ones called that: which it was isn't known, even when
        // this is one of them.
        if let LibraryItem::History(_, _, Some(ran_on)) = item {
            let here = self.connection.form.label();
            let said = match self.conns_named(ran_on).len() {
                0 if *ran_on != here => Some(t!("library.ran_elsewhere", conn = ran_on, here = here)),
                0 | 1 => None,
                _ => Some(t!("library.ran_on_one_of", conn = ran_on, here = here)),
            };
            if let Some(said) = said {
                self.set_status(said, true);
            }
        }
    }

    pub(in crate::app) fn library_mouse(&mut self, ev: MouseEvent) {
        let (x, y) = (ev.column, ev.row);
        let (list, first) = self.hits.library_list;
        // A tab: shown.
        let (tabs_y, tabs) = &self.hits.library_tabs;
        if matches!(ev.kind, MouseEventKind::Down(MouseButton::Left)) && y == *tabs_y {
            let to = tabs.iter().find(|(a, b, _)| (*a..*b).contains(&x)).map(|(_, _, tab)| *tab);
            if let (Some(to), Some(view)) = (to, &mut self.popups.library_view)
                && view.tab != to
            {
                view.switch_tab();
            }
            return;
        }
        // The preview: a drag picks a part of it, to copy.
        let preview = self.hits.library_preview;
        let at = |x: u16, y: u16| {
            let line = usize::from(y.clamp(preview.y, preview.bottom().saturating_sub(1)) - preview.y);
            (line, usize::from(x.saturating_sub(preview.x)))
        };
        match ev.kind {
            MouseEventKind::Down(MouseButton::Left) if inside(preview, x, y) => {
                if let Some(view) = &mut self.popups.library_view {
                    view.preview_sel = Some((at(x, y), at(x, y)));
                }
                return;
            }
            MouseEventKind::Drag(MouseButton::Left) => {
                if let Some((from, _)) = self.popups.library_view.as_ref().and_then(|v| v.preview_sel) {
                    let to = at(x, y);
                    if let Some(view) = &mut self.popups.library_view {
                        view.preview_sel = Some((from, to));
                    }
                }
                return;
            }
            _ => {}
        }
        // (Counted only for what moves or picks: not on every mouse move.)
        let moves = matches!(ev.kind, MouseEventKind::ScrollDown | MouseEventKind::ScrollUp | MouseEventKind::Down(_));
        let count = if moves { self.library_items().len() } else { 0 };
        let Some(view) = &mut self.popups.library_view else { return };
        // A delete asked about is for the row it was asked on; a part
        // picked, for the query it was picked in.
        if moves {
            view.confirm_delete = false;
            view.preview_sel = None;
        }
        match ev.kind {
            MouseEventKind::ScrollDown => view.selected = (view.selected + 1).min(count.saturating_sub(1)),
            MouseEventKind::ScrollUp => view.selected = view.selected.saturating_sub(1),
            MouseEventKind::Down(MouseButton::Left) if inside(list, x, y) => {
                let row = first + usize::from(y - list.y);
                if row >= count {
                    return;
                }
                let double =
                    self.panes.last_click.is_some_and(|(t, cx, cy)| t.elapsed() < DOUBLE_CLICK && cx == x && cy == y)
                        && view.selected == row;
                view.selected = row;
                view.confirm_delete = false;
                self.panes.last_click = Some((Instant::now(), x, y));
                if double {
                    self.handle_library_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
                }
            }
            _ => {}
        }
    }
}

fn ctrl_or_alt(key: KeyEvent) -> bool {
    key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
}

/// What a library change that wasn't made says, in the user's language.
pub(in crate::app) fn said(e: &LibraryError) -> String {
    match e {
        LibraryError::NoName => t!("library.no_name").to_string(),
        LibraryError::Taken(path) => t!("library.exists", name = path),
        LibraryError::Gone => t!("library.gone").to_string(),
        LibraryError::SaveBlocked => t!("library.save_blocked").to_string(),
        LibraryError::SaveFailed(e) => t!("library.save_failed", e = e),
        LibraryError::ChangedElsewhere(path) => t!("library.changed_elsewhere", name = path),
        LibraryError::Spoilt(e) => t!("library.spoilt", e = e),
    }
}

/// So `?` says a library error where the app's errors are words.
impl From<LibraryError> for String {
    fn from(e: LibraryError) -> Self {
        said(&e)
    }
}

/// What the library's file not being read as it is says.
pub(in crate::app) fn warning_said(w: &LoadWarning) -> String {
    match w {
        LoadWarning::Unreadable { path, error } => t!("library.unreadable", path = path.display(), e = error),
        LoadWarning::OtherShape { path, error } => t!("library.other_shape", path = path.display(), e = error),
        LoadWarning::MovedAside { error, backup } => t!("library.moved_aside", e = error, backup = backup.display()),
        LoadWarning::InvalidKept { error, move_error } => t!("library.invalid_kept", e = error, err = move_error),
    }
}

/// When a query was saved or ran, short: the time today, the day
/// this year, else the date.
pub fn when_label(at: i64, now: chrono::DateTime<chrono::Local>) -> String {
    use chrono::{Datelike, TimeZone};
    let Some(then) = chrono::Local.timestamp_opt(at, 0).single() else { return String::new() };
    if then.date_naive() == now.date_naive() {
        then.format("%H:%M").to_string()
    } else if then.year() == now.year() {
        then.format("%m-%d %H:%M").to_string()
    } else {
        then.format("%Y-%m-%d").to_string()
    }
}
