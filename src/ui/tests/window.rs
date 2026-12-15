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
    // To Format, by the arrows (the first picks the first item), and
    // Enter: it runs and its key is said.
    let at = app.win_items(WinTab::Query).iter().position(|i| i.entry == Entry::Item(Command::Action(Action::Format)));
    for _ in 0..=at.unwrap() {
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
    app.notes.status.clear();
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
    for _ in 0..=at {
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
}

#[test]
fn a_dimmed_item_says_why_and_stays() {
    let (mut app, _dir) = query_app();
    app.focus = Focus::Editor;
    app.handle_key(key(KeyCode::F(10)));
    let items = app.win_items(WinTab::Query);
    let commit = items.iter().position(|i| i.entry == Entry::Item(Command::Action(Action::Commit))).unwrap();
    assert!(items[commit].dimmed, "no transaction open");
    for _ in 0..=commit {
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
    keys_tab(&mut app);
    let screen = render(&mut app, 100, 40);
    assert!(screen.contains("E  export"), "{screen}");
    app.handle_key(KeyEvent::new(KeyCode::Char('E'), KeyModifiers::SHIFT));
    assert!(app.popups.export_form.is_some());
    assert_eq!(app.focus, Focus::Results);
    let export = app.win_items(WinTab::Results);
    let export = export.iter().find(|i| i.entry == Entry::Item(Command::Action(Action::Export))).unwrap();
    assert_eq!((export.letter.as_str(), export.keys.as_str()), ("E", "e"));
}

fn left_click(app: &mut App, x: u16, y: u16) {
    app.handle_mouse(crossterm::event::MouseEvent {
        kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
        column: x,
        row: y,
        modifiers: KeyModifiers::NONE,
    });
}

/// The mouse in the window: a tab shows it, a group opens beside, an item
/// runs, outside closes.
#[test]
fn the_mouse_picks_tabs_and_items() {
    let (mut app, _dir) = query_app();
    app.focus = Focus::Editor;
    app.handle_key(key(KeyCode::F(10)));
    render(&mut app, 100, 40);
    let &(x, _, _) = app.hits.window.tabs.iter().find(|(_, _, t)| *t == WinTab::Connection).unwrap();
    let ty = app.hits.window.tabs_y;
    left_click(&mut app, x + 1, ty);
    assert_eq!(tab(&app), WinTab::Connection);
    render(&mut app, 100, 40);
    // The server group, by its row.
    let items = app.win_items(WinTab::Connection);
    let server = items.iter().position(|i| i.entry == Entry::Group('s')).unwrap();
    let &(y, _) = app.hits.window.rows.iter().find(|(_, i)| *i == server).unwrap();
    let wx = app.hits.window.rect.x + 4;
    left_click(&mut app, wx, y);
    assert_eq!(app.popups.palette.as_ref().and_then(Palette::group), Some('s'));
    render(&mut app, 100, 40);
    assert!(!app.hits.window.sub_rows.is_empty());
    // Outside: closed.
    left_click(&mut app, 0, 39);
    assert!(app.popups.palette.is_none());
    // An item runs: Zoom, on the View tab.
    app.handle_key(key(KeyCode::F(10)));
    while tab(&app) != WinTab::View {
        app.handle_key(key(KeyCode::Tab));
    }
    render(&mut app, 100, 40);
    let zoom =
        app.win_items(WinTab::View).iter().position(|i| i.entry == Entry::Item(Command::Action(Action::Zoom))).unwrap();
    let &(y, _) = app.hits.window.rows.iter().find(|(_, i)| *i == zoom).unwrap();
    let zoomed = app.panes.zoomed;
    let wx = app.hits.window.rect.x + 4;
    left_click(&mut app, wx, y);
    assert!(app.popups.palette.is_none());
    assert_ne!(app.panes.zoomed, zoomed);
}

/// A right-click's menu is its pane's tab: everything in it that works
/// there, by its groups.
#[test]
fn a_right_click_menu_is_its_panes_tab() {
    use crate::app::commands::Here;
    let (app, _dir) = query_app();
    let menu: Vec<Command> = app.pane_menu_groups(Here::Rows).concat();
    for want in [Command::Sort, Command::ExportMenu, Command::CopyCell, Command::DeleteRows] {
        assert!(menu.contains(&want), "{want:?} in {menu:?}");
    }
    assert_eq!(menu.last(), Some(&Command::DeleteRows), "apart, last");
    let editor: Vec<Command> = app.pane_menu_groups(Here::Editor).concat();
    for want in [Command::ClipPaste, Command::Action(Action::Run), Command::Action(Action::Format)] {
        assert!(editor.contains(&want), "{want:?}");
    }
    assert_eq!(editor.last(), Some(&Command::Action(Action::CloseTab)));
    assert!(!app.pane_menu_groups(Here::PlanTable).concat().contains(&Command::Follow));
}

/// Every command's search line says where it is in the window.
#[test]
fn the_search_says_each_commands_tab() {
    let (mut app, _dir) = query_app();
    app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
    app.handle_key(key(KeyCode::Char('/')));
    for c in "export".chars() {
        app.handle_key(key(KeyCode::Char(c)));
    }
    let screen = render(&mut app, 100, 40);
    assert!(screen.contains("Results"), "{screen}");
    assert_eq!(app.command_place(Command::ExportMenu), Some((WinTab::Results, None)));
    assert_eq!(app.command_place(Command::Action(Action::Ask)), Some((WinTab::Query, Some('y'))));
}

/// With every hint shown, the editor's own bar has the run keys: the
/// footer doesn't say them again.
#[test]
fn the_footer_leaves_the_run_keys_to_the_editor() {
    let (mut app, _dir) = query_app();
    app.settings.hints = crate::config::settings::Hints::Full;
    app.focus = Focus::Editor;
    app.notes.status.clear();
    render(&mut app, 140, 30);
    let screen = render(&mut app, 140, 30);
    assert!(screen.contains("F5 Run"), "the editor's bar: {screen}");
    let footer = screen.lines().last().unwrap();
    // Nor Tab to the next pane: the key to learn.
    assert!(
        footer.contains("new tab") && !footer.contains("TAB") && !footer.contains("F5") && !footer.contains("F6"),
        "{footer}"
    );
    // Elsewhere F5 doesn't run: not offered.
    for focus in [Focus::Results, Focus::Schema] {
        app.focus = focus;
        app.notes.status.clear();
        let screen = render(&mut app, 140, 30);
        let footer = screen.lines().last().unwrap();
        // Nor F1, nor Ctrl+K: the one key to learn needs no reminder.
        assert!(footer.contains("sort") || footer.contains("expand"), "{focus:?}: {footer}");
        assert!(!footer.contains("^K") && !footer.contains("F5") && !footer.contains("F1"), "{focus:?}: {footer}");
    }
}

/// Nothing in the window is cut: every name whole, and the selected one's
/// description whole under the list (wrapped), on a wide enough screen.
#[test]
fn names_and_descriptions_are_whole() {
    for language in ["en", "lt"] {
        let _language = crate::i18n::on_this_thread(language);
        names_and_descriptions_are_whole_in_this_language();
    }
}

fn names_and_descriptions_are_whole_in_this_language() {
    let (mut app, _dir) = query_app();
    app.handle_key(key(KeyCode::F(10)));
    for _ in WinTab::ALL {
        let tab = tab(&app);
        if tab != WinTab::Keys {
            let items = app.win_items(tab);
            for (i, item) in items.iter().enumerate() {
                let win = &mut app.popups.palette.as_mut().unwrap().win;
                (win.selected, win.picked) = (i, true);
                let screen = render(&mut app, 120, 70);
                assert!(screen.contains(&item.label), "{tab:?}: {}\n{screen}", item.label);
                // The window's own text, line by line, without what's beside it.
                let r = app.hits.window.rect;
                let (from, to) = (usize::from(r.x) + 1, usize::from(r.right()) - 1);
                let inside: Vec<String> = screen
                    .lines()
                    .skip(usize::from(r.y))
                    .take(usize::from(r.height))
                    .map(|l| l.trim_matches('"').chars().skip(from).take(to - from).collect())
                    .collect();
                let words: String = inside.join(" ").split_whitespace().collect::<Vec<_>>().join(" ");
                let hint = item.hint.split_whitespace().collect::<Vec<_>>().join(" ");
                let first_words: String = hint.split(' ').take(4).collect::<Vec<_>>().join(" ");
                let last_words: String =
                    hint.rsplit(' ').take(3).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" ");
                assert!(words.contains(&first_words) && words.contains(&last_words), "{tab:?}: {hint}\n{screen}");
            }
        }
        app.handle_key(key(KeyCode::Tab));
    }
}

/// Ctrl+K's window, after the pause, opens where you are: the focused
/// pane's tab. In the results and the navigator `m` is a key no more.
#[test]
fn ctrl_k_opens_on_the_panes_tab() {
    let (mut app, _dir) = query_app();
    for (focus, want) in
        [(Focus::Editor, WinTab::Query), (Focus::Results, WinTab::Results), (Focus::Schema, WinTab::Schema)]
    {
        app.focus = focus;
        app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
        app.show_palette_menu();
        assert_eq!(tab(&app), want, "{focus:?}");
        app.handle_key(key(KeyCode::Esc));
    }
    app.focus = Focus::Results;
    app.handle_key(key(KeyCode::Char('m')));
    assert!(app.popups.palette.is_none() && app.popups.menu.is_none());
}

/// A group's letter shows its tab, the group open beside its item and
/// starting at its first (wherever another group had been moved to).
#[test]
fn a_groups_letter_goes_to_its_tab() {
    let (mut app, _dir) = query_app();
    app.focus = Focus::Editor;
    app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
    app.show_palette_menu();
    app.handle_key(key(KeyCode::Char('y')));
    for _ in 0..3 {
        app.handle_key(key(KeyCode::Down));
    }
    app.handle_key(key(KeyCode::Left));
    app.handle_key(key(KeyCode::Char('s')));
    assert_eq!(tab(&app), WinTab::Connection);
    let palette = app.popups.palette.as_ref().unwrap();
    assert_eq!((palette.group(), palette.win.sub_selected), (Some('s'), 0));
    let items = app.win_items(WinTab::Connection);
    assert_eq!(items[palette.win.selected].entry, Entry::Group('s'));
}

/// On the Keys tab the letters aren't a list: ↓ and Enter don't start a
/// search (`/` does).
#[test]
fn arrows_on_the_keys_tab_do_nothing() {
    let (mut app, _dir) = query_app();
    app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
    app.show_palette_menu();
    keys_tab(&mut app);
    for code in [KeyCode::Down, KeyCode::Up, KeyCode::Enter] {
        app.handle_key(key(code));
        let palette = app.popups.palette.as_ref().expect("still open");
        assert!(!palette.searching() && palette.menu_shown(), "{code:?}");
        assert_eq!(tab(&app), WinTab::Keys);
    }
    app.handle_key(key(KeyCode::Char('/')));
    assert!(app.popups.palette.as_ref().unwrap().searching());
}

/// `/` in the window, then Esc: back to the window, on the same tab, not
/// closed. Typed quickly (no window yet), Esc closes as always.
#[test]
fn esc_in_the_search_goes_back_to_the_window() {
    let (mut app, _dir) = query_app();
    app.focus = Focus::Results;
    app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
    app.show_palette_menu();
    keys_tab(&mut app);
    for c in "/sort".chars() {
        app.handle_key(key(KeyCode::Char(c)));
    }
    assert!(app.popups.palette.as_ref().unwrap().searching());
    app.handle_key(key(KeyCode::Esc));
    let palette = app.popups.palette.as_ref().expect("back to the window");
    assert!(palette.menu_shown() && !palette.searching() && palette.query.is_empty());
    assert_eq!(tab(&app), WinTab::Keys);
    app.handle_key(key(KeyCode::Esc));
    assert!(app.popups.palette.is_none());
    // Quickly, before the window: Esc closes.
    app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
    app.handle_key(key(KeyCode::Char('/')));
    app.handle_key(key(KeyCode::Esc));
    assert!(app.popups.palette.is_none());
}

/// Ctrl+L redraws on every screen, not only the query screen.
#[test]
fn ctrl_l_redraws_on_the_projects_screen_too() {
    let (mut app, _dir) = query_app();
    app.screen = Screen::Projects;
    app.handle_key(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::CONTROL));
    assert!(app.take_redraw());
    assert!(matches!(app.screen, Screen::Projects));
}

