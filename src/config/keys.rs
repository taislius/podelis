//! Key bindings for the query screen, configurable in config.toml:
//!
//! ```toml
//! [keys]
//! run = "Ctrl+Enter"   # a key of your own instead of F5
//! new_tab = ["Ctrl+T", "Ctrl+N"]
//! zoom = ["Ctrl+W z", "F12"]   # or several
//! ```
//!
//! A configured action replaces all of its default keys. `Ctrl+K x` is a
//! leader key: Ctrl+K opens a menu of them, then `x` runs the action.
//! `Ctrl+W x` is a pane key: Ctrl+W, then `x`.
//! `Ctrl+K s i` is one in a group: `s` opens the group, `i` runs it.

use std::collections::HashMap;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Run,
    RunStatement,
    Explain,
    Complete,
    HistoryPrev,
    HistoryNext,
    Undo,
    Redo,
    ToggleSchema,
    OpenConnection,
    Disconnect,
    NewTab,
    CloseTab,
    NextTab,
    PrevTab,
    SaveTab,
    RenameTab,
    Library,
    Commit,
    Rollback,
    Find,
    Comment,
    Format,
    Palette,
    ConnectionInfo,
    Activity,
    ExplainAnalyze,
    InsertSnippet,
    Menu,
    Zoom,
    Heartbeat,
    ServerLoad,
    /// Check or reconnect the connection (`R` in the results).
    CheckConnection,
    Projects,
    TxMode,
    Messages,
    NextWarning,
    Ask,
    Memory,
    SelectStatement,
    SelectWord,
    ZoomStatement,
    TabList,
    ConnectionList,
    Settings,
    SaveStatement,
    AiExplain,
    /// The projects to switch to (the top bar's project list).
    ProjectList,
    /// The project's connections, for this tab (the top bar's connection).
    TabConnection,
    /// What AI agents did through `podelis mcp`.
    Agents,
    /// Run the last query again every few seconds: the intervals to pick.
    Watch,
    /// The query's rows here and on another connection, compared.
    CompareRows,
    /// The rows to a file or the clipboard: the export form (`E` in the
    /// results), from any pane.
    Export,
    /// The whole screen drawn again: after the terminal cleared it (Cmd+K
    /// on a Mac) or something else wrote over it.
    Redraw,
    /// Ctrl+W: a pane key follows (as Neovim's windows).
    Window,
    /// The next / previous pane, round.
    PaneNext,
    PanePrev,
    /// The pane in a direction: the navigator is left, the editor above
    /// the results.
    PaneLeft,
    PaneDown,
    PaneUp,
    PaneRight,
    /// The pane focused before this one.
    PaneLast,
    /// The focused pane taller / shorter (the editor's border with the
    /// results).
    PaneTaller,
    PaneShorter,
    /// The focused pane wider / narrower (the navigator's border).
    PaneWider,
    PaneNarrower,
    /// The panes' sizes as they start.
    PaneReset,
}

/// Where a bound action is allowed to act on the query screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionScope {
    /// The action does not read or change a particular pane's contents.
    AnyPane,
    /// The action reads or changes the query editor's text or cursor.
    Editor,
}

impl ActionScope {
    pub const fn allows(self, editor_focused: bool) -> bool {
        matches!(self, Self::AnyPane) || editor_focused
    }
}

