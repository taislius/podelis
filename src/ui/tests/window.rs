//! Ctrl+K's window: its tabs, what each holds, its keys.

use super::*;
use crate::app::commands::Command;
use crate::app::query_screen::palette::Palette;
use crate::app::query_screen::window::{Entry, WinTab};
use crate::config::keys::Action;

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn tab(app: &App) -> WinTab {
    app.popups.palette.as_ref().expect("the window").win.tab
}

#[test]
fn f10_opens_the_window_on_the_focused_panes_tab() {
    let (mut app, _dir) = query_app();
    for (focus, want) in
        [(Focus::Editor, WinTab::Query), (Focus::Results, WinTab::Results), (Focus::Schema, WinTab::Schema)]
    {
        app.focus = focus;
        app.handle_key(key(KeyCode::F(10)));
        assert!(app.popups.palette.as_ref().is_some_and(Palette::menu_shown), "{focus:?}");
        assert_eq!(tab(&app), want, "{focus:?}");
        assert!(app.popups.menu.is_none(), "no floating menu by a key");
        app.handle_key(key(KeyCode::Esc));
        assert!(app.popups.palette.is_none());
    }
}

#[test]
fn the_query_tab() {
    let (mut app, _dir) = query_app();
    app.focus = Focus::Editor;
    app.handle_key(key(KeyCode::F(10)));
    assert_snapshot!(render(&mut app, 100, 40));
}

#[test]
fn every_tab_at_80_by_24() {
    let (mut app, _dir) = query_app();
    app.focus = Focus::Editor;
    app.handle_key(key(KeyCode::F(10)));
    let mut screens = Vec::new();
    for _ in WinTab::ALL {
        screens.push(format!("{:?}\n{}", tab(&app), render(&mut app, 80, 24)));
        app.handle_key(key(KeyCode::Tab));
    }
    assert_eq!(tab(&app), WinTab::Query, "round");
    assert_snapshot!(screens.join("\n"));
}

#[test]
fn arrows_move_and_change_tabs_enter_runs() {
    let (mut app, _dir) = query_app();
    app.focus = Focus::Editor;
    app.handle_key(key(KeyCode::F(10)));
    app.handle_key(key(KeyCode::Right));
    assert_eq!(tab(&app), WinTab::Edit);
    app.handle_key(key(KeyCode::Left));
    app.handle_key(key(KeyCode::Left));
    assert_eq!(tab(&app), WinTab::Keys);
    app.handle_key(key(KeyCode::Right));
    assert_eq!(tab(&app), WinTab::Query);
    // To Format, by the arrows, and Enter: it runs and its key is said.
    let at = app.win_items(WinTab::Query).iter().position(|i| i.entry == Entry::Item(Command::Action(Action::Format)));
    for _ in 0..at.unwrap() {
        app.handle_key(key(KeyCode::Down));
    }
    app.handle_key(key(KeyCode::Enter));
    assert!(app.popups.palette.is_none());
    assert!(app.ran_lately(Command::Action(Action::Format)));
    // Next time it's over the groups, run lately.
    app.handle_key(key(KeyCode::F(10)));
    let first = app.win_items(WinTab::Query).first().map(|i| i.entry);
    assert_eq!(first, Some(Entry::Item(Command::Action(Action::Format))));
}

#[test]
fn a_letter_in_the_window_is_its_ctrl_k_letter() {
    let (mut app, _dir) = query_app();
    app.focus = Focus::Results;
    app.handle_key(key(KeyCode::F(10)));
    assert_eq!(tab(&app), WinTab::Results);
    // `n`: the navigator, as Ctrl+K n, not a results' key.
    let shown = app.panes.schema_visible;
    app.handle_key(key(KeyCode::Char('n')));
    assert!(app.popups.palette.is_none());
    assert_ne!(app.panes.schema_visible, shown);
}

