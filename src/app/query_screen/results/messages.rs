//! The MESSAGES tab as a list: ↑/↓ select a message (Shift+↑/↓ several),
//! `Enter` shows all of it, `y` (or Ctrl+C) copies what's selected and `Y`
//! copies them all. A click selects one too (Shift+click, or a drag,
//! several), a double click opens it.

use crate::app::*;

/// What's said to the user: the status line, the editor's and the
/// results' footer notes, and the MESSAGES list.
#[derive(Default)]
pub struct Notes {
    /// The status line's message, and whether it's an error.
    pub status: String,
    pub status_is_error: bool,
    /// The status is about a run (its outcome or progress): the results
    /// pane shows it, not the status bar.
    pub status_in_results: bool,
    /// A note about typing (e.g. "No completions") in the editor's footer,
    /// next to where you type; gone with the next key.
    pub editor_note: Option<String>,
    pub editor_note_is_error: bool,
    /// The same for the results pane, with whether it's an error.
    pub results_note: Option<(String, bool)>,
    /// Outcomes and errors of recent runs, oldest first.
    pub log: Vec<Message>,
    /// The message selected in MESSAGES (`messages.rs`), and whether the
    /// next drawing scrolls it into view.
    pub selected: Option<usize>,
    /// Where a selection of several messages started (Shift+↑/↓, a drag):
    /// it runs from here to `selected`.
    pub anchor: Option<usize>,
    pub reveal: bool,
    /// What following a foreign key said it waits for ("Looking up…"),
    /// cleared from the results pane when the row comes.
    pub(in crate::app) following: Option<String>,
    /// The key of a command just reached without it (a click, a menu item,
    /// the palette), and its words: said in the status bar until the next
    /// key, to learn it.
    pub taught: Option<(String, String)>,
}

impl App {
    /// `g` in MESSAGES: where the selected failure was, in its tab's
    /// editor, selected and underlined again.
    pub(in crate::app) fn go_to_message_place(&mut self) {
        let place = self.notes.selected.and_then(|i| self.notes.log.get(i)).and_then(|m| m.at);
        let Some((id, start, end)) = place else { return };
        let Some(tab) = self.tabs.iter().position(|meta| meta.id == id) else { return };
        if tab != self.active_tab {
            self.switch_tab(tab);
        }
        self.show_error_place(start, end);
    }

    /// The editor at a failure's place: selected, underlined, focused.
    pub(in crate::app) fn show_error_place(&mut self, start: Pos, end: Pos) {
        let last = self.tab.editor.lines().len().saturating_sub(1);
        let clamp = |(r, c): Pos, ed: &crate::text_editor::TextEditor| (r.min(last), c.min(ed.line_len(r.min(last))));
        let (start, end) = (clamp(start, &self.tab.editor), clamp(end, &self.tab.editor));
        self.tab.editor.set_anchor(Some(start));
        self.tab.editor.set_cursor(end);
        self.tab.error_marker = Some((start, end));
        self.focus = Focus::Editor;
    }

    /// A key in MESSAGES; false leaves it to scrolling (←/→ across).
    pub(in crate::app) fn handle_messages_key(&mut self, key: KeyEvent) -> bool {
        let n = self.notes.log.len();
        if n == 0 {
            return false;
        }
        let page = usize::from(self.hits.messages.height.max(2) - 1);
        // From the newest, where the list starts.
        let at = self.notes.selected.unwrap_or(n);
        use crate::app::key_table::{Move, movement};
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let select = match (key.code, movement(key)) {
            (_, Some(Move::Up)) => at.saturating_sub(1),
            (_, Some(Move::Down)) => (at + 1).min(n - 1),
            (_, Some(Move::PageUp)) => at.saturating_sub(page),
            (_, Some(Move::PageDown)) => (at + page).min(n - 1),
            (_, Some(Move::Home)) => 0,
            (_, Some(Move::End)) => n - 1,
            (KeyCode::Esc, _) if self.notes.selected.is_some() => {
                self.notes.selected = None;
                self.notes.anchor = None;
                return true;
            }
            _ => return false,
        };
        // Shift extends from where the selection started; else one again.
        self.notes.anchor = if shift { self.notes.anchor.or(Some(at.min(n - 1))) } else { None };
        self.notes.selected = Some(select);
        self.notes.reveal = true;
        true
    }