/// Right after a word Tab completes: then the footer says how to move on
/// (Esc, Tab), the one time Tab is shown.
#[test]
fn the_footer_says_esc_tab_after_a_word() {
    let (mut app, _dir) = query_app();
    app.settings.hints = crate::config::settings::Hints::Full;
    app.focus = Focus::Editor;
    app.notes.status.clear();
    app.tab.editor.set_text("sel");
    app.handle_key(key(KeyCode::End));
    app.notes.status.clear();
    assert!(app.tab_completes(), "after a word");
    let screen = render(&mut app, 140, 30);
    let footer = screen.lines().last().unwrap();
    assert!(footer.contains("ESC TAB"), "{footer}");
}

/// The results have no `menu ▾` any more: only `export ▾`, with rows.
#[test]
fn the_results_have_only_the_export_button() {
    let (mut app, _dir) = query_app();
    app.focus = Focus::Results;
    let screen = render(&mut app, 100, 30);
    assert!(!screen.contains("menu ▾") && screen.contains("export ▾"), "{screen}");
    assert!(app.hits.result_buttons.iter().all(|(_, _, export)| *export));
}

/// Typed quickly, before the window shows, Enter searches as always: no
/// item is in sight to run.
#[test]
fn enter_before_the_window_shows_searches() {
    let (mut app, _dir) = query_app();
    app.focus = Focus::Editor;
    app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
    app.handle_key(key(KeyCode::Enter));
    let palette = app.popups.palette.as_ref().expect("the search");
    assert!(palette.searching());
}