#[test]
fn a_group_opens_by_its_letter_or_arrow_and_shows_beside() {
    let (mut app, _dir) = query_app();
    app.focus = Focus::Editor;
    app.handle_key(key(KeyCode::F(10)));
    let at = app.win_items(WinTab::Query).iter().position(|i| i.entry == Entry::Group('y')).unwrap();
    for _ in 0..at {
        app.handle_key(key(KeyCode::Down));
    }
    app.handle_key(key(KeyCode::Right));
    assert_eq!(app.popups.palette.as_ref().and_then(Palette::group), Some('y'));
    assert_eq!(tab(&app), WinTab::Query, "the tab stays");
    let screen = render(&mut app, 100, 40);
    assert!(screen.contains(t!("window.group_ai")), "{screen}");
    assert_snapshot!(screen);
    app.handle_key(key(KeyCode::Left));
    assert_eq!(app.popups.palette.as_ref().and_then(Palette::group), None);
    // Its letter opens it too.
    app.handle_key(key(KeyCode::Char('s')));
    assert_eq!(app.popups.palette.as_ref().and_then(Palette::group), Some('s'));
}

#[test]
fn a_dimmed_item_says_why_and_stays() {
    let (mut app, _dir) = query_app();
    app.focus = Focus::Editor;
    app.handle_key(key(KeyCode::F(10)));
    let items = app.win_items(WinTab::Query);
    let commit = items.iter().position(|i| i.entry == Entry::Item(Command::Action(Action::Commit))).unwrap();
    assert!(items[commit].dimmed, "no transaction open");
    for _ in 0..commit {
        app.handle_key(key(KeyCode::Down));
    }
    let screen = render(&mut app, 100, 40);
    assert!(screen.contains(&items[commit].hint), "why, on its bottom line: {screen}");
    app.handle_key(key(KeyCode::Enter));
    assert!(app.popups.palette.is_some(), "the window stays");
}

#[test]
fn every_command_with_a_key_is_in_a_tab() {
    let (app, _dir) = query_app();
    let mut shown: Vec<Command> = Vec::new();
    for tab in WinTab::ALL {
        for item in app.win_items(tab) {
            match item.entry {
                Entry::Item(c) => shown.push(c),
                Entry::Group(g) => shown.extend(app.group_items(g).iter().filter_map(|i| match i.entry {
                    Entry::Item(c) => Some(c),
                    Entry::Group(_) => None,
                })),
            }
        }
    }
    for action in Action::all().filter(|a| !matches!(a, Action::Palette | Action::Menu)) {
        assert!(shown.contains(&Command::Action(action)), "{action:?} in no tab");
    }
    // Each in one place (a group's are only in their group).
    for c in &shown {
        assert_eq!(shown.iter().filter(|x| *x == c).count(), 1, "{c:?} twice");
    }
}

#[test]
fn a_rebound_letter_shows_on_its_item() {
    let (mut app, _dir) = query_app();
    let mut overrides = std::collections::HashMap::new();
    overrides.insert("format".to_string(), crate::config::keys::KeySpec::One("Ctrl+K u".to_string()));
    app.keymap = crate::config::keys::KeyMap::new(&overrides).0;
    let items = app.win_items(WinTab::Query);
    let format = items.iter().find(|i| i.entry == Entry::Item(Command::Action(Action::Format))).unwrap();
    assert_eq!(format.letter, "u");
    assert_eq!(format.keys, "", "no other key left");
}

/// Opened by a key, the window is in one place whatever the pane: never
/// under a cursor or a row.
#[test]
fn the_window_opens_in_one_place() {
    let (mut app, _dir) = query_app();
    let mut tops = Vec::new();
    for focus in [Focus::Editor, Focus::Results, Focus::Schema] {
        app.focus = focus;
        app.handle_key(key(KeyCode::F(10)));
        let screen = render(&mut app, 100, 40);
        let top = screen.lines().position(|l| l.contains("┌ CTRL+K")).expect("drawn");
        let left = screen.lines().nth(top).and_then(|l| l.find("┌ CTRL+K"));
        tops.push((top, left));
        app.handle_key(key(KeyCode::Esc));
    }
    assert!(tops.windows(2).all(|w| w[0] == w[1]), "{tops:?}");
}

