//! Ctrl+K's window: the one menu. Letters typed quickly run as they always
//! have; after the pause (or at once by Ctrl+K m) it shows tabs along
//! the top: **Keys** (every letter) and one per kind of work, each its
//! commands in named groups. A letter in it is its Ctrl+K letter and
//! nothing else; a command without one is reached by the arrows or `/`.
//! What doesn't apply stays in its place, dimmed, and says why.

use crate::app::commands::{Can, Command as C, Here};
use crate::app::*;
use crate::config::keys::{Action as A, LeaderStep};

/// The window's tabs, in their order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum WinTab {
    /// Every Ctrl+K letter at a glance: where the pause lands.
    #[default]
    Keys,
    Query,
    Edit,
    Results,
    Schema,
    Tabs,
    Connection,
    View,
}

impl WinTab {
    pub const ALL: [WinTab; 8] = [
        WinTab::Keys,
        WinTab::Query,
        WinTab::Edit,
        WinTab::Results,
        WinTab::Schema,
        WinTab::Tabs,
        WinTab::Connection,
        WinTab::View,
    ];

    pub fn title(self) -> &'static str {
        match self {
            WinTab::Keys => t!("window.keys"),
            WinTab::Query => t!("window.query"),
            WinTab::Edit => t!("window.edit"),
            WinTab::Results => t!("window.results"),
            WinTab::Schema => t!("window.schema"),
            WinTab::Tabs => t!("window.tabs"),
            WinTab::Connection => t!("window.connection"),
            WinTab::View => t!("window.view"),
        }
    }

    /// The focused pane's tab.
    pub fn of(here: Here) -> WinTab {
        match here {
            Here::Editor => WinTab::Query,
            Here::Navigator => WinTab::Schema,
            Here::Rows | Here::PlanTable | Here::Messages | Here::PlanText | Here::Empty => WinTab::Results,
        }
    }

    /// `by` tabs on, round.
    fn step(self, by: isize) -> WinTab {
        let at = WinTab::ALL.iter().position(|t| *t == self).unwrap_or(0) as isize;
        let n = WinTab::ALL.len() as isize;
        WinTab::ALL[(at + by).rem_euclid(n) as usize]
    }

    /// Its groups (none for Keys: it's drawn as the letters).
    pub fn sections(self) -> &'static [(Heading, &'static [Entry])] {
        match self {
            WinTab::Keys => &[],
            WinTab::Query => QUERY,
            WinTab::Edit => EDIT,
            WinTab::Results => RESULTS,
            WinTab::Schema => SCHEMA,
            WinTab::Tabs => TABS,
            WinTab::Connection => CONNECTION,
            WinTab::View => VIEW,
        }
    }
}

/// An item in a tab: a command, or a Ctrl+K group's letter (`►`: its own
/// letters beside it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    Item(C),
    Group(char),
}

/// A group's name over its items.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heading {
    Recent,
    Run,
    Transaction,
    Statement,
    Clipboard,
    Editing,
    Look,
    Find,
    Copy,
    Send,
    Other,
    Change,
    Use,
    Tabs,
    Connection,
    View,
    Panes,
    App,
}

impl Heading {
    pub fn title(self) -> &'static str {
        match self {
            Heading::Recent => t!("window.recent"),
            Heading::Run => t!("group.run"),
            Heading::Transaction => t!("group.transaction"),
            Heading::Statement => t!("window.statement"),
            Heading::Clipboard => t!("window.clipboard"),
            Heading::Editing => t!("group.editor"),
            Heading::Look => t!("window.look"),
            Heading::Find => t!("window.find"),
            Heading::Copy => t!("window.copy"),
            Heading::Send => t!("window.send"),
            Heading::Other => t!("window.other"),
            Heading::Change => t!("window.change"),
            Heading::Use => t!("window.use"),
            Heading::Tabs => t!("group.tabs"),
            Heading::Connection => t!("group.connection"),
            Heading::View => t!("group.view"),
            Heading::Panes => t!("window.panes"),
            Heading::App => t!("group.app"),
        }
    }
}

use Entry::{Group as G, Item as I};