/// On the Keys tab a group's letter stays there: the letters' view of it.
#[test]
fn a_groups_letter_on_the_keys_tab_stays_there() {
    let (mut app, _dir) = query_app();
    app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
    app.show_palette_menu();
    keys_tab(&mut app);
    app.handle_key(key(KeyCode::Char('s')));
    assert_eq!(tab(&app), WinTab::Keys);
    assert_eq!(app.popups.palette.as_ref().and_then(Palette::group), Some('s'));
}

/// The wheel moves the window's selection, as ↓ and ↑ do.
#[test]
fn the_wheel_moves_the_windows_selection() {
    use crossterm::event::{MouseEvent, MouseEventKind};
    let (mut app, _dir) = query_app();
    app.focus = Focus::Editor;
    app.handle_key(key(KeyCode::F(10)));
    render(&mut app, 100, 40);
    let wheel = |kind| MouseEvent { kind, column: 50, row: 10, modifiers: KeyModifiers::NONE };
    // The first turn picks the first item, as ↓ does.
    for _ in 0..3 {
        app.handle_mouse(wheel(MouseEventKind::ScrollDown));
    }
    assert_eq!(app.popups.palette.as_ref().unwrap().win.selected, 2);
    app.handle_mouse(wheel(MouseEventKind::ScrollUp));
    assert_eq!(app.popups.palette.as_ref().unwrap().win.selected, 1);
}