impl Action {
    /// What the action does, for the command palette.
    pub fn describe(self) -> &'static str {
        match self {
            Action::Run => t!("action.run"),
            Action::RunStatement => t!("action.run_statement"),
            Action::Explain => t!("action.explain"),
            Action::Complete => t!("action.complete"),
            Action::HistoryPrev => t!("action.history_prev"),
            Action::HistoryNext => t!("action.history_next"),
            Action::Undo => t!("action.undo"),
            Action::Redo => t!("action.redo"),
            Action::ToggleSchema => t!("action.toggle_schema"),
            Action::OpenConnection => t!("action.open_connection"),
            Action::Disconnect => t!("action.disconnect"),
            Action::NewTab => t!("action.new_tab"),
            Action::CloseTab => t!("action.close_tab"),
            Action::NextTab => t!("action.next_tab"),
            Action::PrevTab => t!("action.prev_tab"),
            Action::SaveTab => t!("action.save_tab"),
            Action::RenameTab => t!("action.rename_tab"),
            Action::Library => t!("action.library"),
            Action::Commit => t!("action.commit"),
            Action::Rollback => t!("action.rollback"),
            Action::Find => t!("action.find"),
            Action::Comment => t!("action.comment"),
            Action::Format => t!("action.format"),
            Action::Palette => t!("action.palette"),
            Action::ConnectionInfo => t!("action.connection_info"),
            Action::Activity => t!("action.activity"),
            Action::ExplainAnalyze => t!("action.explain_analyze"),
            Action::InsertSnippet => t!("action.insert_snippet"),
            Action::Menu => t!("action.menu"),
            Action::Zoom => t!("action.zoom"),
            Action::Heartbeat => t!("action.heartbeat"),
            Action::ServerLoad => t!("action.server_load"),
            Action::CheckConnection => t!("action.check_connection"),
            Action::Projects => t!("action.projects"),
            Action::TxMode => t!("action.tx_mode"),
            Action::Messages => t!("action.messages"),
            Action::NextWarning => t!("action.next_warning"),
            Action::Ask => t!("action.ask"),
            Action::Memory => t!("action.memory"),
            Action::SelectStatement => t!("action.select_statement"),
            Action::SelectWord => t!("action.select_word"),
            Action::ZoomStatement => t!("action.zoom_statement"),
            Action::TabList => t!("action.tab_list"),
            Action::ConnectionList => t!("action.connection_list"),
            Action::Settings => t!("action.settings"),
            Action::SaveStatement => t!("action.save_statement"),
            Action::AiExplain => t!("action.ai_explain"),
            Action::ProjectList => t!("action.project_list"),
            Action::TabConnection => t!("action.tab_connection"),
            Action::Agents => t!("action.agents"),
            Action::Watch => t!("action.watch"),
            Action::CompareRows => t!("action.compare_rows"),
            Action::Export => t!("action.export"),
            Action::Redraw => t!("action.redraw"),
            Action::Window => t!("action.window"),
            Action::PaneNext => t!("action.pane_next"),
            Action::PanePrev => t!("action.pane_prev"),
            Action::PaneLeft => t!("action.pane_left"),
            Action::PaneDown => t!("action.pane_down"),
            Action::PaneUp => t!("action.pane_up"),
            Action::PaneRight => t!("action.pane_right"),
            Action::PaneLast => t!("action.pane_last"),
            Action::PaneTaller => t!("action.pane_taller"),
            Action::PaneShorter => t!("action.pane_shorter"),
            Action::PaneWider => t!("action.pane_wider"),
            Action::PaneNarrower => t!("action.pane_narrower"),
            Action::PaneReset => t!("action.pane_reset"),
        }
    }

    /// A few words, for the Ctrl+K menu.
    pub fn brief(self) -> &'static str {
        match self {
            Action::Explain => t!("action_brief.explain"),
            Action::ExplainAnalyze => t!("action_brief.explain_analyze"),
            Action::ToggleSchema => t!("action_brief.toggle_schema"),
            Action::OpenConnection => t!("action_brief.open_connection"),
            Action::Disconnect => t!("action_brief.disconnect"),
            Action::RenameTab => t!("action_brief.rename_tab"),
            Action::Library => t!("action_brief.library"),
            Action::Commit => t!("action_brief.commit"),
            Action::Rollback => t!("action_brief.rollback"),
            Action::Comment => t!("action_brief.comment"),
            Action::Format => t!("action_brief.format"),
            Action::ConnectionInfo => t!("action_brief.connection_info"),
            Action::Activity => t!("action_brief.activity"),
            Action::InsertSnippet => t!("action_brief.insert_snippet"),
            Action::Menu => t!("action_brief.menu"),
            Action::Zoom => t!("action_brief.zoom"),
            Action::Heartbeat => t!("action_brief.heartbeat"),
            Action::ServerLoad => t!("action_brief.server_load"),
            Action::CheckConnection => t!("action_brief.check_connection"),
            Action::Projects => t!("action_brief.projects"),
            Action::TxMode => t!("action_brief.tx_mode"),
            Action::Messages => t!("action_brief.messages"),
            Action::NextWarning => t!("action_brief.next_warning"),
            Action::Ask => t!("action_brief.ask"),
            Action::Memory => t!("action_brief.memory"),
            Action::SelectStatement => t!("action_brief.select_statement"),
            Action::SelectWord => t!("action_brief.select_word"),
            Action::ZoomStatement => t!("action_brief.zoom_statement"),
            Action::TabList => t!("action_brief.tab_list"),
            Action::ConnectionList => t!("action_brief.connection_list"),
            Action::Settings => t!("action_brief.settings"),
            Action::AiExplain => t!("action_brief.ai_explain"),
            Action::SaveStatement => t!("action_brief.save_statement"),
            Action::ProjectList => t!("action_brief.project_list"),
            Action::TabConnection => t!("action_brief.tab_connection"),
            Action::Agents => t!("action_brief.agents"),
            Action::Watch => t!("action_brief.watch"),
            Action::CompareRows => t!("action_brief.compare_rows"),
            Action::Export => t!("action_brief.export"),
            Action::Redraw => t!("action_brief.redraw"),
            Action::PaneNext => t!("action_brief.pane_next"),
            Action::PanePrev => t!("action_brief.pane_prev"),
            Action::PaneLeft => t!("action_brief.pane_left"),
            Action::PaneDown => t!("action_brief.pane_down"),
            Action::PaneUp => t!("action_brief.pane_up"),
            Action::PaneRight => t!("action_brief.pane_right"),
            Action::PaneLast => t!("action_brief.pane_last"),
            Action::PaneTaller => t!("action_brief.pane_taller"),
            Action::PaneShorter => t!("action_brief.pane_shorter"),
            Action::PaneWider => t!("action_brief.pane_wider"),
            Action::PaneNarrower => t!("action_brief.pane_narrower"),
            Action::PaneReset => t!("action_brief.pane_reset"),
            _ => self.describe(),
        }
    }

    /// Every action, in a sensible order.
    pub fn all() -> impl Iterator<Item = Action> {
        ACTIONS.iter().map(|(a, _, _)| *a)
    }

    /// The pane context in which this action may run.
    pub const fn scope(self) -> ActionScope {
        match self {
            Action::RenameTab
            | Action::Run
            | Action::RunStatement
            | Action::Explain
            | Action::ExplainAnalyze
            | Action::Complete
            | Action::HistoryPrev
            | Action::HistoryNext
            | Action::Undo
            | Action::Redo
            | Action::Find
            | Action::Comment
            | Action::Format
            | Action::InsertSnippet
            | Action::NextWarning
            | Action::SelectStatement
            | Action::SelectWord
            | Action::ZoomStatement
            | Action::SaveStatement
            | Action::AiExplain => ActionScope::Editor,
            _ => ActionScope::AnyPane,
        }
    }

    /// Tab and library actions work from every pane and over popups.
    pub fn is_tab_action(self) -> bool {
        matches!(
            self,
            Action::NewTab
                | Action::CloseTab
                | Action::NextTab
                | Action::PrevTab
                | Action::SaveTab
                | Action::RenameTab
                | Action::Library
        )
    }
}