const QUERY: &[(Heading, &[Entry])] = &[
    (
        Heading::Run,
        &[
            I(C::Action(A::Run)),
            I(C::Action(A::RunStatement)),
            I(C::Action(A::Explain)),
            I(C::Action(A::ExplainAnalyze)),
            I(C::Action(A::CompareRows)),
            I(C::Action(A::Ask)),
            G('y'),
        ],
    ),
    (Heading::Transaction, &[I(C::Action(A::Commit)), I(C::Action(A::Rollback)), I(C::Action(A::TxMode))]),
    (
        Heading::Statement,
        &[
            I(C::Action(A::Format)),
            I(C::Action(A::Comment)),
            I(C::Action(A::SelectStatement)),
            I(C::Action(A::ZoomStatement)),
            I(C::Action(A::NextWarning)),
            I(C::Action(A::InsertSnippet)),
            I(C::Action(A::SaveStatement)),
            I(C::Action(A::Library)),
        ],
    ),
];

const EDIT: &[(Heading, &[Entry])] = &[
    (Heading::Clipboard, &[I(C::ClipCopy), I(C::ClipCut), I(C::ClipPaste)]),
    (
        Heading::Editing,
        &[
            I(C::Action(A::Undo)),
            I(C::Action(A::Redo)),
            I(C::Action(A::Find)),
            I(C::Action(A::SelectWord)),
            I(C::Action(A::Complete)),
            I(C::Action(A::HistoryPrev)),
            I(C::Action(A::HistoryNext)),
        ],
    ),
];

const RESULTS: &[(Heading, &[Entry])] = &[
    (
        Heading::Look,
        &[
            I(C::ShowRows),
            I(C::ShowMessages),
            I(C::ShowPlan),
            I(C::FullValue),
            I(C::RecordView),
            I(C::Vertical),
            I(C::WholeMessage),
        ],
    ),
    (Heading::Find, &[I(C::Sort), I(C::FilterRows), I(C::Chart), I(C::Follow)]),
    (
        Heading::Copy,
        &[
            I(C::CopyCell),
            I(C::CopyRow),
            I(C::CopyMenu),
            I(C::CopyMessage),
            I(C::CopyMessages),
            I(C::CopyPlanLines),
            I(C::CopyWholePlan),
        ],
    ),
    (Heading::Send, &[I(C::Action(A::Export)), I(C::OpenRows), I(C::PipeRows)]),
    (Heading::Other, &[I(C::LoadMore), I(C::OtherResults), I(C::GoToStatement), I(C::GoToError)]),
    (Heading::Change, &[I(C::EditCell), I(C::AddRow), I(C::MarkRow), I(C::DeleteRows)]),
];

const SCHEMA: &[(Heading, &[Entry])] = &[
    (Heading::Look, &[I(C::Expand), I(C::Definition), I(C::Related)]),
    (Heading::Use, &[I(C::SelectFrom), I(C::AnalyzeTable), I(C::CopyName), I(C::PickDatabase)]),
    (Heading::Find, &[I(C::FilterNames), I(C::OrderNames), I(C::SystemTables), I(C::RefreshSchema)]),
];

const TABS: &[(Heading, &[Entry])] = &[(
    Heading::Tabs,
    &[
        I(C::Action(A::NewTab)),
        I(C::Action(A::TabList)),
        I(C::Action(A::RenameTab)),
        I(C::Action(A::SaveTab)),
        I(C::Action(A::PrevTab)),
        I(C::Action(A::NextTab)),
        I(C::Action(A::CloseTab)),
    ],
)];

const CONNECTION: &[(Heading, &[Entry])] = &[(
    Heading::Connection,
    &[
        I(C::Action(A::OpenConnection)),
        I(C::Action(A::ConnectionList)),
        I(C::Action(A::TabConnection)),
        I(C::Action(A::Projects)),
        I(C::Action(A::ProjectList)),
        I(C::RenameProject),
        I(C::Action(A::CheckConnection)),
        G('s'),
        I(C::Action(A::Disconnect)),
    ],
)];

