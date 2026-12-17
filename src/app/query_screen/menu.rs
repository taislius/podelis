//! Pop-up menus: right-click a pane (or its `menu ▾`) to see what you can
//! do there, each with its key. (Ctrl+K m opens Ctrl+K's window
//! on the pane's tab: `window`.) Each menu is data: groups of commands. What doesn't apply stays in
//! its place, dimmed, and says why when chosen; destructive items are last,
//! apart.

use crate::app::commands::{self, Can, Command as C, Here};
use crate::app::*;
use crate::config::keys::Action as A;

#[derive(Clone, Debug)]
pub struct MenuItem {
    pub label: String,
    /// The key that does the same, shown as a hint.
    pub keys: String,
    /// That key, when it's one a press in the menu takes.
    key: Option<KeyCode>,
    /// Doesn't apply now: drawn dimmed.
    pub dimmed: bool,
    pub command: C,
}

pub struct Menu {
    pub title: &'static str,
    pub items: Vec<MenuItem>,
    /// The items a separator comes before.
    gaps: Vec<usize>,
    pub selected: usize,
    /// The first row drawn, when they don't all fit.
    pub scroll: usize,
    /// Screen cell the menu opens at (top-left).
    pub at: (u16, u16),
}

impl Menu {
    /// Its rows, an item's index or a separator (`None`). With no room for
    /// the separators, they go first.
    pub fn rows(&self, room: usize) -> Vec<Option<usize>> {
        let with_gaps = self.items.len() + self.gaps.len() <= room;
        let mut rows = Vec::with_capacity(self.items.len() + self.gaps.len());
        for i in 0..self.items.len() {
            if with_gaps && self.gaps.contains(&i) {
                rows.push(None);
            }
            rows.push(Some(i));
        }
        rows
    }
}

const OTHER_RESULTS_MENU: &[&[C]] = &[&[C::NextSet, C::PrevSet], &[C::EarlierResult, C::LaterResult, C::Pin]];

/// What a right-click adds after the window's groups, by pane.
const EDITOR_EXTRA: &[&[C]] = &[
    &[C::Action(A::Find), C::Action(A::SelectWord)],
    &[C::Action(A::SaveTab), C::Action(A::Zoom), C::AllCommands],
    &[C::Action(A::CloseTab)],
];
const RESULTS_EXTRA: &[&[C]] = &[&[C::Action(A::Zoom), C::Action(A::CheckConnection)]];
const PLAN_EXTRA: &[&[C]] = &[&[C::Action(A::Zoom)]];
const NAVIGATOR_EXTRA: &[&[C]] = &[&[C::Action(A::Zoom)]];

/// What deletes or closes: last in a menu, apart.
const APART: &[C] = &[C::DeleteRows, C::Action(A::CloseTab)];