/// Every action: its name in config.toml and default keys.
const ACTIONS: &[(Action, &str, &[&str])] = &[
    // One key each: the running ones on F5, F6, F7; the panes' on Ctrl+W
    // then a key, as Neovim's windows; the rest Ctrl+K letters, those used
    // less in a group named by its letter (`x c`: transaction, commit).
    // Those reach every terminal; the few on Alt (history, Alt+R) need a
    // Mac terminal's Option sent as Meta. A key of one's own goes in
    // config.toml's [keys].
    (Action::Run, "run", &["F5"]),
    (Action::RunStatement, "run_statement", &["F6"]),
    (Action::Explain, "explain", &["F7"]),
    (Action::Complete, "complete", &["Ctrl+Space"]),
    (Action::HistoryPrev, "history_prev", &["Alt+Up"]),
    (Action::HistoryNext, "history_next", &["Alt+Down"]),
    (Action::Undo, "undo", &["Ctrl+Z"]),
    (Action::Redo, "redo", &["Ctrl+Y"]),
    (Action::ToggleSchema, "toggle_schema", &["Ctrl+W n"]),
    (Action::OpenConnection, "open_connection", &["Ctrl+K c o"]),
    (Action::Disconnect, "disconnect", &["Ctrl+K c d"]),
    (Action::NewTab, "new_tab", &["Ctrl+T"]),
    (Action::CloseTab, "close_tab", &["Ctrl+K t c"]),
    (Action::NextTab, "next_tab", &["Ctrl+K ]"]),
    (Action::PrevTab, "prev_tab", &["Ctrl+K ["]),
    (Action::SaveTab, "save_tab", &["Ctrl+S"]),
    (Action::RenameTab, "rename_tab", &["Ctrl+K t r"]),
    (Action::Library, "library", &["Ctrl+K l"]),
    (Action::Commit, "commit", &["Ctrl+K x c"]),
    (Action::Rollback, "rollback", &["Ctrl+K x r"]),
    (Action::Find, "find", &["Ctrl+F"]),
    (Action::Comment, "comment", &["Ctrl+K e -"]),
    (Action::Format, "format", &["Ctrl+K e f"]),
    (Action::Palette, "palette", &["Ctrl+K"]),
    (Action::ConnectionInfo, "connection_info", &["Ctrl+K s i"]),
    (Action::Activity, "activity", &["Ctrl+K s s"]),
    (Action::ExplainAnalyze, "explain_analyze", &["Ctrl+K a"]),
    (Action::InsertSnippet, "insert_snippet", &["Ctrl+K e i"]),
    (Action::Menu, "menu", &["Ctrl+K m"]),
    (Action::Zoom, "zoom", &["Ctrl+W z"]),
    (Action::ZoomStatement, "zoom_statement", &["Ctrl+K e b"]),
    (Action::TabList, "tab_list", &["Ctrl+K g"]),
    (Action::ConnectionList, "connection_list", &["Ctrl+K c l"]),
    (Action::Settings, "settings", &["Ctrl+K ,"]),
    (Action::SelectStatement, "select_statement", &["Ctrl+K e v"]),
    (Action::SelectWord, "select_word", &["Alt+W"]),
    (Action::Heartbeat, "heartbeat", &["Ctrl+K s h"]),
    (Action::ServerLoad, "server_load", &["Ctrl+K s l"]),
    (Action::CheckConnection, "check_connection", &["Alt+R"]),
    (Action::Projects, "projects", &["Ctrl+K p p"]),
    (Action::TxMode, "transaction_mode", &["Ctrl+K x x"]),
    (Action::Messages, "messages", &["Ctrl+K Space"]),
    (Action::NextWarning, "next_warning", &["Ctrl+K e w"]),
    (Action::Ask, "ask", &["Ctrl+K q"]),
    (Action::AiExplain, "ai_explain", &["Ctrl+K y y"]),
    (Action::SaveStatement, "save_statement", &["Ctrl+K e s"]),
    (Action::Memory, "memory", &["Ctrl+K y k"]),
    (Action::Agents, "agents", &["Ctrl+K y a"]),
    // The top bar's lists, as a click on them opens them: Ctrl+K p p and
    // Ctrl+K c o stay the whole projects and connections screens.
    (Action::ProjectList, "project_list", &["Ctrl+K p l"]),
    (Action::TabConnection, "tab_connection", &["Ctrl+K t o"]),
    (Action::Watch, "watch", &["Ctrl+K r w"]),
    // (A schema is compared from the search: "compare the schema with …".)
    (Action::CompareRows, "compare_rows", &["Ctrl+K r c"]),
    (Action::Export, "export", &["Ctrl+K r e"]),
    // As vim, less and the shells.
    (Action::Redraw, "redraw", &["Ctrl+L"]),
    (Action::Window, "window", &["Ctrl+W"]),
    (Action::PaneNext, "pane_next", &["Ctrl+W w"]),
    (Action::PanePrev, "pane_prev", &["Ctrl+W W"]),
    (Action::PaneLeft, "pane_left", &["Ctrl+W h"]),
    (Action::PaneDown, "pane_down", &["Ctrl+W j"]),
    (Action::PaneUp, "pane_up", &["Ctrl+W k"]),
    (Action::PaneRight, "pane_right", &["Ctrl+W l"]),
    (Action::PaneLast, "pane_last", &["Ctrl+W p"]),
    (Action::PaneTaller, "pane_taller", &["Ctrl+W +"]),
    (Action::PaneShorter, "pane_shorter", &["Ctrl+W -"]),
    (Action::PaneWider, "pane_wider", &["Ctrl+W >"]),
    (Action::PaneNarrower, "pane_narrower", &["Ctrl+W <"]),
    (Action::PaneReset, "pane_reset", &["Ctrl+W ="]),
];