const VIEW: &[(Heading, &[Entry])] = &[
    (
        Heading::View,
        &[
            I(C::Action(A::ToggleSchema)),
            I(C::Action(A::Zoom)),
            I(C::Action(A::Messages)),
            I(C::Action(A::Watch)),
            I(C::Action(A::Redraw)),
        ],
    ),
    (
        Heading::Panes,
        &[
            I(C::Action(A::PaneNext)),
            I(C::Action(A::PanePrev)),
            I(C::Action(A::PaneLast)),
            I(C::Action(A::PaneLeft)),
            I(C::Action(A::PaneRight)),
            I(C::Action(A::PaneUp)),
            I(C::Action(A::PaneDown)),
            I(C::Action(A::PaneTaller)),
            I(C::Action(A::PaneShorter)),
            I(C::Action(A::PaneWider)),
            I(C::Action(A::PaneNarrower)),
            I(C::Action(A::PaneReset)),
        ],
    ),
    (Heading::App, &[I(C::Action(A::Settings)), I(C::Help), I(C::AllCommands), I(C::CopyDiagnostics), I(C::Quit)]),
];

/// Where the window is: its tab, and the item selected in it (and in an
/// open group's letters).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WinState {
    pub tab: WinTab,
    pub selected: usize,
    pub sub_selected: usize,
    /// Whether an item is picked: none until ↑ ↓, the mouse or a group,
    /// so Enter on a window just shown searches (as Ctrl+K Enter always
    /// has) and never runs whatever happens to come first.
    pub picked: bool,
}

/// A row of a tab, as drawn.
#[derive(Clone, Debug)]
pub enum Row {
    Heading(&'static str),
    Gap,
    /// An item, by its place among the tab's items.
    Item(usize),
}

/// An item as the window shows it.
#[derive(Clone, Debug)]
pub struct WinItem {
    pub entry: Entry,
    /// Its Ctrl+K letter(s), if it has any.
    pub letter: String,
    pub label: String,
    /// Its other key (an F-key, a chord, a pane's key).
    pub keys: String,
    pub dimmed: bool,
    /// What it does, or why it's dimmed: the window's bottom line.
    pub hint: String,
}

/// At most this many run lately, over a tab's groups.
const RECENT: usize = 3;

impl App {
    /// The letters of `action` after Ctrl+K, its shortest ("s i" for a
    /// group's).
    fn leader_letters(&self, action: A) -> String {
        let keys = self.keymap.leader_keys();
        let best = keys.iter().filter(|(_, a)| *a == action).min_by_key(|(k, _)| k.len());
        let said = |c: &char| if *c == ' ' { "Space".to_string() } else { c.to_string() };
        best.map(|(k, _)| k.iter().map(said).collect::<Vec<_>>().join(" ")).unwrap_or_default()
    }

    /// A command's key that isn't Ctrl+K's: an F-key, a chord, or its pane's.
    fn other_key(&self, command: C) -> String {
        let leader = format!("{} ", self.keymap.first_label(A::Palette));
        match command {
            // Its pane's key, `e`, beside its Ctrl+K letter `E`.
            C::Action(A::Export) => C::ExportMenu.key_here(self, Here::Rows),
            C::Action(a) => {
                let mut keys = self.keymap.label(a).split(" · ");
                keys.find(|k| !k.starts_with(&leader)).unwrap_or_default().to_string()
            }
            C::Help => "F1".to_string(),
            C::Quit => "Ctrl+Q".to_string(),
            C::AllCommands => String::new(),
            _ => [Here::Rows, Here::Messages, Here::PlanText, Here::Empty, Here::Navigator, Here::Editor]
                .into_iter()
                .map(|here| command.key_here(self, here))
                .find(|k| !k.is_empty())
                .unwrap_or_default(),
        }
    }

    fn win_item(&self, entry: Entry, editable: &std::cell::OnceCell<Result<(), String>>) -> WinItem {
        match entry {
            Entry::Item(command) => {
                let letter = if let C::Action(a) = command { self.leader_letters(a) } else { String::new() };
                let (dimmed, hint) = match self.can_with(command, editable) {
                    Can::No { why, .. } => (true, why),
                    Can::Yes => (false, command.text(self)),
                };
                let label = short_label(&command.label(self));
                WinItem { entry, letter, label, keys: self.other_key(command), dimmed, hint }
            }
            Entry::Group(c) => {
                let label = group_name(c).to_string();
                let hint = self.group_items(c).iter().map(|i| i.label.as_str()).collect::<Vec<_>>().join(", ");
                WinItem { entry, letter: c.to_string(), label, keys: "►".to_string(), dimmed: false, hint }
            }
        }
    }