impl App {
    /// Opens a menu of these groups, at `at` or next to the focused pane.
    fn show_menu<G, I>(&mut self, title: &'static str, groups: G, at: Option<(u16, u16)>)
    where
        G: IntoIterator<Item = I>,
        I: IntoIterator<Item = C>,
    {
        let here = self.here();
        let mut items = Vec::new();
        let mut gaps = Vec::new();
        let editable = std::cell::OnceCell::new();
        for group in groups {
            if !items.is_empty() {
                gaps.push(items.len());
            }
            items.extend(group.into_iter().map(|command| MenuItem {
                label: command.label(self),
                keys: command.key_here(self, here),
                key: command.key_code_here(here).filter(|code| *code != KeyCode::Enter),
                dimmed: matches!(self.can_with(command, &editable), Can::No { .. }),
                command,
            }));
        }
        let at = at.unwrap_or_else(|| self.menu_anchor());
        self.popups.completion = None;
        self.popups.menu = Some(Menu { title, items, gaps, selected: 0, scroll: 0, at });
    }

    /// Where a menu goes with no click to open at: the top of the focused
    /// pane's inside (by the editor where that pane isn't drawn). A key
    /// opens Ctrl+K's window instead; only a click places a menu.
    fn menu_anchor(&self) -> (u16, u16) {
        let pane = match self.focus {
            Focus::Editor => self.hits.editor,
            Focus::Schema => self.hits.schema.unwrap_or(self.hits.editor),
            Focus::Results => self.hits.results,
        };
        (pane.x + 2, pane.y + 2)
    }

    /// The key hints the status bar had no room for (`⋯ +N`), as a menu
    /// rising from `at`, where it was clicked.
    pub(super) fn open_hidden_hints(&mut self, commands: Vec<C>, (x, y): (u16, u16)) {
        let rows = commands.len() as u16 + 2;
        self.show_menu(t!("menu.more_keys_title"), [commands], Some((x, y.saturating_sub(rows))));
    }

    /// The focused pane's menu, at `at` (a click) or next to the pane.
    pub(super) fn open_menu(&mut self, at: Option<(u16, u16)>) {
        let here = self.here();
        let title = match here {
            Here::PlanTable => t!("results.plan"),
            Here::Navigator => t!("menu.navigator_title"),
            Here::Editor => t!("menu.editor_title"),
            Here::Rows | Here::Messages | Here::PlanText | Here::Empty => t!("menu.results_title"),
        };
        let groups = self.pane_menu_groups(here);
        self.show_menu(title, groups, at);
    }

    /// A right-click's menu in `here`, from Ctrl+K's window: the groups of
    /// its tab (the editor's: Edit's clipboard, then Query), each with what
    /// works in this pane, a Ctrl+K group's commands in its place; then what
    /// the pane adds; what deletes or closes last, apart. In the results and
    /// the navigator only what the pane's own keys do, so each item's key
    /// works in the menu too.
    pub fn pane_menu_groups(&self, here: Here) -> Vec<Vec<C>> {
        use super::window::{Entry, Heading, WinTab};
        type Sections = Vec<(Heading, &'static [Entry])>;
        let (sections, extra): (Sections, &[&[C]]) = match here {
            Here::Editor => {
                let clipboard = WinTab::Edit.sections().iter().filter(|(h, _)| *h == Heading::Clipboard);
                (clipboard.chain(WinTab::Query.sections()).copied().collect(), EDITOR_EXTRA)
            }
            Here::Navigator => (WinTab::Schema.sections().to_vec(), NAVIGATOR_EXTRA),
            // A plan's table is only looked at: nothing that changes rows or
            // goes on to other ones.
            Here::PlanTable => (
                WinTab::Results
                    .sections()
                    .iter()
                    .filter(|(h, _)| !matches!(h, Heading::Other | Heading::Change))
                    .copied()
                    .collect(),
                PLAN_EXTRA,
            ),
            Here::Rows | Here::Messages | Here::PlanText | Here::Empty => {
                (WinTab::Results.sections().to_vec(), RESULTS_EXTRA)
            }
        };
        let results = !matches!(here, Here::Editor | Here::Navigator);
        // In the results Export is the pane's `E`.
        let in_pane = |c: C| if results && c == C::Action(A::Export) { C::ExportMenu } else { c };
        let works = |c: C| match c {
            _ if here == Here::Editor => true,
            C::Follow if here == Here::PlanTable => false,
            C::Action(_) => !results,
            _ => c.key_code_here(here).is_some(),
        };
        let mut groups: Vec<Vec<C>> = Vec::new();
        let mut apart: Vec<C> = Vec::new();
        for (_, entries) in sections {
            let mut group = Vec::new();
            for entry in entries {
                let commands = match *entry {
                    Entry::Item(c) => vec![c],
                    Entry::Group(g) => self.group_commands(g).unwrap_or_default(),
                };
                for c in commands.into_iter().map(in_pane).filter(|c| works(*c)) {
                    if APART.contains(&c) { apart.push(c) } else { group.push(c) }
                }
            }
            groups.push(group);
        }
        for more in extra {
            let shown: Vec<C> = groups.iter().flatten().copied().collect();
            let (last, group): (Vec<C>, Vec<C>) =
                more.iter().copied().filter(|c| !shown.contains(c)).partition(|c| APART.contains(c));
            groups.push(group);
            apart.extend(last);
        }
        groups.push(apart);
        groups.retain(|g| !g.is_empty());
        groups
    }

    /// The focused pane's menu, as a right-click there opens it.
    #[cfg(test)]
    pub fn open_pane_menu_for_tests(&mut self) {
        self.open_menu(None);
    }

    /// The formats the marked rows (or those shown) can go `to`: the
    /// clipboard (`C`), or an app (`o`).
    pub(in crate::app) fn open_rows_menu(&mut self, to: Dest) {
        let title = if to == Dest::Copy { t!("menu.copy_title") } else { t!("menu.open_title") };
        self.show_menu(title, [Format::for_dest(to).map(move |format| C::Rows { to, format })], None);
        // `C` opened this one; `C` again, or `Enter`, is Markdown: what `C`
        // has always copied.
        let markdown = C::Rows { to: Dest::Copy, format: Format::Markdown };
        if let Some(menu) = &mut self.popups.menu
            && let Some(at) = menu.items.iter().position(|i| i.command == markdown)
        {
            menu.selected = at;
            menu.items[at].key = Some(KeyCode::Char('C'));
            menu.items[at].keys = "C".to_string();
        }
    }

    /// A script's other result sets, and the results kept from earlier runs.
    pub(in crate::app) fn open_other_results_menu(&mut self) {
        let groups = OTHER_RESULTS_MENU.iter().map(|group| group.iter().copied());
        self.show_menu(t!("menu.other_results_title"), groups, None);
    }

    /// `o`: the formats to open the rows in, each with what opens it.
    pub(in crate::app) fn open_viewer_menu(&mut self) {
        self.open_rows_menu(Dest::Open);
        let shown: Vec<String> = Format::for_dest(Dest::Open)
            .map(|format| {
                let viewer = self.viewer_for(format);
                let program = viewer.command().split_whitespace().next().unwrap_or_default();
                match (program, viewer.in_terminal()) {
                    ("open" | "xdg-open", false) => t!("menu.its_app").to_string(),
                    (program, true) => t!("menu.here", program = program),
                    (program, false) => program.to_string(),
                }
            })
            .collect();
        if let Some(menu) = &mut self.popups.menu {
            for (item, keys) in menu.items.iter_mut().zip(shown) {
                item.keys = keys;
            }
        }
    }

    pub(super) fn handle_menu_key(&mut self, key: KeyEvent) {
        let Some(menu) = &mut self.popups.menu else { return };
        // An item's own key first: it does what the item says. (`m` closes;
        // j and k move, unless an item has the key.)
        let own = menu.items.iter().find(|i| i.key == Some(key.code)).filter(|_| commands::is_plain(key)).cloned();
        if own.is_none()
            && let Some(i) = list::step(menu.selected, menu.items.len(), key, Nav::MENU)
        {
            menu.selected = i;
            return;
        }
        let (chosen, picked) = match key.code {
            KeyCode::Esc | KeyCode::Char('m') => {
                self.popups.menu = None;
                return;
            }
            KeyCode::Enter => (menu.items.get(menu.selected).cloned(), true),
            _ => (own, false),
        };
        let Some(item) = chosen else { return };
        self.popups.menu = None;
        // Picked (not by its own key): its key is said, to learn it.
        if picked {
            return self.run_command_reached(item.command);
        }
        if self.run_command_ran(item.command) {
            self.recent.push(item.command);
        }
    }

    /// Clicks on the menu: choose an item, or close it when clicking
    /// outside. The UI noted which item it drew on each row.
    pub(super) fn click_menu(&mut self, x: u16, y: u16) {
        let r = self.hits.menu;
        if !(x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height) {
            self.popups.menu = None;
            return;
        }
        let Some(&(_, index)) = self.hits.menu_rows.iter().find(|(row, _)| *row == y) else { return };
        if let Some(menu) = &mut self.popups.menu {
            menu.selected = index;
        }
        self.handle_menu_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    }
}