    /// The messages selected, first to last, where there are several.
    pub fn selected_messages(&self) -> Option<std::ops::RangeInclusive<usize>> {
        let (a, b) = (self.notes.anchor?, self.notes.selected?);
        let last = self.notes.log.len().checked_sub(1)?;
        let range = a.min(b).min(last)..=a.max(b).min(last);
        (range.start() < range.end()).then_some(range)
    }

    /// The selected message (else the newest), whole.
    fn chosen_message(&self) -> Option<&Message> {
        self.notes.selected.and_then(|i| self.notes.log.get(i)).or(self.notes.log.last())
    }

    /// Every message, each with its time.
    pub(in crate::app) fn copy_messages(&mut self) {
        let all: Vec<String> = self.notes.log.iter().map(|m| format!("{}  {}", m.time, m.text)).collect();
        let n = all.len();
        self.copy_text(all.join("\n"), &tn!("copy.messages", n));
    }

    pub(in crate::app) fn copy_message(&mut self) {
        if let Some(range) = self.selected_messages() {
            let n = range.end() - range.start() + 1;
            let lines: Vec<String> = self.notes.log[range].iter().map(|m| format!("{}  {}", m.time, m.text)).collect();
            return self.copy_text(lines.join("\n"), &tn!("copy.messages", n));
        }
        let Some(m) = self.chosen_message() else { return };
        let text = m.text.clone();
        self.copy_text(text, t!("copy.message"));
    }

    pub(in crate::app) fn open_message(&mut self) {
        let Some(m) = self.chosen_message() else { return };
        let error = if m.is_error { format!(" · {}", t!("messages.error")) } else { String::new() };
        let title = format!("{} · {}{error}", t!("messages.title"), m.time);
        let view = CellView { copies_text: Some(t!("copy.message")), ..CellView::new(title, m.text.clone()) };
        self.popups.cell_view = Some(view);
    }

    /// What a pane's footer says now.
    fn footer_message(&self) -> Option<&str> {
        let run = (self.notes.status_in_results && !self.notes.status.is_empty()).then_some(self.notes.status.as_str());
        self.notes.editor_note.as_deref().or(self.notes.results_note.as_ref().map(|(m, _)| m.as_str())).or(run)
    }

    /// Every message whole, the newest first: a footer's may be cut off.
    /// What a footer says now comes first if the list hasn't got it (a run's
    /// progress, say).
    pub(in crate::app) fn open_messages(&mut self) {
        let logged = |text: &str| self.notes.log.iter().any(|m| m.text == text);
        let shown = self.footer_message().filter(|m| !logged(m)).map(str::to_string);
        let all: Vec<String> =
            shown.into_iter().chain(self.notes.log.iter().rev().map(|m| format!("{}  {}", m.time, m.text))).collect();
        let text = if all.is_empty() { t!("results.no_messages").to_string() } else { all.join("\n\n") };
        let title = t!("results.messages").to_string();
        self.popups.cell_view =
            Some(CellView { copies_text: Some(t!("messages.copied")), ..CellView::new(title, text) });
    }

    /// A click on MESSAGES line `y`: selects its message (Shift: from the
    /// one selected to it), a drag on from it; twice opens it.
    pub(in crate::app) fn click_message(&mut self, y: u16, double: bool, shift: bool) {
        let i = self.hits.messages_offset + usize::from(y - self.hits.messages.y);
        if i >= self.notes.log.len() {
            return;
        }
        // Shift with nothing selected: from the newest, where the list
        // starts (as ↑ does).
        let newest = self.notes.log.len() - 1;
        self.notes.anchor = if shift { self.notes.anchor.or(self.notes.selected).or(Some(newest)) } else { Some(i) };
        self.notes.selected = Some(i);
        self.panes.messages_dragging = !double;
        if double {
            self.open_message();
        }
    }

    /// Dragging over MESSAGES: the selection runs from where it started to
    /// the message under the pointer (past the top or bottom edge, the
    /// first or last shown).
    pub(in crate::app) fn drag_messages(&mut self, y: u16) {
        let area = self.hits.messages;
        let n = self.notes.log.len();
        if n == 0 || area.height == 0 {
            return;
        }
        let y = y.clamp(area.y, area.bottom() - 1);
        let i = (self.hits.messages_offset + usize::from(y - area.y)).min(n - 1);
        self.notes.selected = Some(i);
    }
}
