//! The mouse, wherever it's used: the top bar's project (on any screen),
//! the manager screens' clicks, then the query screen's
//! (`query_screen::mouse`, which hands each pane its own: `editor::mouse`,
//! `results::mouse`, `navigator::mouse`). What they share: a double click,
//! the wheel's step, `inside`.

use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

use super::*;

pub(in crate::app) const DOUBLE_CLICK: Duration = Duration::from_millis(400);
/// Lines (or rows) a turn of the wheel moves.
pub(in crate::app) const WHEEL_LINES: usize = 3;

pub(in crate::app) fn inside(r: Rect, x: u16, y: u16) -> bool {
    x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height
}

impl App {
    pub fn handle_mouse(&mut self, ev: MouseEvent) {
        self.on_input(|app| app.mouse(ev));
    }

    /// A click at (`x`, `y`), remembered: whether it's the second of a
    /// double click.
    pub(in crate::app) fn double_click(&mut self, x: u16, y: u16) -> bool {
        let double = self.panes.last_click.is_some_and(|(t, cx, cy)| t.elapsed() < DOUBLE_CLICK && cx == x && cy == y);
        self.panes.last_click = Some((Instant::now(), x, y));
        double
    }

    fn mouse(&mut self, ev: MouseEvent) {
        let (x, y) = (ev.column, ev.row);
        // Only a drag goes on scrolling (a lost button-up mustn't).
        if !matches!(ev.kind, MouseEventKind::Drag(_)) {
            self.panes.drag_out = None;
        }
        let click = matches!(ev.kind, MouseEventKind::Down(MouseButton::Left));
        // A key learned from the last click is said until the next click
        // (one that teaches says its own).
        if matches!(ev.kind, MouseEventKind::Down(_)) {
            self.notes.taught = None;
        }
        // The project's name in the top bar: on the tabs, the projects to
        // switch to, hanging under it; elsewhere, the projects pane.
        if click && inside(self.hits.project, x, y) && self.screen != Screen::Projects && !self.busy_for_clicks() {
            if self.screen == Screen::Query {
                self.open_project_menu((self.hits.project.x, self.hits.project.y + 1));
                return self.teach_action(crate::config::keys::Action::ProjectList);
            }
            return self.open_manager(Screen::Projects);
        }
        // The tab's connection: the project's connections, for this tab.
        if click && self.screen == Screen::Query && inside(self.hits.conn_menu, x, y) && !self.busy_for_clicks() {
            self.open_connection_menu((self.hits.conn_menu.x, self.hits.conn_menu.y + 1));
            return self.teach_action(crate::config::keys::Action::TabConnection);
        }
        if !matches!(self.screen, Screen::Query) {
            if click {
                let double = self.double_click(x, y);
                self.click_manager(x, y, double);
            }
            return;
        }
        self.query_screen_mouse(ev);
    }
}