    /// A tab's items, in order: those run lately first, then the groups'.
    pub fn win_items(&self, tab: WinTab) -> Vec<WinItem> {
        self.win_layout(tab).1
    }

    /// A tab's rows (headings, gaps, items) and its items.
    pub fn win_layout(&self, tab: WinTab) -> (Vec<Row>, Vec<WinItem>) {
        let editable = std::cell::OnceCell::new();
        let mut rows = Vec::new();
        let mut items = Vec::new();
        let mut recent: Vec<(usize, C)> = tab
            .sections()
            .iter()
            .flat_map(|(_, entries)| entries.iter())
            .filter_map(|e| if let Entry::Item(c) = e { self.recent.rank(*c).map(|r| (r, *c)) } else { None })
            .collect();
        recent.sort_by_key(|(rank, _)| *rank);
        recent.truncate(RECENT);
        let mut add = |rows: &mut Vec<Row>, heading: Heading, entries: &mut dyn Iterator<Item = Entry>| {
            if !rows.is_empty() {
                rows.push(Row::Gap);
            }
            rows.push(Row::Heading(heading.title()));
            // A group's letter rebound to run something isn't a group.
            let groups = |e: &Entry| match e {
                Entry::Group(c) => self.keymap.leader_step(&[*c]) == LeaderStep::Group,
                Entry::Item(_) => true,
            };
            for entry in entries.filter(groups) {
                rows.push(Row::Item(items.len()));
                items.push(self.win_item(entry, &editable));
            }
        };
        if !recent.is_empty() {
            add(&mut rows, Heading::Recent, &mut recent.iter().map(|(_, c)| Entry::Item(*c)));
        }
        for (heading, entries) in tab.sections() {
            add(&mut rows, *heading, &mut entries.iter().copied());
        }
        (rows, items)
    }

    /// A Ctrl+K group's commands, each by its second letter.
    pub fn group_items(&self, group: char) -> Vec<WinItem> {
        let editable = std::cell::OnceCell::new();
        self.keymap
            .leader_keys()
            .into_iter()
            .filter(|(k, _)| k.len() == 2 && k[0] == group)
            .map(|(k, a)| WinItem { letter: k[1].to_string(), ..self.win_item(Entry::Item(C::Action(a)), &editable) })
            .collect()
    }

    /// Ctrl+K m: the window at once, on the focused pane's tab.
    pub(in crate::app) fn open_window(&mut self) {
        self.open_palette(true);
    }