/// The description under the list takes as many lines as the tab's longest:
/// moving between a short one and a long one doesn't change the height.
#[test]
fn the_window_keeps_its_height_as_the_selection_moves() {
    let (mut app, _dir) = query_app();
    app.focus = Focus::Editor;
    app.handle_key(key(KeyCode::F(10)));
    while tab(&app) != WinTab::Tabs {
        app.handle_key(key(KeyCode::Tab));
    }
    let items = app.win_items(WinTab::Tabs);
    let by_hint = |longest: bool| {
        let lens = items.iter().enumerate().map(|(i, it)| (it.hint.chars().count(), i));
        if longest { lens.max() } else { lens.min() }.unwrap().1
    };
    let mut heights = Vec::new();
    for i in [by_hint(true), by_hint(false)] {
        let win = &mut app.popups.palette.as_mut().unwrap().win;
        (win.selected, win.picked) = (i, true);
        render(&mut app, 90, 40);
        heights.push(app.hits.window.rect.height);
    }
    assert_eq!(heights[0], heights[1]);
}

/// Everything the pane's own keys do on its tab is in its right-click
/// menu: the window and the menus don't list different things.
#[test]
fn a_panes_tab_and_its_right_click_menu_agree() {
    use crate::app::commands::Here;
    let (app, _dir) = query_app();
    for (here, tab) in [(Here::Rows, WinTab::Results), (Here::Navigator, WinTab::Schema)] {
        let menu = app.pane_menu_groups(here).concat();
        for (_, entries) in tab.sections() {
            for entry in *entries {
                let Entry::Item(c) = *entry else { continue };
                let c = if c == Command::Action(Action::Export) { Command::ExportMenu } else { c };
                if c.key_code_here(here).is_some() {
                    assert!(menu.contains(&c), "{here:?}: {c:?} in the tab, not in the menu");
                }
            }
        }
    }
}