/// One key or several, as written in config.toml.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum KeySpec {
    One(String),
    Many(Vec<String>),
}

type Binding = (KeyCode, KeyModifiers);

/// What the letters typed so far after Ctrl+K mean.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeaderStep {
    Run(Action),
    /// A group: another letter comes.
    Group,
    Nothing,
}

#[derive(Clone, Debug)]
pub struct KeyMap {
    bindings: Vec<(Binding, Action)>,
    /// Letters after Ctrl+K: one, or a group's and one.
    leader: Vec<(Vec<char>, Action)>,
    /// The key after Ctrl+W (case counts: `w` next, `W` previous).
    window: Vec<(char, Action)>,
    labels: HashMap<Action, String>,
}

impl Default for KeyMap {
    fn default() -> Self {
        KeyMap::new(&HashMap::new()).0
    }
}

impl KeyMap {
    /// The defaults with `overrides` applied, and warnings about anything
    /// that couldn't be used.
    pub fn new(overrides: &HashMap<String, KeySpec>) -> (Self, Vec<String>) {
        let mut warnings = Vec::new();
        let mut names: Vec<&String> = overrides.keys().collect();
        names.sort();
        for name in names {
            if !ACTIONS.iter().any(|(_, n, _)| n == name) {
                let known: Vec<&str> = ACTIONS.iter().map(|(_, n, _)| *n).collect();
                warnings.push(format!("[keys]: unknown action '{name}' (known: {})", known.join(", ")));
            }
        }
        let mut map = KeyMap { bindings: Vec::new(), leader: Vec::new(), window: Vec::new(), labels: HashMap::new() };
        let specs_of = |name: &str, defaults: &[&str]| -> Vec<String> {
            match overrides.get(name) {
                Some(KeySpec::One(s)) => vec![s.clone()],
                Some(KeySpec::Many(v)) => v.clone(),
                None => defaults.iter().map(|s| (*s).to_string()).collect(),
            }
        };
        // Leader letters are shown after the palette's first key.
        let leader_key = ACTIONS
            .iter()
            .find(|(a, _, _)| *a == Action::Palette)
            .and_then(|(_, name, defaults)| specs_of(name, defaults).into_iter().find(|s| leader_spec(s).is_none()))
            .map_or_else(|| "Ctrl+K".to_string(), |s| shown_name(&s));
        // Pane keys are shown after the window key.
        let window_key = ACTIONS
            .iter()
            .find(|(a, _, _)| *a == Action::Window)
            .and_then(|(_, name, defaults)| specs_of(name, defaults).into_iter().find(|s| window_spec(s).is_none()))
            .map_or_else(|| "Ctrl+W".to_string(), |s| shown_name(&s));
        for &(action, name, defaults) in ACTIONS {
            let specs = specs_of(name, defaults);
            let mut labels = Vec::new();
            for spec in specs {
                // `~`: a default bound but not shown (a key not every
                // terminal sends: a hint mustn't promise it).
                let (shown, spec) = match spec.strip_prefix('~') {
                    Some(rest) => (false, rest.to_string()),
                    None => (true, spec),
                };
                if let Some(rest) = leader_spec(&spec) {
                    match rest {
                        Ok(letters) => {
                            let said: Vec<String> = letters.iter().map(char::to_string).collect();
                            labels.push(format!("{leader_key} {}", said.join(" ")));
                            map.leader.push((letters, action));
                        }
                        Err(e) => warnings.push(format!("[keys] {name}: {e}")),
                    }
                    continue;
                }
                if let Some(key) = window_spec(&spec) {
                    match key {
                        Ok(c) => {
                            labels.push(format!("{window_key} {c}"));
                            map.window.push((c, action));
                        }
                        Err(e) => warnings.push(format!("[keys] {name}: {e}")),
                    }
                    continue;
                }
                match parse_key(&spec) {
                    Ok(binding) => {
                        map.bindings.push((binding, action));
                        if shown {
                            labels.push(shown_name(&spec));
                        }
                    }
                    Err(e) => warnings.push(format!("[keys] {name}: {e}")),
                }
            }
            map.labels.insert(action, labels.join(" · "));
        }
        // Configured keys come first, so they win over a default elsewhere.
        let configured = |action: &Action| {
            let name = ACTIONS.iter().find(|(a, _, _)| a == action).map_or("", |(_, n, _)| *n);
            !overrides.contains_key(name)
        };
        map.bindings.sort_by_key(|(_, action)| configured(action));
        map.leader.sort_by_key(|(_, action)| configured(action));
        map.window.sort_by_key(|(_, action)| configured(action));
        // A letter that runs something can't open a group as well: it runs.
        for (letters, action) in &map.leader {
            let shadowed = letters.len() == 1 && map.leader.iter().any(|(l, _)| l.len() > 1 && l[0] == letters[0]);
            if shadowed {
                let name = ACTIONS.iter().find(|(a, _, _)| a == action).map_or("", |(_, n, _)| *n);
                warnings
                    .push(format!("[keys] {name}: '{}' opens a group too; the group's keys won't work", letters[0]));
            }
        }
        // A key of Ctrl+K's or Ctrl+W's given to something else takes every
        // key after it away (as an old `close_tab = "Ctrl+W"` would).
        for (binding, prefix) in &map.bindings {
            if !matches!(prefix, Action::Palette | Action::Window) {
                continue;
            }
            if let Some((_, other)) = map.bindings.iter().find(|(b, _)| b == binding)
                && other != prefix
            {
                let name = ACTIONS.iter().find(|(a, _, _)| a == other).map_or("", |(_, n, _)| *n);
                let after = if *prefix == Action::Window { &window_key } else { &leader_key };
                warnings.push(format!("[keys] {name}: '{after}' is taken from the keys after it; they won't work"));
            }
        }
        (map, warnings)
    }