/// A group opened by its letter starts on its first item, whatever was
/// selected in the last one open.
#[test]
fn a_group_by_its_letter_starts_at_its_first() {
    let (mut app, _dir) = query_app();
    app.focus = Focus::Editor;
    app.handle_key(key(KeyCode::F(10)));
    app.handle_key(key(KeyCode::Char('y')));
    for _ in 0..3 {
        app.handle_key(key(KeyCode::Down));
    }
    app.handle_key(key(KeyCode::Left));
    app.handle_key(key(KeyCode::Char('s')));
    let palette = app.popups.palette.as_ref().expect("the window");
    assert_eq!((palette.group(), palette.win.sub_selected), (Some('s'), 0));
}

/// A group's letter rebound to run one command is that command, not a
/// group with nothing in it.
#[test]
fn a_rebound_group_letter_is_no_group() {
    let (mut app, _dir) = query_app();
    let mut overrides = std::collections::HashMap::new();
    for (name, keys) in [("activity", "Ctrl+K u"), ("connection_info", "Ctrl+K h"), ("heartbeat", "Ctrl+K k")] {
        overrides.insert(name.to_string(), crate::config::keys::KeySpec::One(keys.to_string()));
    }
    for name in ["server_load", "check_connection"] {
        overrides.insert(name.to_string(), crate::config::keys::KeySpec::Many(vec![]));
    }
    overrides.insert("zoom".to_string(), crate::config::keys::KeySpec::One("Ctrl+K s".to_string()));
    app.keymap = crate::config::keys::KeyMap::new(&overrides).0;
    let items = app.win_items(WinTab::Connection);
    assert!(!items.iter().any(|i| i.entry == Entry::Group('s')), "{items:?}");
}

/// `menu ▾` over the results opens what its key does: the window, on the
/// Results tab.
#[test]
fn the_menu_button_opens_the_window() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let (mut app, _dir) = query_app();
    app.focus = Focus::Results;
    render(&mut app, 100, 30);
    let &(x0, _, _) = app.hits.result_buttons.iter().find(|(_, _, export)| !export).expect("menu ▾");
    let y = app.hits.result_tabs_y;
    app.handle_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: x0 + 1,
        row: y,
        modifiers: KeyModifiers::NONE,
    });
    assert!(app.popups.menu.is_none());
    assert_eq!(tab(&app), WinTab::Results);
}

/// Ctrl+L draws the whole screen again, from anywhere, and does nothing
/// else (Cmd+K on a Mac has the terminal clear it behind Podėlis's back).
#[test]
fn ctrl_l_redraws_and_changes_nothing() {
    let (mut app, _dir) = query_app();
    let ctrl_l = KeyEvent::new(KeyCode::Char('l'), KeyModifiers::CONTROL);
    app.focus = Focus::Editor;
    let text = app.tab.editor.text();
    app.set_status_for_tests("kept");
    app.handle_key(ctrl_l);
    assert!(app.take_redraw() && !app.take_redraw(), "once");
    assert_eq!(app.tab.editor.text(), text);
    assert_eq!(app.notes.status, "kept");
    // Over a window too, which stays.
    app.handle_key(key(KeyCode::F(10)));
    app.handle_key(ctrl_l);
    assert!(app.take_redraw() && app.popups.palette.is_some());
}

/// Export has a Ctrl+K letter: from the editor too, and on the Keys tab.
#[test]
fn ctrl_k_capital_e_exports_from_anywhere() {
    let (mut app, _dir) = query_app();
    app.focus = Focus::Editor;
    app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
    app.show_palette_menu();
    let screen = render(&mut app, 100, 40);
    assert!(screen.contains("E  export"), "{screen}");
    app.handle_key(KeyEvent::new(KeyCode::Char('E'), KeyModifiers::SHIFT));
    assert!(app.popups.export_form.is_some());
    assert_eq!(app.focus, Focus::Results);
    let export = app.win_items(WinTab::Results);
    let export = export.iter().find(|i| i.entry == Entry::Item(Command::Action(Action::Export))).unwrap();
    assert_eq!((export.letter.as_str(), export.keys.as_str()), ("E", "E"));
}