/// The window opens with nothing picked: Enter on it, at once or after the
/// pause, searches (as Ctrl+K Enter always has) and runs nothing, whatever
/// comes first on the tab (Run, a commit run lately).
#[test]
fn enter_on_a_window_just_shown_searches_and_runs_nothing() {
    let (mut app, _dir) = query_app();
    app.focus = Focus::Editor;
    app.tab.editor.set_text("select 1");
    for open in [true, false] {
        if open {
            app.handle_key(key(KeyCode::F(10)));
        } else {
            app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
            app.show_palette_menu();
        }
        let palette = app.popups.palette.as_ref().unwrap();
        assert!(palette.menu_shown() && !palette.win.picked);
        let screen = render(&mut app, 100, 40);
        app.handle_key(key(KeyCode::Enter));
        let palette = app.popups.palette.as_ref().expect("the search, not a run");
        assert!(palette.searching(), "{screen}");
        assert!(!app.tab.run.executing && app.tab.runs.is_empty());
        app.handle_key(key(KeyCode::Esc));
        app.handle_key(key(KeyCode::Esc));
    }
}

/// Backspace out of a group, as ←: back on the item that opened it,
/// picked, so ↓ goes on from there.
#[test]
fn backspace_out_of_a_group_keeps_its_item_picked() {
    let (mut app, _dir) = query_app();
    app.focus = Focus::Editor;
    app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
    app.show_palette_menu();
    app.handle_key(key(KeyCode::Char('s')));
    app.handle_key(key(KeyCode::Backspace));
    let palette = app.popups.palette.as_ref().unwrap();
    assert!(palette.group().is_none() && palette.win.picked);
    let server = palette.win.selected;
    assert_eq!(app.win_items(WinTab::Connection)[server].entry, Entry::Group('s'));
    app.handle_key(key(KeyCode::Down));
    assert_eq!(app.popups.palette.as_ref().unwrap().win.selected, server + 1);
}

/// A click before the window is drawn as it is (just shown, or another
/// tab) does nothing: its places are another window's.
#[test]
fn a_click_before_the_window_is_drawn_does_nothing() {
    let (mut app, _dir) = query_app();
    app.focus = Focus::Editor;
    app.handle_key(key(KeyCode::F(10)));
    left_click(&mut app, 50, 20);
    assert!(app.popups.palette.is_some(), "not drawn yet: not outside it");
    render(&mut app, 100, 40);
    let before = tab(&app);
    app.handle_key(key(KeyCode::Tab));
    let rows = app.hits.window.rows.clone();
    let wx = app.hits.window.rect.x + 4;
    left_click(&mut app, wx, rows[0].0);
    assert!(app.popups.palette.is_some(), "the old tab's row runs nothing");
    assert_ne!(tab(&app), before);
    // Drawn: a click outside closes it.
    render(&mut app, 100, 40);
    left_click(&mut app, 0, 39);
    assert!(app.popups.palette.is_none());
}

/// `/` filters in the window, not in a list of its own: the same box,
/// its tabs above, every command matching under the filter.
#[test]
fn the_search_from_the_window_is_drawn_in_it() {
    let (mut app, _dir) = query_app();
    app.focus = Focus::Editor;
    app.handle_key(key(KeyCode::F(10)));
    render(&mut app, 100, 40);
    let window = app.hits.window.rect;
    app.handle_key(key(KeyCode::Char('/')));
    for c in "zoom".chars() {
        app.handle_key(key(KeyCode::Char(c)));
    }
    let screen = render(&mut app, 100, 40);
    let rows: Vec<&str> = screen.lines().collect();
    let tabs = rows[usize::from(window.y) + 1];
    assert!(tabs.contains(WinTab::Query.title()) && tabs.contains(WinTab::View.title()), "{screen}");
    assert!(rows[usize::from(window.y) + 3].contains("/ zoom█"), "{screen}");
    assert!(screen.contains("Zoom") && screen.contains("Esc back to the menu"), "{screen}");
    // The box where the window was.
    let top = rows[usize::from(window.y)];
    let corner = top.chars().nth(usize::from(window.x) + 1);
    assert_eq!(corner, Some('┌'), "{screen}");
    app.handle_key(key(KeyCode::Esc));
    assert!(app.popups.palette.as_ref().is_some_and(|p| !p.searching() && p.menu_shown()));
}