    /// What `letters` after Ctrl+K mean. A letter that runs something wins
    /// over a group of the same letter (`KeyMap::new` warns about those).
    pub fn leader_step(&self, letters: &[char]) -> LeaderStep {
        if let Some((_, action)) = self.leader.iter().find(|(l, _)| l == letters) {
            return LeaderStep::Run(*action);
        }
        if self.leader.iter().any(|(l, _)| l.starts_with(letters)) {
            return LeaderStep::Group;
        }
        LeaderStep::Nothing
    }

    /// The action of `c` after Ctrl+W.
    pub fn window_action(&self, c: char) -> Option<Action> {
        self.window.iter().find(|(k, _)| *k == c).map(|(_, a)| *a)
    }

    /// The keys after Ctrl+W, in the order of the actions, each once.
    pub fn window_keys(&self) -> Vec<(char, Action)> {
        let mut keys: Vec<(char, Action)> = Vec::new();
        for action in Action::all() {
            for (c, a) in &self.window {
                if *a == action && !keys.iter().any(|(k, _)| k == c) {
                    keys.push((*c, *a));
                }
            }
        }
        keys
    }

    /// The action of `c` after Ctrl+K.
    #[cfg(test)]
    pub fn leader(&self, c: char) -> Option<Action> {
        match self.leader_step(&[c]) {
            LeaderStep::Run(action) => Some(action),
            LeaderStep::Group | LeaderStep::Nothing => None,
        }
    }

    /// The letters after Ctrl+K, in the order of the actions, each once.
    pub fn leader_keys(&self) -> Vec<(Vec<char>, Action)> {
        let mut keys: Vec<(Vec<char>, Action)> = Vec::new();
        for action in Action::all() {
            for (letters, a) in &self.leader {
                if *a == action && !keys.iter().any(|(k, _)| k == letters) {
                    keys.push((letters.clone(), *a));
                }
            }
        }
        keys
    }

    pub fn action(&self, key: KeyEvent) -> Option<Action> {
        let (code, mods) = normalize(key.code, key.modifiers);
        self.bindings.iter().find(|((c, m), _)| *c == code && *m == mods).map(|(_, a)| *a)
    }

    /// The keys for `action`, for help and hints ("Ctrl+K l").
    pub fn label(&self, action: Action) -> &str {
        self.labels.get(&action).map_or("", String::as_str)
    }

    /// The first key for `action`, as it's written.
    pub fn first_label(&self, action: Action) -> &str {
        self.label(action).split(" · ").next().unwrap_or_default()
    }

    /// The first key for `action`, short ("^P" for Ctrl+P).
    pub fn short_label(&self, action: Action) -> String {
        let first = self.first_label(action);
        first.strip_prefix("Ctrl+").map_or_else(|| first.to_string(), |rest| format!("^{rest}"))
    }
}

/// A key as the keyboard here names it: on macOS Alt is Option, `⌥`,
/// a space after it, as it's hard to read right against the key
/// (`Alt+Up` is `⌥ Up`). Not in tests, whose screens are the same
/// everywhere.
pub fn shown_name(spec: &str) -> String {
    if cfg!(target_os = "macos") && !cfg!(test) { mac_name(spec) } else { spec.to_string() }
}

/// A key as a Mac keyboard names it: Alt is Option, `⌥`.
fn mac_name(spec: &str) -> String {
    spec.replace("Alt+", "⌥ ")
}

/// Letters compare case-insensitively, and Shift only counts for keys
/// that aren't characters (`Shift+Tab` is its own key anyway).
fn normalize(code: KeyCode, mods: KeyModifiers) -> Binding {
    let mods = mods & (KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SHIFT);
    match code {
        KeyCode::Char(c) => (KeyCode::Char(c.to_ascii_lowercase()), mods - KeyModifiers::SHIFT),
        _ => (code, mods),
    }
}