    /// A key in the shown window that isn't a letter: tabs, moving, Enter.
    /// `false`: not one of the window's (the letters' handling goes on).
    pub(in crate::app) fn handle_window_key(&mut self, key: KeyEvent) -> bool {
        let Some(palette) = &self.popups.palette else { return false };
        let win = palette.win;
        let group = palette.group();
        let shown = palette.menu_shown();
        let set = |app: &mut App, win: WinState| {
            if let Some(p) = &mut app.popups.palette {
                p.win = win;
            }
        };
        let to_tab = |app: &mut App, by: isize| {
            if let Some(p) = &mut app.popups.palette {
                p.win = WinState { tab: p.win.tab.step(by), ..WinState::default() };
                p.mode = super::palette::PaletteMode::Leader { menu: true, group: None };
            }
            app.notes.status.clear();
        };
        match key.code {
            KeyCode::Tab => to_tab(self, 1),
            KeyCode::BackTab => to_tab(self, -1),
            KeyCode::Right | KeyCode::Left if !shown => {
                to_tab(self, if key.code == KeyCode::Right { 1 } else { -1 });
            }
            // Before it shows nothing is selected to act on: ↑ ↓ and Enter
            // search, as typed quickly they always have.
            _ if !shown => return false,
            // The letters aren't a list: there the moving keys and Enter do
            // nothing (`/` searches); the letters go on as always.
            KeyCode::Up
            | KeyCode::Down
            | KeyCode::PageUp
            | KeyCode::PageDown
            | KeyCode::Home
            | KeyCode::End
            | KeyCode::Enter
                if win.tab == WinTab::Keys => {}
            _ if win.tab == WinTab::Keys && !matches!(key.code, KeyCode::Left | KeyCode::Right) => return false,
            KeyCode::Left if group.is_some() => self.close_window_group(),
            KeyCode::Left => to_tab(self, -1),
            // Nothing picked yet: Enter searches, the first ↑ or ↓ picks
            // the first item, → goes on to the next tab.
            KeyCode::Enter if group.is_none() && !win.picked => {
                if let Some(p) = &mut self.popups.palette {
                    p.search();
                }
            }
            KeyCode::Up | KeyCode::Down | KeyCode::PageUp | KeyCode::PageDown | KeyCode::Home | KeyCode::End
                if group.is_none() && !win.picked =>
            {
                set(self, WinState { selected: 0, picked: true, ..win });
            }
            KeyCode::Right if group.is_none() && !win.picked => to_tab(self, 1),
            KeyCode::Right if group.is_none() => {
                if let Some(Entry::Group(c)) = self.win_items(win.tab).get(win.selected).map(|i| i.entry) {
                    self.open_window_group(c);
                } else {
                    to_tab(self, 1);
                }
            }
            KeyCode::Right => {}
            KeyCode::Enter => match group {
                Some(g) => {
                    let item = self.group_items(g).get(win.sub_selected).cloned();
                    if let Some(item) = item {
                        self.run_window_item(&item);
                    }
                }
                None => {
                    if let Some(item) = self.win_items(win.tab).get(win.selected).cloned() {
                        self.run_window_item(&item);
                    }
                }
            },
            KeyCode::Up | KeyCode::Down | KeyCode::PageUp | KeyCode::PageDown | KeyCode::Home | KeyCode::End => {
                let count = match group {
                    Some(g) => self.group_items(g).len(),
                    None => self.win_items(win.tab).len(),
                };
                let at = if group.is_some() { win.sub_selected } else { win.selected };
                if let Some(i) = list::step(at, count, key, Nav::SEARCHED) {
                    let win = if group.is_some() {
                        WinState { sub_selected: i, ..win }
                    } else {
                        WinState { selected: i, ..win }
                    };
                    set(self, win);
                }
            }
            _ => return false,
        }
        true
    }

    /// An item chosen by Enter: a group opens; what doesn't apply says why
    /// and the window stays; anything else runs, its key said to learn it.
    fn run_window_item(&mut self, item: &WinItem) {
        match item.entry {
            Entry::Group(c) => self.open_window_group(c),
            Entry::Item(_) if item.dimmed => self.set_status(item.hint.clone(), false),
            Entry::Item(command) => {
                self.popups.palette = None;
                self.run_command_reached(command);
            }
        }
    }

    /// The mouse over the window: a click on a tab shows it, on an item
    /// runs it as Enter would (a group opens), outside closes the window;
    /// the wheel moves the selection.
    pub(in crate::app) fn window_mouse(&mut self, kind: crossterm::event::MouseEventKind, x: u16, y: u16) {
        use crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEventKind as M};
        let hits = self.hits.window.clone();
        let inside = super::super::mouse::inside;
        let Some(palette) = &self.popups.palette else { return };
        let (tab, group) = (palette.win.tab, palette.group());
        // Not yet drawn as it is: nothing known to click on.
        if hits.drawn != Some((tab, group)) {
            return;
        }
        match kind {
            M::ScrollDown | M::ScrollUp if tab != WinTab::Keys => {
                self.handle_window_key(KeyEvent::from(if kind == M::ScrollDown { KeyCode::Down } else { KeyCode::Up }));
            }
            M::Down(MouseButton::Left) => {
                if let Some(g) = group.filter(|_| inside(hits.sub, x, y)) {
                    let Some(&(_, i)) = hits.sub_rows.iter().find(|(row, _)| *row == y) else { return };
                    if let Some(p) = &mut self.popups.palette {
                        p.win.sub_selected = i;
                    }
                    if let Some(item) = self.group_items(g).get(i).cloned() {
                        self.run_window_item(&item);
                    }
                } else if !inside(hits.rect, x, y) {
                    self.popups.palette = None;
                } else if y == hits.tabs_y {
                    let Some(&(_, _, to)) = hits.tabs.iter().find(|(a, b, _)| (*a..*b).contains(&x)) else { return };
                    if let Some(p) = &mut self.popups.palette {
                        p.win = WinState { tab: to, ..WinState::default() };
                        p.mode = super::palette::PaletteMode::Leader { menu: true, group: None };
                    }
                    self.notes.status.clear();
                } else if let Some(&(_, i)) = hits.rows.iter().find(|(row, _)| *row == y) {
                    if let Some(p) = &mut self.popups.palette {
                        p.win.selected = i;
                        p.win.picked = true;
                        p.mode = super::palette::PaletteMode::Leader { menu: true, group: None };
                    }
                    if let Some(item) = self.win_items(tab).get(i).cloned() {
                        self.run_window_item(&item);
                    }
                }
            }
            _ => {}
        }
    }

