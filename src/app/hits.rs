//! Where the UI last drew what can be clicked, for the mouse.

use ratatui::layout::Rect;

use super::ResultTab;

/// Where the UI last drew the clickable parts, for the mouse.
#[derive(Clone, Debug, Default)]
pub struct Hits {
    pub schema: Option<Rect>,
    /// The schema's filter line (a click starts typing in it).
    pub schema_filter: Rect,
    /// The filter's `×`, while it has text.
    pub schema_filter_clear: Option<Rect>,
    /// The database line over the tree (a click lists the databases).
    pub schema_database: Rect,
    /// The schema tree's rows, and the index of the first one shown.
    pub schema_list: Rect,
    pub schema_offset: usize,
    /// The connection in the status bar (a click shows its info).
    pub connection: Rect,
    /// The note about what agents did, in the status bar (a click opens
    /// the agent window).
    pub agent_note: Rect,
    /// The project's name in the top bar (a click lists the projects).
    pub project: Rect,
    /// The tab's connection in the top bar (a click lists the connections).
    pub conn_menu: Rect,
    pub editor: Rect,
    pub editor_text: Rect,
    /// The transaction mode in the status bar: a click opens the picker.
    pub tx_mode: Rect,
    /// The status bar's key hints, each with the command a click runs.
    pub footer_hints: Vec<(Rect, crate::app::commands::Command)>,
    /// `⋯ +N` where hints didn't fit, and the commands its menu lists.
    pub footer_more: Rect,
    pub footer_hidden: Vec<crate::app::commands::Command>,
    pub tx_picker: Rect,
    pub export_form: Rect,
    pub export_form_spots: Vec<(Rect, super::export_form::ExportClick)>,
    /// The messages in the panes' footers: a click opens them all, whole.
    pub editor_note: Rect,
    pub results_note: Rect,
    /// The line above a plan saying what it's for (a click goes there).
    pub plan_source: Rect,
    /// The same above a result, and its kept results' numbers: x ranges
    /// and indices into `runs`.
    pub run_source: Rect,
    pub run_tabs: Vec<(u16, u16, usize)>,
    /// The kept results' tabs' row, under the statement's.
    pub run_tabs_y: Option<u16>,
    /// The MESSAGES lines, and the index of the first one shown.
    pub messages: Rect,
    pub messages_offset: usize,
    /// QUERY PLAN's text, and how many lines of notes come above the plan
    /// itself: a plan line's row is worked out from them and the scroll
    /// as it is now (`plan_lines.rs`), never kept from a frame before.
    pub plan: Rect,
    pub plan_notes: usize,
    /// The syntax hint under the editor (a click goes to what it's about).
    pub syntax_hint: Rect,
    /// Editor tab strip: (row, then each tab's x range and index).
    pub tabs: Vec<(u16, u16, usize)>,
    pub tabs_y: u16,
    /// "‹N" / "›N" (tabs out of sight): a click lists them all.
    pub tab_more: Vec<(u16, u16)>,
    /// The `+` after the tabs.
    pub new_tab: Option<(u16, u16)>,
    /// The run buttons right of the tabs: x ranges and actions.
    pub run_buttons: Vec<(u16, u16, crate::config::keys::Action)>,
    pub results: Rect,
    /// The rows' place under the statement (where a failure is said).
    pub result_body: Rect,
    /// The result table's body rows, and each visible column's x range.
    pub result_rows: Rect,
    pub result_cols: Vec<(u16, u16, usize)>,
    /// The terminal is too narrow to draw the navigator, on or not.
    pub navigator_too_narrow: bool,
    /// Ctrl+K's window, while it's shown.
    pub window: WindowHits,
    /// Ctrl+K's window's box as last drawn: its search, opened from it,
    /// takes the same place.
    pub window_box: Rect,
    /// The open pop-up menu, and which item each row of it draws.
    pub menu: Rect,
    pub menu_rows: Vec<(u16, usize)>,
    /// The library window's rows, and the index of the first one shown.
    pub library_list: (Rect, usize),
    /// The library's preview lines, to pick a part of with the mouse.
    pub library_preview: Rect,
    /// The library's tab row, and each tab's columns on it.
    pub library_tabs: (u16, Vec<(u16, u16, crate::app::windows::library::LibraryTab)>),
    /// The projects and connections panes: each list's rows and the
    /// index of the first one shown, and the settings pane.
    pub manager_projects: (Rect, usize),
    pub manager_connections: (Rect, usize),
    pub manager_settings: Rect,
    /// The projects pane and the settings pane as drawn, for Ctrl+←/→.
    pub manager_panes: (Option<Rect>, Option<Rect>),
    /// The results pane's tabs: their x ranges, and their row.
    pub result_tabs: Vec<(u16, u16, ResultTab)>,
    /// `export ▾` and `menu ▾` right of them: x ranges, and whether it's
    /// the export menu.
    pub result_buttons: Vec<(u16, u16, bool)>,
    pub result_tabs_y: u16,
}

/// Where Ctrl+K's window drew its parts: its box, each tab's columns on the
/// tab row, which item each row draws, and an open group's box and rows.
/// `drawn`: the tab and group they were drawn for, so a click before the
/// next frame (the window just shown, another tab) isn't read against
/// another window's places.
#[derive(Clone, Debug, Default)]
pub struct WindowHits {
    pub drawn: Option<(super::query_screen::window::WinTab, Option<char>)>,
    pub rect: Rect,
    pub tabs_y: u16,
    pub tabs: Vec<(u16, u16, super::query_screen::window::WinTab)>,
    pub rows: Vec<(u16, usize)>,
    pub sub: Rect,
    pub sub_rows: Vec<(u16, usize)>,
}