/// For `Ctrl+K x` (or `Leader x`): the letter, or why it can't be one.
fn leader_spec(spec: &str) -> Option<Result<Vec<char>, String>> {
    let (prefix, rest) = spec.trim().split_once(' ')?;
    if !prefix.eq_ignore_ascii_case("ctrl+k") && !prefix.eq_ignore_ascii_case("leader") {
        return None;
    }
    let letter = |part: &str| {
        if part.eq_ignore_ascii_case("space") {
            return Some(' ');
        }
        let mut chars = part.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) if !c.is_ascii_digit() && c != '?' && c != '/' => Some(c),
            _ => None,
        }
    };
    let letters: Option<Vec<char>> = rest.split_whitespace().map(letter).collect();
    // A group's `m` and `?` keep their meaning: its menu's, every key's.
    Some(match letters {
        Some(letters) if letters.len() == 1 || (letters.len() == 2 && letters[1] != 'm') => Ok(letters),
        _ => Err(format!(
            "'{spec}': after Ctrl+K use one character, or a group's and one (not a digit, ? or /; m in no group)"
        )),
    })
}

/// For `Ctrl+W x` (or `Window x`): the key, or why it can't be one.
fn window_spec(spec: &str) -> Option<Result<char, String>> {
    let (prefix, rest) = spec.trim().split_once(' ')?;
    if !prefix.eq_ignore_ascii_case("ctrl+w") && !prefix.eq_ignore_ascii_case("window") {
        return None;
    }
    let mut chars = rest.trim().chars();
    Some(match (chars.next(), chars.next()) {
        (Some(c), None) if c != '?' && !c.is_whitespace() => Ok(c),
        _ => Err(format!("'{spec}': after Ctrl+W use one character (not ?)")),
    })
}

