//! The panes' layout: the navigator shown or not and its width, the
//! editor's share of the height, the zooms, and the mouse's drags.

use std::time::Instant;

/// What's shown and how big, the zooms, and the mouse's drags.
#[derive(Default)]
pub struct Panes {
    /// The schema navigator is toggled on (Ctrl+W n).
    pub schema_visible: bool,
    /// Whether the schema navigator is actually on screen: hidden in
    /// narrow terminals even when toggled on (`fit_query_screen`).
    pub schema_shown: bool,
    /// Pane sizes moved with Ctrl+W + - < >: the navigator's width (`None`
    /// for a quarter of the screen) and the editor's share of the height,
    /// in percent.
    pub schema_width: Option<u16>,
    pub editor_percent: u16,
    /// Lines visible in the editor, recorded by the UI for PageUp/PageDown.
    pub editor_height: usize,
    /// The focused pane fills the screen (`z`, Ctrl+W z).
    pub zoomed: bool,
    /// The editor shows only the statement at the cursor (or the
    /// selection's lines), in a pop-over (Ctrl+K e b).
    pub statement_zoom: bool,
    /// For double clicks and drags: the last click (time, column, row), and
    /// whether a drag in the editor is selecting.
    pub(in crate::app) last_click: Option<(Instant, u16, u16)>,
    pub(in crate::app) dragging: bool,
    /// That drag held past the editor's top or bottom: where (column,
    /// row), and when it scrolls on again with the pointer kept still.
    pub(in crate::app) drag_out: Option<(u16, u16, Instant)>,
    /// A drag selecting the plan's lines.
    pub plan_dragging: bool,
    /// A drag over MESSAGES selecting messages.
    pub messages_dragging: bool,
    /// Ctrl+W was pressed: the next key is a pane's (`w`, `h`, `z`…).
    pub window_prefix: bool,
    /// The pane focused before this one, for Ctrl+W p (and Ctrl+W l from
    /// the navigator: back to the editor or the results, whichever it was).
    pub(in crate::app) previous_focus: Option<crate::app::Focus>,
}

/// The editor's share of the height as the screen starts.
pub const EDITOR_PERCENT: u16 = 40;

/// Below this width the navigator is hidden even when toggled on.
const NAVIGATOR_MIN_SCREEN_WIDTH: u16 = 90;

impl crate::app::App {
    /// The query screen is `width` columns wide: whether the navigator fits
    /// (said for the commands that need it), and the keys taken off it when
    /// it's hidden. Asked by the UI as it lays the screen out.
    pub fn fit_query_screen(&mut self, width: u16) -> bool {
        let fits = width >= NAVIGATOR_MIN_SCREEN_WIDTH;
        self.hits.navigator_too_narrow = !fits;
        self.panes.schema_shown = self.panes.schema_visible && fits;
        if !self.panes.schema_shown && self.focus == crate::app::Focus::Schema {
            self.focus = crate::app::Focus::Editor;
        }
        self.panes.schema_shown
    }
}

use crate::app::{App, Focus};
use crate::config::keys::Action;
use crossterm::event::{KeyCode, KeyEvent};

/// How far Ctrl+W + - and < > move a border.
const STEP: u16 = 5;

impl App {
    /// Ctrl+W: the next key is a pane's. A small menu lists them until it
    /// comes (`ui`'s `draw_window_keys`); the status bar keeps what it says.
    /// The completion list closes (the key after goes to the panes); with
    /// another popup open there's no pane to go to.
    pub(in crate::app) fn start_window_prefix(&mut self) {
        self.popups.completion = None;
        self.panes.window_prefix = self.overlays().is_empty();
    }

    /// The key after Ctrl+W: its action, if it can run here, or nothing
    /// (Esc, or a key without one, says so).
    pub(in crate::app) fn handle_window_prefix_key(&mut self, key: KeyEvent) {
        self.panes.window_prefix = false;
        let KeyCode::Char(c) = key.code else {
            if key.code != KeyCode::Esc {
                let prefix = self.keymap.first_label(Action::Window).to_string();
                self.set_status(t!("window_keys.none", key = prefix), false);
            }
            return;
        };
        // As Ctrl+K's letters run theirs: what can't run here says why.
        if let Some(action) = self.keymap.window_action(c) {
            self.run_command_ran(crate::app::commands::Command::Action(action));
            return;
        }
        let prefix = self.keymap.first_label(Action::Window).to_string();
        self.set_status(t!("window_keys.none", key = format!("{prefix} {c}")), false);
    }

    /// The panes in their round order: the editor, the results, the
    /// navigator (when it's on screen).
    fn pane_order(&self) -> Vec<Focus> {
        let mut order = vec![Focus::Editor, Focus::Results];
        if self.panes.schema_shown {
            order.push(Focus::Schema);
        }
        order
    }

    /// The next (or previous) pane, round.
    pub(in crate::app) fn cycle_focus(&mut self, forward: bool) {
        let order = self.pane_order();
        let idx = order.iter().position(|f| *f == self.focus).unwrap_or(0);
        let n = order.len();
        self.focus = order[if forward { (idx + 1) % n } else { (idx + n - 1) % n }];
    }

    /// The pane in a direction from this one: the navigator is left of
    /// both the others, the editor above the results. None that way: it
    /// stays.
    pub(in crate::app) fn focus_toward(&mut self, action: Action) {
        let to = match (action, self.focus) {
            (Action::PaneLeft, Focus::Editor | Focus::Results) if self.panes.schema_shown => Focus::Schema,
            (Action::PaneRight, Focus::Schema) => match self.panes.previous_focus {
                Some(Focus::Results) => Focus::Results,
                _ => Focus::Editor,
            },
            (Action::PaneDown, Focus::Editor) => Focus::Results,
            (Action::PaneUp, Focus::Results) => Focus::Editor,
            _ => return,
        };
        self.focus = to;
    }

    /// The pane focused before this one (Ctrl+W p), while it's on screen.
    pub(in crate::app) fn focus_previous(&mut self) {
        if let Some(to) = self.panes.previous_focus.filter(|f| self.pane_order().contains(f)) {
            self.focus = to;
        }
    }

    /// Ctrl+W + - < > =: the focused pane's borders. Taller and shorter
    /// move the line between the editor and the results; wider and
    /// narrower the navigator's (the navigator wider is the others
    /// narrower). The zoomed pane has none to move.
    pub(in crate::app) fn resize_pane(&mut self, action: Action) {
        if self.panes.zoomed {
            return;
        }
        let editor = self.focus == Focus::Editor;
        match action {
            Action::PaneTaller | Action::PaneShorter if self.focus != Focus::Schema => {
                let grow_editor = (action == Action::PaneTaller) == editor;
                let p = self.panes.editor_percent;
                self.panes.editor_percent =
                    if grow_editor { (p + STEP).min(90) } else { p.saturating_sub(STEP).max(10) };
            }
            Action::PaneWider | Action::PaneNarrower if self.panes.schema_shown => {
                // From the width drawn, border included (the limits it's
                // drawn within depend on the screen).
                let Some(area) = self.hits.schema else { return };
                let wider_navigator = (action == Action::PaneWider) == (self.focus == Focus::Schema);
                self.panes.schema_width =
                    Some(if wider_navigator { area.width + 2 } else { area.width.saturating_sub(2) });
            }
            Action::PaneReset => {
                self.panes.editor_percent = EDITOR_PERCENT;
                self.panes.schema_width = None;
            }
            _ => {}
        }
    }
}
