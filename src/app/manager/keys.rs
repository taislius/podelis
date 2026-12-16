//! The projects and connections screens' keys (see `key_table`): each
//! screen's handler looks a key up here, and its footer and help name the
//! keys from here. Moving in the list is `list::step`'s.

use crossterm::event::KeyCode;

pub use crate::app::key_table::{Table, all_keys, first_key, lookup};

/// What a key does on the projects screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectsKey {
    /// The selected project (the open one: its connections).
    Open,
    New,
    Rename,
    Delete,
    /// Round to the next pane: the selected project's connections,
    /// opening it first.
    NextPane,
    /// Round to the previous pane (the settings).
    PrevPane,
    Back,
}

/// What a key does on the connections screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionsKey {
    /// The selected connection becomes this tab's ("+ New" makes one).
    Connect,
    NewTab,
    /// Into the settings pane, to change them.
    Edit,
    New,
    Move,
    Delete,
    Containers,
    Projects,
    Back,
}

pub const PROJECTS_KEYS: Table<ProjectsKey> = &[
    (KeyCode::Enter, ProjectsKey::Open),
    (KeyCode::Char('n'), ProjectsKey::New),
    (KeyCode::Char('r'), ProjectsKey::Rename),
    (KeyCode::Char('d'), ProjectsKey::Delete),
    (KeyCode::Tab, ProjectsKey::NextPane),
    (KeyCode::BackTab, ProjectsKey::PrevPane),
    (KeyCode::Esc, ProjectsKey::Back),
];

pub const CONNECTIONS_KEYS: Table<ConnectionsKey> = &[
    (KeyCode::Enter, ConnectionsKey::Connect),
    (KeyCode::Char('t'), ConnectionsKey::NewTab),
    (KeyCode::Tab, ConnectionsKey::Edit),
    (KeyCode::Char('n'), ConnectionsKey::New),
    (KeyCode::Char('m'), ConnectionsKey::Move),
    (KeyCode::Char('d'), ConnectionsKey::Delete),
    (KeyCode::Char('c'), ConnectionsKey::Containers),
    (KeyCode::BackTab, ConnectionsKey::Projects),
    (KeyCode::Esc, ConnectionsKey::Back),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::key_table::tests::no_key_twice;
    use crossterm::event::{KeyEvent, KeyModifiers};

    #[test]
    fn each_key_does_one_thing() {
        no_key_twice(PROJECTS_KEYS);
        no_key_twice(CONNECTIONS_KEYS);
    }

    #[test]
    fn a_key_with_ctrl_or_alt_isnt_the_letter() {
        let d = |m| KeyEvent::new(KeyCode::Char('d'), m);
        assert_eq!(lookup(PROJECTS_KEYS, d(KeyModifiers::NONE)), Some(ProjectsKey::Delete));
        assert_eq!(lookup(PROJECTS_KEYS, d(KeyModifiers::CONTROL)), None);
        assert_eq!(lookup(PROJECTS_KEYS, d(KeyModifiers::ALT)), None);
    }

    #[test]
    fn the_hints_name_the_tables_keys() {
        assert_eq!(first_key(CONNECTIONS_KEYS, ConnectionsKey::Edit), "Tab");
        assert_eq!(all_keys(CONNECTIONS_KEYS, &[ConnectionsKey::Edit]), "Tab", "one key each");
        assert_eq!(all_keys(PROJECTS_KEYS, &[ProjectsKey::New, ProjectsKey::Rename, ProjectsKey::Delete]), "n · r · d");
        // The written hints say the same keys, and none given up (→, e, ←).
        let says = |text: &str, keys: &[String]| {
            assert!(keys.iter().all(|k| text.contains(k.as_str())), "{text} without {keys:?}");
            assert!(!text.contains('→') && !text.contains('←') && !text.contains(" e "), "{text}");
        };
        let connections = |c| first_key(CONNECTIONS_KEYS, c);
        let projects = |p| first_key(PROJECTS_KEYS, p);
        says(t!("manager.connects_edits"), &[connections(ConnectionsKey::Connect), connections(ConnectionsKey::Edit)]);
        says(&t!("manager.opens", name = "x"), &[projects(ProjectsKey::Open)]);
        says(
            t!("connections.need_other_project"),
            &[connections(ConnectionsKey::Projects), projects(ProjectsKey::New)],
        );
    }
}