/// Parses "Ctrl+Shift+PageUp", "Alt+Enter", "F5", "Ctrl+Space", "g".
pub fn parse_key(spec: &str) -> Result<Binding, String> {
    let parts: Vec<&str> = spec.split('+').map(str::trim).collect();
    let (key, modifiers) = match parts.split_last() {
        // "Ctrl++" means Ctrl and the plus key.
        Some((&"", rest)) if spec.ends_with("++") => ("+", &rest[..rest.len() - 1]),
        Some((key, rest)) => (*key, rest),
        None => return Err("empty key".into()),
    };
    let mut mods = KeyModifiers::NONE;
    for m in modifiers {
        mods |= match m.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => KeyModifiers::CONTROL,
            "alt" | "option" | "meta" => KeyModifiers::ALT,
            "shift" => KeyModifiers::SHIFT,
            _ => return Err(format!("unknown modifier '{m}' in '{spec}' (use Ctrl, Alt, Shift)")),
        };
    }
    let lower = key.to_ascii_lowercase();
    let code = match lower.as_str() {
        "enter" | "return" => KeyCode::Enter,
        "esc" | "escape" => KeyCode::Esc,
        "tab" => KeyCode::Tab,
        "backtab" => KeyCode::BackTab,
        "space" => KeyCode::Char(' '),
        "backspace" => KeyCode::Backspace,
        "delete" | "del" => KeyCode::Delete,
        "insert" | "ins" => KeyCode::Insert,
        "home" => KeyCode::Home,
        "end" => KeyCode::End,
        "pageup" | "pgup" => KeyCode::PageUp,
        "pagedown" | "pgdn" => KeyCode::PageDown,
        "up" => KeyCode::Up,
        "down" => KeyCode::Down,
        "left" => KeyCode::Left,
        "right" => KeyCode::Right,
        f if f.len() > 1 && f.starts_with('f') && f[1..].parse::<u8>().is_ok_and(|n| (1..=24).contains(&n)) => {
            KeyCode::F(f[1..].parse().unwrap_or(1))
        }
        _ => {
            let mut chars = key.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => KeyCode::Char(c),
                _ => return Err(format!("unknown key '{key}' in '{spec}'")),
            }
        }
    };
    if mods.is_empty() && matches!(code, KeyCode::Char(_)) {
        return Err(format!("'{spec}' would stop you typing it; add Ctrl or Alt"));
    }
    Ok(normalize(code, mods))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(code: KeyCode, mods: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, mods)
    }

    #[test]
    fn parses_key_specs() {
        assert_eq!(parse_key("F5"), Ok((KeyCode::F(5), KeyModifiers::NONE)));
        assert_eq!(parse_key("ctrl+enter"), Ok((KeyCode::Enter, KeyModifiers::CONTROL)));
        assert_eq!(parse_key("Ctrl+Shift+PageUp"), Ok((KeyCode::PageUp, KeyModifiers::CONTROL | KeyModifiers::SHIFT)));
        assert_eq!(parse_key("Alt+X"), Ok((KeyCode::Char('x'), KeyModifiers::ALT)));
        assert_eq!(parse_key("Ctrl++"), Ok((KeyCode::Char('+'), KeyModifiers::CONTROL)));
        assert!(parse_key("x").unwrap_err().contains("add Ctrl"));
        assert!(parse_key("Hyper+X").unwrap_err().contains("unknown modifier"));
        assert!(parse_key("Ctrl+Foo").unwrap_err().contains("unknown key"));
        assert!(parse_key("F99").is_err());
    }

    /// One key each by default; a key set with `~` in config.toml is bound
    /// but not shown, so no hint promises it (one not every terminal sends).
    #[test]
    fn one_key_each_and_unshown_ones() {
        let map = KeyMap::default();
        for action in Action::all() {
            assert!(!map.label(action).contains(" · "), "{action:?}: {}", map.label(action));
        }
        let overrides =
            HashMap::from([("comment".to_string(), KeySpec::Many(vec!["Ctrl+K -".into(), "~Ctrl+/".into()]))]);
        let (map, _) = KeyMap::new(&overrides);
        let ctrl = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
        assert_eq!(map.action(ctrl('/')), Some(Action::Comment));
        assert_eq!(map.label(Action::Comment), "Ctrl+K -");
    }

    #[test]
    fn defaults_and_overrides() {
        let map = KeyMap::default();
        assert_eq!(map.action(event(KeyCode::F(5), KeyModifiers::NONE)), Some(Action::Run));
        assert_eq!(
            map.action(event(KeyCode::Char('T'), KeyModifiers::CONTROL | KeyModifiers::SHIFT)),
            Some(Action::NewTab)
        );
        assert_eq!(map.short_label(Action::SaveTab), "^S");
        assert_eq!(map.action(event(KeyCode::Up, KeyModifiers::ALT)), Some(Action::HistoryPrev));
        assert_eq!(map.action(event(KeyCode::Down, KeyModifiers::ALT)), Some(Action::HistoryNext));

        let overrides = HashMap::from([
            ("run".to_string(), KeySpec::One("F9".into())),
            ("new_tab".to_string(), KeySpec::Many(vec!["Ctrl+T".into(), "Ctrl+Z".into()])),
            ("frobnicate".to_string(), KeySpec::One("F1".into())),
            ("explain".to_string(), KeySpec::One("q".into())),
        ]);
        let (map, warnings) = KeyMap::new(&overrides);
        assert_eq!(map.action(event(KeyCode::F(9), KeyModifiers::NONE)), Some(Action::Run));
        assert_eq!(map.action(event(KeyCode::F(5), KeyModifiers::NONE)), None);
        // Ctrl+Z is now new_tab, taking precedence over undo's default.
        assert_eq!(map.action(event(KeyCode::Char('z'), KeyModifiers::CONTROL)), Some(Action::NewTab));
        assert_eq!(map.label(Action::NewTab), "Ctrl+T · Ctrl+Z");
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings[0].contains("frobnicate") && warnings[1].contains("explain"));
    }

    /// On a Mac Alt is ⌥, wherever it is in what's shown; Ctrl stays.
    #[test]
    fn a_mac_names_alt_option() {
        assert_eq!(mac_name("Alt+Up"), "⌥ Up");
        assert_eq!(mac_name("Alt+R · Ctrl+K z"), "⌥ R · Ctrl+K z");
        assert_eq!(mac_name("Ctrl+Enter"), "Ctrl+Enter");
        assert_eq!(shown_name("Alt+R"), "Alt+R", "tests show the same everywhere");
    }

    #[test]
    fn leader_keys_and_their_overrides() {
        let map = KeyMap::default();
        assert_eq!(map.leader_step(&['x', 'x']), LeaderStep::Run(Action::TxMode));
        assert_eq!(map.leader(' '), Some(Action::Messages));
        for spec in ["Ctrl+K Space", "ctrl+k space", "Leader SPACE"] {
            assert_eq!(leader_spec(spec), Some(Ok(vec![' '])), "{spec}");
        }
        assert_eq!(leader_spec("Ctrl+K y space"), Some(Ok(vec!['y', ' '])));
        assert_eq!(map.label(Action::Library), "Ctrl+K l");
        assert_eq!(map.short_label(Action::Library), "^K l");
        assert_eq!(map.short_label(Action::Explain), "F7");

        let overrides = HashMap::from([
            ("zoom".to_string(), KeySpec::Many(vec!["Leader Z".into(), "F12".into()])),
            ("format".to_string(), KeySpec::One("Ctrl+K 5".into())),
        ]);
        let (map, warnings) = KeyMap::new(&overrides);
        assert_eq!((map.leader('Z'), map.leader('z')), (Some(Action::Zoom), None));
        assert_eq!(map.label(Action::Zoom), "Ctrl+K Z · F12");
        assert!(warnings.len() == 1 && warnings[0].contains("one character"), "{warnings:?}");

        // Rebinding the palette renames the leader in every label.
        let overrides = HashMap::from([("palette".to_string(), KeySpec::One("Ctrl+B".into()))]);
        let map = KeyMap::new(&overrides).0;
        assert_eq!(map.label(Action::Library), "Ctrl+B l");
    }

    #[test]
    fn pane_keys_come_after_ctrl_w() {
        let map = KeyMap::default();
        assert_eq!(map.action(event(KeyCode::Char('w'), KeyModifiers::CONTROL)), Some(Action::Window));
        assert_eq!(map.window_action('w'), Some(Action::PaneNext));
        assert_eq!(map.window_action('W'), Some(Action::PanePrev), "case counts");
        assert_eq!(map.window_action('z'), Some(Action::Zoom));
        assert_eq!(map.window_action('+'), Some(Action::PaneTaller));
        assert_eq!(map.window_action('x'), None);
        assert_eq!(map.label(Action::Zoom), "Ctrl+W z");
        assert_eq!(map.short_label(Action::Zoom), "^W z");
        // Not the tab's any more.
        assert_eq!(map.label(Action::CloseTab), "Ctrl+K t c");

        // Rebinding: a pane key of one's own, and the prefix renamed in
        // every label.
        let overrides = HashMap::from([
            ("zoom".to_string(), KeySpec::One("Window o".into())),
            ("window".to_string(), KeySpec::One("Ctrl+G".into())),
            ("pane_reset".to_string(), KeySpec::One("Ctrl+W ab".into())),
        ]);
        let (map, warnings) = KeyMap::new(&overrides);
        assert_eq!(map.window_action('o'), Some(Action::Zoom));
        assert_eq!(map.label(Action::Zoom), "Ctrl+G o");
        assert_eq!(map.action(event(KeyCode::Char('g'), KeyModifiers::CONTROL)), Some(Action::Window));
        assert!(warnings.len() == 1 && warnings[0].contains("after Ctrl+W"), "{warnings:?}");

        // An old `close_tab = "Ctrl+W"` takes the pane keys' prefix: it
        // closes the tab, and says the pane keys are gone.
        let overrides = HashMap::from([("close_tab".to_string(), KeySpec::One("Ctrl+W".into()))]);
        let (map, warnings) = KeyMap::new(&overrides);
        assert_eq!(map.action(event(KeyCode::Char('w'), KeyModifiers::CONTROL)), Some(Action::CloseTab));
        assert!(
            warnings.len() == 1 && warnings[0].contains("close_tab") && warnings[0].contains("'Ctrl+W'"),
            "{warnings:?}"
        );
        // So does Ctrl+K given away; the defaults warn of nothing.
        let overrides = HashMap::from([("format".to_string(), KeySpec::One("Ctrl+K".into()))]);
        let (_, warnings) = KeyMap::new(&overrides);
        assert!(warnings.len() == 1 && warnings[0].contains("'Ctrl+K'"), "{warnings:?}");
        assert!(KeyMap::new(&HashMap::new()).1.is_empty());
    }

    #[test]
    fn a_letter_opens_a_group_and_the_next_runs_in_it() {
        let map = KeyMap::default();
        assert_eq!(map.leader_step(&['s']), LeaderStep::Group);
        assert_eq!(map.leader_step(&['s', 's']), LeaderStep::Run(Action::Activity));
        assert_eq!(map.leader_step(&['s', 'z']), LeaderStep::Nothing);
        assert_eq!(map.leader_step(&['q']), LeaderStep::Run(Action::Ask));
        assert_eq!(map.leader_step(&['y', 'q']), LeaderStep::Nothing, "one key: Ctrl+K q");
        assert_eq!(map.leader_step(&['y', 'y']), LeaderStep::Run(Action::AiExplain));
        assert_eq!(map.leader_step(&['y', 'k']), LeaderStep::Run(Action::Memory));
        // The letters given up are free again: typing them searches.
        for c in ['u', 'h', 'k'] {
            assert_eq!(map.leader_step(&[c]), LeaderStep::Nothing);
        }
        assert_eq!(map.label(Action::ConnectionInfo), "Ctrl+K s i");
        // Groups named by their first letter; no capitals.
        assert_eq!(map.leader_step(&['x', 'c']), LeaderStep::Run(Action::Commit));
        assert_eq!(map.leader_step(&['r', 'c']), LeaderStep::Run(Action::CompareRows));
        assert_eq!(map.leader_step(&['t', 'c']), LeaderStep::Run(Action::CloseTab));
        assert_eq!(map.leader_step(&['c', 'o']), LeaderStep::Run(Action::OpenConnection));
        assert_eq!(map.leader_step(&['e', 'f']), LeaderStep::Run(Action::Format));
        assert_eq!(map.leader_step(&['p', 'p']), LeaderStep::Run(Action::Projects));
        for c in ['t', 'x', 'c', 'p', 'e', 'r'] {
            assert_eq!(map.leader_step(&[c]), LeaderStep::Group, "{c}");
        }
        assert!(map.leader_keys().iter().all(|(k, _)| k.iter().all(|c| !c.is_ascii_uppercase())));

        // A user's own: into a group of their own, or the old flat letter.
        let overrides = HashMap::from([
            ("format".to_string(), KeySpec::One("Ctrl+K w f".into())),
            ("connection_info".to_string(), KeySpec::One("Ctrl+K u".into())),
            ("next_warning".to_string(), KeySpec::One("Ctrl+K u".into())),
        ]);
        let (map, warnings) = KeyMap::new(&overrides);
        assert_eq!(map.leader_step(&['w', 'f']), LeaderStep::Run(Action::Format));
        assert!(matches!(map.leader_step(&['u']), LeaderStep::Run(_)));
        assert!(warnings.is_empty(), "{warnings:?}");

        // A letter that also opens a group runs, and says what it hides.
        let overrides = HashMap::from([("zoom".to_string(), KeySpec::One("Ctrl+K s".into()))]);
        let (map, warnings) = KeyMap::new(&overrides);
        assert_eq!(map.leader_step(&['s']), LeaderStep::Run(Action::Zoom));
        assert!(warnings.len() == 1 && warnings[0].contains("opens a group"), "{warnings:?}");

        // No group's `m`, no deeper than one.
        for spec in ["Ctrl+K s m", "Ctrl+K a b c", "Ctrl+K s ?"] {
            let overrides = HashMap::from([("zoom".to_string(), KeySpec::One(spec.into()))]);
            assert_eq!(KeyMap::new(&overrides).1.len(), 1, "{spec}");
        }
    }
}