    /// A group opened by its letter: the window on the tab that holds it,
    /// its item selected, so its box hangs beside it (the Keys tab stays).
    pub(in crate::app) fn show_group_tab(&mut self, c: char) {
        let Some(win) = self.popups.palette.as_ref().map(|p| p.win) else { return };
        if win.tab == WinTab::Keys {
            return;
        }
        let holds = |tab: &WinTab| tab.sections().iter().any(|(_, entries)| entries.contains(&Entry::Group(c)));
        let Some(tab) = WinTab::ALL.iter().copied().find(holds) else { return };
        let at = self.win_items(tab).iter().position(|i| i.entry == Entry::Group(c)).unwrap_or(0);
        if let Some(p) = &mut self.popups.palette {
            p.win.tab = tab;
            p.win.selected = at;
        }
    }

    pub(in crate::app) fn open_window_group(&mut self, c: char) {
        if let Some(p) = &mut self.popups.palette {
            p.mode = super::palette::PaletteMode::Leader { menu: true, group: Some(c) };
            p.win.sub_selected = 0;
        }
        self.notes.status.clear();
    }

    fn close_window_group(&mut self) {
        if let Some(p) = &mut self.popups.palette {
            p.mode = super::palette::PaletteMode::Leader { menu: true, group: None };
            // Back on the item that opened it: picked.
            p.win.picked = true;
        }
    }
}

impl App {
    /// A Ctrl+K group's commands, in their order: `None` while its letter
    /// doesn't open a group (rebound to run something).
    pub(in crate::app) fn group_commands(&self, group: char) -> Option<Vec<C>> {
        (self.keymap.leader_step(&[group]) == LeaderStep::Group).then(|| {
            let keys = self.keymap.leader_keys();
            keys.into_iter().filter(|(k, _)| k.len() == 2 && k[0] == group).map(|(_, a)| C::Action(a)).collect()
        })
    }

    /// Where `command` is in the window: its tab, and the group it's in
    /// there, if any (for the list of every command).
    pub fn command_place(&self, command: C) -> Option<(WinTab, Option<char>)> {
        // Export from the results' own key is Ctrl+K E's place.
        let command = if command == C::ExportMenu { C::Action(A::Export) } else { command };
        WinTab::ALL.iter().find_map(|tab| {
            tab.sections().iter().flat_map(|(_, entries)| entries.iter()).find_map(|entry| match *entry {
                Entry::Item(c) if c == command => Some((*tab, None)),
                Entry::Group(g) if self.group_commands(g).is_some_and(|cs| cs.contains(&command)) => {
                    Some((*tab, Some(g)))
                }
                _ => None,
            })
        })
    }
}

/// A command's name in the window: a long description up to its first
/// `: ` or ` (` (*Tabs: every open tab…* is *Tabs*). The line under the
/// list says the whole of the selected one.
fn short_label(label: &str) -> String {
    const LONG: usize = 44;
    if label.chars().count() <= LONG {
        return label.to_string();
    }
    let cut = [": ", " ("].iter().filter_map(|sep| label.find(sep)).min();
    cut.map_or(label, |at| &label[..at]).to_string()
}

/// A Ctrl+K group's name, by its letter.
pub fn group_name(letter: char) -> &'static str {
    match letter {
        't' => t!("window.group_tab"),
        'x' => t!("window.group_transaction"),
        'c' => t!("window.group_connection"),
        'p' => t!("window.group_project"),
        'e' => t!("window.group_editor"),
        'r' => t!("window.group_results"),
        's' => t!("window.group_server"),
        'y' => t!("window.group_ai"),
        _ => t!("menu.group_other"),
    }
}
