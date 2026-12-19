use super::*;

/// Every screen and popup must draw without panicking at any size,
/// including absurdly small terminals.
#[test]
fn renders_at_any_size() {
    let sizes = [(1, 1), (2, 2), (10, 4), (20, 6), (40, 10), (120, 40)];
    for (w, h) in sizes {
        for screen in 0..4 {
            let (mut app, _dir) = query_app();
            app.screen = match screen {
                0 => Screen::Projects,
                1 => Screen::Connections,
                2 => Screen::Connect,
                _ => Screen::Query,
            };
            app.panes.schema_visible = true;
            app.help.visible = screen == 1;
            app.popups.cell_view = Some(CellView { scroll: 3, ..CellView::new("x".into(), "y\n".repeat(50)) });
            app.popups.confirm = Some(Confirm {
                message: "Sure?".into(),
                details: vec!["a long detail line ".repeat(10)],
                danger: false,
                action: ConfirmAction::Quit,
                offer_transaction: false,
            });
            let _ = render(&mut app, w, h);
        }
    }
}

#[test]
fn large_results_render_only_the_visible_window() {
    let (mut app, _dir) = query_app();
    let rows: Vec<Vec<Option<String>>> =
        (1..=5000).map(|n| vec![Some(n.to_string()), Some(format!("user{n}@example.com")), None]).collect();
    let mut outcome = app.tab.grid.results.take().unwrap();
    outcome.total_rows = rows.len() as u64;
    outcome.rows = rows;
    app.show_results_for_tests(outcome);
    app.focus = Focus::Results;
    app.tab.grid.table_state.select(Some(3999));
    let screen = render(&mut app, 90, 24);
    assert!(screen.contains("user4000@example.com"), "{screen}");
    assert!(!screen.contains("user1@example.com"));
    // Moving back up scrolls the window back.
    app.tab.grid.table_state.select(Some(0));
    let screen = render(&mut app, 90, 24);
    assert!(screen.contains("user1@example.com") && !screen.contains("user4000@"));
}

#[test]
fn mouse_clicks_follow_the_layout() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let (mut app, _dir) = query_app();
    let _ = render(&mut app, 100, 30);
    let click = |app: &mut App, x: u16, y: u16| {
        for kind in [MouseEventKind::Down(MouseButton::Left), MouseEventKind::Up(MouseButton::Left)] {
            app.handle_mouse(MouseEvent { kind, column: x, row: y, modifiers: KeyModifiers::NONE });
        }
    };
    // A result row, then the second column of it.
    let rows = app.hits.result_rows;
    let (x0, _, col) = app.hits.result_cols[1];
    click(&mut app, x0, rows.y + 2);
    assert_eq!(
        (app.focus, app.tab.grid.table_state.selected(), app.tab.grid.selected_col),
        (Focus::Results, Some(2), col)
    );
    // The editor: line 2, column 3.
    let text = app.hits.editor_text;
    click(&mut app, text.x + 3, text.y + 1);
    assert_eq!((app.focus, app.tab.editor.cursor_row, app.tab.editor.cursor_col), (Focus::Editor, 1, 3));
    // Drag selects.
    let drag = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: text.x,
        row: text.y,
        modifiers: KeyModifiers::NONE,
    };
    app.handle_mouse(drag);
    app.handle_mouse(MouseEvent { kind: MouseEventKind::Drag(MouseButton::Left), column: text.x + 6, ..drag });
    assert_eq!(app.tab.editor.selected_text().as_deref(), Some("select"));
    // The `+` opens a tab; clicking the first tab goes back.
    let (plus, _) = app.hits.new_tab.unwrap();
    let _ = render(&mut app, 100, 30);
    let y = app.hits.tabs_y;
    click(&mut app, plus, y);
    assert_eq!(app.tabs.len(), 2);
    let _ = render(&mut app, 100, 30);
    let (tab0, _, _) = app.hits.tabs[0];
    let y = app.hits.tabs_y;
    click(&mut app, tab0, y);
    assert_eq!(app.active_tab, 0);
    // The wheel over the schema moves its selection.
    let schema = app.hits.schema.unwrap();
    let before = app.connection.schema.as_ref().unwrap().selected;
    app.handle_mouse(MouseEvent {
        kind: MouseEventKind::ScrollDown,
        column: schema.x + 2,
        row: schema.y + 4,
        modifiers: KeyModifiers::NONE,
    });
    assert_ne!(app.connection.schema.as_ref().unwrap().selected, before);
    // Clicking the filter line starts typing in it.
    let filter = app.hits.schema_filter;
    click(&mut app, filter.x + 3, filter.y);
    assert_eq!(app.focus, Focus::Schema);
    assert!(app.connection.schema.as_ref().unwrap().filter_editing);
    app.handle_key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::NONE));
    assert_eq!(app.connection.schema.as_ref().unwrap().filter.text(), "u");
}

#[test]
fn ctrl_w_moves_between_the_panes_and_sizes_them() {
    let (mut app, _dir) = query_app();
    let _ = render(&mut app, 120, 30);
    let (editor, schema) = (app.hits.editor.height, app.hits.schema.unwrap().width);
    // Round, and back.
    app.press_window('w');
    assert_eq!(app.focus, Focus::Results);
    app.press_window('w');
    assert_eq!(app.focus, Focus::Schema);
    app.press_window('W');
    assert_eq!(app.focus, Focus::Results);
    // By direction: the navigator left, the editor above the results; right
    // from the navigator goes back to the pane left.
    app.press_window('k');
    assert_eq!(app.focus, Focus::Editor);
    app.press_window('k');
    assert_eq!(app.focus, Focus::Editor, "nothing above the editor");
    app.press_window('j');
    app.press_window('h');
    assert_eq!(app.focus, Focus::Schema);
    app.press_window('l');
    assert_eq!(app.focus, Focus::Results);
    app.press_window('p');
    assert_eq!(app.focus, Focus::Schema, "the pane before");
    // While the editor is typed in, Ctrl+W is still the panes'.
    app.focus = Focus::Editor;
    for c in "select".chars() {
        app.handle_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
    }
    app.press_window('j');
    assert_eq!(app.focus, Focus::Results);
    assert!(app.tab.editor.text().ends_with(";select"), "{}", app.tab.editor.text());
    // Taller is the focused pane's: the results' taller is the editor shorter.
    app.focus = Focus::Editor;
    app.press_window('+');
    app.press_window('+');
    let _ = render(&mut app, 120, 30);
    assert!(app.hits.editor.height > editor, "the editor grows");
    app.focus = Focus::Results;
    for _ in 0..40 {
        app.press_window('+');
    }
    assert_eq!(app.panes.editor_percent, 10);
    // Wider: the navigator's own wider, the others' narrows it.
    app.focus = Focus::Schema;
    app.press_window('>');
    let _ = render(&mut app, 120, 30);
    assert_eq!(app.hits.schema.unwrap().width, schema + 2);
    app.focus = Focus::Editor;
    for _ in 0..40 {
        app.press_window('>');
        let _ = render(&mut app, 120, 30);
    }
    assert_eq!(app.hits.schema.unwrap().width, 15, "down to a minimum");
    // As they started.
    app.press_window('=');
    let _ = render(&mut app, 120, 30);
    assert_eq!((app.hits.editor.height, app.hits.schema.unwrap().width), (editor, schema));
    // A key that isn't one says so; Esc says nothing.
    app.press_window('x');
    let note = app.notes.editor_note.clone().unwrap_or_default();
    assert!(note.contains("Ctrl+W x: no pane key"), "{note}");
    // Waiting, a small menu says the keys, by what they do; the status bar
    // keeps its own. Esc closes it and says nothing.
    app.handle_key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
    let screen = render(&mut app, 120, 30);
    assert!(screen.contains("CTRL+W") && screen.contains(" w  next") && screen.contains(" = "), "{screen}");
    assert!(screen.contains("move") && screen.contains("size") && !screen.contains("Ctrl+W …"), "{screen}");
    // At 80 columns every key is there whole.
    let screen = render(&mut app, 80, 24);
    assert!(screen.contains("same sizes") && !screen.contains("same siz…"), "{screen}");
    assert_snapshot!("ctrl_w_keys_at_80", screen);
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    let screen = render(&mut app, 120, 30);
    assert!(!screen.contains("CTRL+W") && app.notes.status.is_empty(), "{screen}");
}

/// A key after Ctrl+W runs as a Ctrl+K letter does: an editor's action
/// set there is refused from another pane, with why, and runs in the
/// editor.
#[test]
fn an_editor_action_after_ctrl_w_runs_only_in_the_editor() {
    let (mut app, _dir) = query_app();
    let overrides = std::collections::HashMap::from([(
        "comment".to_string(),
        crate::config::keys::KeySpec::One("Ctrl+W c".into()),
    )]);
    app.keymap = crate::config::keys::KeyMap::new(&overrides).0;
    app.tab.editor.set_text("select 1");
    app.focus = Focus::Results;
    app.press_window('c');
    assert_eq!(app.tab.editor.text(), "select 1", "not commented out of sight");
    assert_eq!(app.focus, Focus::Results);
    let why = app.notes.results_note.clone().map(|(note, _)| note).unwrap_or_default();
    assert_eq!(why, "Focus the query editor first");
    app.focus = Focus::Editor;
    app.press_window('c');
    assert!(app.tab.editor.text().starts_with("--"), "{}", app.tab.editor.text());
}

/// Ctrl+W waits for one key: a key taken by something else first (help,
/// a popup) or a click ends the wait, so a later letter is typed; and
/// a running query's progress stays said.
#[test]
fn ctrl_w_waits_for_the_next_key_only() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let (mut app, _dir) = query_app();
    let _ = render(&mut app, 120, 30);
    app.focus = Focus::Editor;
    let typed = |app: &mut App| {
        app.handle_key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE));
        assert_eq!(app.focus, Focus::Editor);
        assert!(app.tab.editor.text().ends_with('j'), "{}", app.tab.editor.text());
        app.handle_key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
    };
    // F1 after it: the key is the pane keys' (none), help doesn't open.
    app.handle_key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
    app.handle_key(KeyEvent::new(KeyCode::F(1), KeyModifiers::NONE));
    assert!(!app.help.visible);
    typed(&mut app);
    // A popup opened between (help, by its own key): the wait is over.
    app.handle_key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
    app.help.visible = true;
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert!(!app.help.visible);
    typed(&mut app);
    // A click: no pane key is coming.
    app.handle_key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
    let r = app.hits.editor;
    app.handle_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: r.x + 3,
        row: r.y + 2,
        modifiers: KeyModifiers::NONE,
    });
    assert!(!app.panes.window_prefix);
    app.handle_key(KeyEvent::new(KeyCode::End, KeyModifiers::CONTROL));
    typed(&mut app);
    // With the completion list open: it closes, and the key is a pane's.
    app.tab.editor.set_text("sel");
    app.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    assert!(app.popups.completion.is_some());
    app.press_window('j');
    assert!(app.popups.completion.is_none());
    assert_eq!((app.focus, app.tab.editor.text()), (Focus::Results, "sel".to_string()));
    app.focus = Focus::Editor;
    // While a query runs, its progress stays in the status bar.
    app.tab.run.executing = true;
    app.notes.status = "running 3 s".into();
    app.handle_key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
    assert_eq!(app.notes.status, "running 3 s");
    app.handle_key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE));
    assert_eq!(app.focus, Focus::Results);
    assert_eq!(app.notes.status, "running 3 s");
    app.tab.run.executing = false;
}

/// Ctrl+W with a pane zoomed, or the navigator not on screen, and the
/// keys that have nothing to do from where they're pressed.
#[test]
fn ctrl_w_with_a_pane_zoomed_or_the_navigator_hidden() {
    let (mut app, _dir) = query_app();
    let _ = render(&mut app, 120, 30);
    app.focus = Focus::Editor;
    // A key that isn't a character says so too, and moves nothing.
    let cursor = app.tab.editor.cursor();
    app.handle_key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
    app.handle_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
    assert_eq!(app.focus, Focus::Editor);
    let note = app.notes.editor_note.clone().unwrap_or_default();
    assert!(note.contains("Ctrl+W: no pane key"), "{note}");
    assert_eq!(app.tab.editor.cursor(), cursor, "Up wasn't the editor's either");

    // Zoomed: Ctrl+W w still moves (the zoom follows), nothing resizes,
    // Ctrl+W z returns.
    app.press_window('z');
    assert!(app.panes.zoomed);
    app.press_window('w');
    assert!(app.panes.zoomed && app.focus == Focus::Results);
    app.press_window('+');
    app.press_window('>');
    assert_eq!((app.panes.editor_percent, app.panes.schema_width), (40, None));
    app.press_window('z');
    assert!(!app.panes.zoomed);

    // The navigator has no height of its own; right from it goes back to
    // the editor when that's where it came from.
    app.focus = Focus::Editor;
    app.press_window('h');
    assert_eq!(app.focus, Focus::Schema);
    app.press_window('+');
    assert_eq!(app.panes.editor_percent, 40);
    app.press_window('l');
    assert_eq!(app.focus, Focus::Editor);
    app.press_window('l');
    assert_eq!(app.focus, Focus::Editor, "nothing right of the editor");

    // Too narrow for the navigator: p (it was the pane before), h and the
    // widths find no pane.
    let _ = render(&mut app, 60, 20);
    assert!(!app.panes.schema_shown);
    app.press_window('p');
    assert_eq!(app.focus, Focus::Editor, "the hidden pane isn't gone back to");
    app.press_window('j');
    app.press_window('h');
    assert_eq!(app.focus, Focus::Results);
    app.press_window('>');
    assert_eq!(app.panes.schema_width, None);
}

#[test]
fn right_click_opens_a_menu_at_the_pointer() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let (mut app, _dir) = query_app();
    let _ = render(&mut app, 100, 30);
    let rows = app.hits.result_rows;
    let click = |kind, x, y| MouseEvent { kind, column: x, row: y, modifiers: KeyModifiers::NONE };
    app.handle_mouse(click(MouseEventKind::Down(MouseButton::Right), rows.x + 10, rows.y + 1));
    assert_eq!((app.focus, app.tab.grid.table_state.selected()), (Focus::Results, Some(1)));
    assert_eq!(app.popups.menu.as_ref().unwrap().title, "RESULTS");
    assert_snapshot!(render(&mut app, 100, 30));
    // Clicking an item does it: "Copy the row".
    let menu = app.hits.menu;
    let copy_row =
        app.popups.menu.as_ref().unwrap().items.iter().position(|i| i.label.starts_with("Copy the row (")).unwrap();
    let row = app.hits.menu_rows.iter().find(|(_, i)| *i == copy_row).unwrap().0;
    app.handle_mouse(click(MouseEventKind::Down(MouseButton::Left), menu.x + 3, row));
    assert!(app.popups.menu.is_none());
    assert_eq!(app.take_clipboard().as_deref(), Some("2\tben@example.com\tline one line two"));
}

#[test]
fn zoom_a_pane_and_click_result_tabs() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let (mut app, _dir) = query_app();
    app.focus = Focus::Results;
    app.handle_key(KeyEvent::new(KeyCode::Char('z'), KeyModifiers::NONE));
    assert!(app.panes.zoomed);
    let screen = render(&mut app, 90, 16);
    assert!(screen.contains("ZOOMED") && !screen.contains("┌ SQL ─"), "only the results pane:\n{screen}");
    assert_snapshot!(screen);
    // Clicking the QUERY PLAN tab, then RESULT.
    let click = |x, y| MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: x,
        row: y,
        modifiers: KeyModifiers::NONE,
    };
    let (plan_x, _, _) = app.hits.result_tabs[2];
    app.handle_mouse(click(plan_x + 1, app.hits.result_tabs_y));
    assert_eq!(app.tab.result_tab, ResultTab::Plan);
    let _ = render(&mut app, 90, 16);
    let (rows_x, _, _) = app.hits.result_tabs[0];
    app.handle_mouse(click(rows_x + 1, app.hits.result_tabs_y));
    assert_eq!(app.tab.result_tab, ResultTab::Rows);
    // Esc returns to the normal layout; F12 zooms the editor.
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert!(!app.panes.zoomed);
    app.focus = Focus::Editor;
    app.press_window('z');
    assert!(app.panes.zoomed);
    assert!(!render(&mut app, 90, 16).contains("QUERY RESULT"));
    // Double-clicking a pane title toggles the zoom.
    app.press_window('z');
    let _ = render(&mut app, 90, 16);
    let title = app.hits.results;
    let press = click(title.x + 3, title.y);
    app.handle_mouse(press);
    app.handle_mouse(press);
    assert!(app.panes.zoomed && app.focus == Focus::Results);
}

#[test]
fn clicking_the_project_in_the_top_bar_switches_project() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let (mut app, _dir) = query_app();
    app.focus = Focus::Results;
    let screen = render(&mut app, 100, 20);
    assert!(screen.lines().next().unwrap().contains("project:  shop "), "{screen}");
    // The editor's menu is about the editor: no project switching there.
    app.focus = Focus::Editor;
    app.open_pane_menu_for_tests();
    assert!(app.popups.menu.as_ref().is_some_and(|m| m.items.iter().all(|i| !i.label.contains("project"))));
    app.popups.menu = None;
    let r = app.hits.project;
    app.handle_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: r.x + 1,
        row: r.y,
        modifiers: KeyModifiers::NONE,
    });
    // The projects hang under it, only they; the whole window is Ctrl+K p p.
    let items = app.palette_items();
    assert!(app.popups.palette.as_ref().is_some_and(|p| p.anchor.is_some()), "a drop-down");
    assert!(items.iter().all(|c| matches!(c, crate::app::commands::Command::SwitchProject(_))), "{items:?}");
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    app.press_leader("pp");
    // The projects pane, beside the project's connections and settings.
    assert!(matches!(app.screen, Screen::Projects));
    assert_snapshot!(render(&mut app, 120, 20));
    // A click on a connection selects it and moves to that pane.
    let (list, _) = app.hits.manager_connections;
    app.handle_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: list.x + 2,
        row: list.y + 1,
        modifiers: KeyModifiers::NONE,
    });
    assert!(matches!(app.screen, Screen::Connections));
    assert_eq!(app.manager.connection_selected, 1);
    assert!(render(&mut app, 120, 20).contains("Host  db.internal"));
}

#[test]
fn clicks_wait_for_a_connection_attempt_and_miss_the_borders() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let click = |app: &mut App, column, row| {
        app.handle_mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column,
            row,
            modifiers: KeyModifiers::NONE,
        });
    };
    let (mut app, _dir) = app();
    app.screen = Screen::Connect;
    app.connection.form.focus = ConnectField::Host;
    let _ = render(&mut app, 120, 24);
    // The settings pane's top border isn't a field.
    let settings = app.hits.manager_settings;
    click(&mut app, settings.x + 4, settings.y);
    assert_eq!(app.connection.form.focus, ConnectField::Host);
    click(&mut app, settings.x + 4, settings.y + 1);
    assert_eq!(app.connection.form.focus, ConnectField::Name);
    // While connecting, the project's name in the top bar waits.
    app.connection.form.connecting = true;
    let project = app.hits.project;
    click(&mut app, project.x + 1, project.y);
    assert!(matches!(app.screen, Screen::Connect));
    app.connection.form.connecting = false;
    click(&mut app, project.x + 1, project.y);
    assert!(matches!(app.screen, Screen::Projects));
}

#[test]
fn a_long_script_draws_about_as_fast_as_a_short_one() {
    // Only the visible rows are styled, and the highlighting is reused
    // while the text doesn't change, so frames stay cheap anywhere in a
    // long script. Compared with a short script rather than a fixed time,
    // so a slow machine doesn't fail it.
    let frame = |text: &str, row_from_end: usize| {
        let (mut app, _dir) = query_app();
        app.tab.editor.set_text(text);
        app.focus = Focus::Editor;
        app.tab.editor.set_cursor((app.tab.editor.lines().len().saturating_sub(1 + row_from_end), 0));
        let _ = render(&mut app, 120, 40);
        let started = std::time::Instant::now();
        for _ in 0..5 {
            let _ = render(&mut app, 120, 40);
        }
        started.elapsed()
    };
    let row = "insert into t (id, name) values (1, 'name'), (2, 'other'); -- a comment\n";
    let short = frame(&row.repeat(20), 0);
    let long_script = row.repeat(20_000);
    for (place, from_end) in [("top", 19_999), ("bottom", 0)] {
        let long = frame(&long_script, from_end);
        assert!(long < short * 20 + std::time::Duration::from_millis(50), "{place}: {long:?} vs {short:?}");
    }
}

/// Random keys on every pane, popup and screen they lead to, drawing after
/// each at a random size: nothing may panic. The sandbox keeps it inside the
/// app (no connecting, `ssh` or shell commands), and results mix numbers,
/// text, NULLs and JSON so sorting and filtering get exercised. (It's a
/// general net: specific crashes keep their own tests, since a bad sort
/// comparison, for one, only shows on some inputs.)
/// `PODELIS_MONKEY_ROUNDS=500` runs longer.
#[tokio::test(flavor = "multi_thread")]
async fn random_keys_never_crash_the_app() {
    const CHARS: &[char] = &[
        'a', 'z', 'Q', '1', '9', ' ', '/', 's', 'd', 'f', 'e', 'c', 'm', 'k', 'j', 'h', 'l', 'n', 'p', 'r', 't', '.',
        ',', '\'', '"', '(', ')', '*', ';', '=', '<', '>', '-', '?', ':', '$', 'ž', '日', '[', ']', '{', '}', 'M', 'J',
        'C', 'i', 'g', 'G', 'x', 'w', 'u', 'v', 'y', 'b', 'q', '!', '#', '%', '&', '+', '@', '^', '~', '\\', '|',
    ];
    const KEYS: &[KeyCode] = &[
        KeyCode::Enter,
        KeyCode::Esc,
        KeyCode::Tab,
        KeyCode::BackTab,
        KeyCode::Up,
        KeyCode::Down,
        KeyCode::Left,
        KeyCode::Right,
        KeyCode::Home,
        KeyCode::End,
        KeyCode::PageUp,
        KeyCode::PageDown,
        KeyCode::Backspace,
        KeyCode::Delete,
        KeyCode::F(1),
        KeyCode::F(2),
        KeyCode::F(3),
        KeyCode::F(4),
        KeyCode::F(5),
        KeyCode::F(6),
        KeyCode::F(7),
        KeyCode::F(8),
        KeyCode::F(9),
        KeyCode::F(10),
        KeyCode::F(11),
        KeyCode::F(12),
    ];
    const MODS: &[KeyModifiers] = &[
        KeyModifiers::NONE,
        KeyModifiers::NONE,
        KeyModifiers::NONE,
        KeyModifiers::CONTROL,
        KeyModifiers::SHIFT,
        KeyModifiers::ALT,
    ];
    let rounds: u64 = std::env::var("PODELIS_MONKEY_ROUNDS").ok().and_then(|s| s.parse().ok()).unwrap_or(8);
    for round in 0..rounds {
        let mut seed = round.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut next = move |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        let (mut app, dir) = query_app();
        app.sandbox = true;
        app.settings.export_dir = Some(dir.path().to_string_lossy().into_owned());
        app.show_results_for_tests(monkey_results(round));
        let (width, height) = (20 + next(140) as u16, 6 + next(50) as u16);
        let mut keys = Vec::new();
        for _ in 0..250 {
            let code = if next(2) == 0 { KeyCode::Char(CHARS[next(CHARS.len())]) } else { KEYS[next(KEYS.len())] };
            let key = KeyEvent::new(code, MODS[next(MODS.len())]);
            keys.push(key);
            let step = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                app.handle_key(key);
                if next(5) == 0 {
                    app.tick();
                }
                let _ = render(&mut app, width, height);
            }));
            assert!(
                step.is_ok(),
                "round {round} at {width}x{height} panicked after {:?}",
                &keys[keys.len().saturating_sub(15)..]
            );
        }
    }
}

#[test]
fn dragging_past_the_editors_top_scrolls_it_and_selects_on() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let (mut app, _dir) = query_app();
    let text: Vec<String> = (1..=100).map(|i| format!("select {i};")).collect();
    app.tab.editor.set_text(&text.join("\n"));
    app.tab.editor.restore_cursor((60, 0), 50);
    let _ = render(&mut app, 100, 30);
    let area = app.hits.editor_text;
    let at = |kind, row| MouseEvent { kind, column: area.x + 2, row, modifiers: KeyModifiers::NONE };
    app.handle_mouse(at(MouseEventKind::Down(MouseButton::Left), area.y + 5));
    let (from, scroll) = (app.tab.editor.cursor_row, app.tab.editor.scroll_row);
    // Above the text, three times: it scrolls up and the selection follows.
    for _ in 0..3 {
        app.handle_mouse(at(MouseEventKind::Drag(MouseButton::Left), area.y - 1));
        let _ = render(&mut app, 100, 30);
    }
    assert_eq!(app.tab.editor.scroll_row, scroll - 3, "scrolled up a row each time");
    assert_eq!(app.tab.editor.cursor_row, app.tab.editor.scroll_row, "the cursor at the top of what's shown");
    let (start, end) = app.tab.editor.selection().unwrap();
    assert_eq!((start.0, end.0), (app.tab.editor.scroll_row, from), "selected from the top up to where it began");
    // Held there, the pointer still: it scrolls on by itself, selecting.
    assert!(app.drag_scroll_due().is_some());
    app.drag_scroll();
    assert_eq!(app.tab.editor.scroll_row, scroll - 4);
    assert_eq!(app.tab.editor.selection().unwrap().0.0, scroll - 4);
    // A dialog over the editor stops it.
    // (Opened by something else than a key, which would stop it anyway.)
    app.help.visible = true;
    app.drag_scroll();
    assert_eq!(app.tab.editor.scroll_row, scroll - 4, "not under a dialog");
    assert!(app.drag_scroll_due().is_none());
    app.help.visible = false;
    app.handle_mouse(at(MouseEventKind::Drag(MouseButton::Left), area.y - 1));
    // Let go: no more.
    app.handle_mouse(at(MouseEventKind::Up(MouseButton::Left), area.y - 1));
    assert!(app.drag_scroll_due().is_none());
}

/// A click and its key end the same: clicking the plan's tab says nothing
/// more in the footer than `3` does.
#[test]
fn a_click_on_a_result_tab_says_no_more_than_its_key() {
    let (mut app, _dir) = query_app();
    app.focus = Focus::Results;
    app.handle_key(KeyEvent::new(KeyCode::Char('3'), KeyModifiers::NONE));
    let keyed = render(&mut app, 120, 30);
    let keyed_footer = keyed.lines().last().unwrap().to_string();
    app.handle_key(KeyEvent::new(KeyCode::Char('1'), KeyModifiers::NONE));
    render(&mut app, 120, 30);
    let &(x, _, _) =
        app.hits.result_tabs.iter().find(|(_, _, t)| *t == crate::app::ResultTab::Plan).expect("the plan's tab");
    app.handle_mouse(crossterm::event::MouseEvent {
        kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
        column: x + 1,
        row: app.hits.result_tabs_y,
        modifiers: KeyModifiers::NONE,
    });
    let clicked = render(&mut app, 120, 30);
    assert_eq!(app.tab.result_tab, crate::app::ResultTab::Plan);
    assert_eq!(clicked.lines().last().unwrap(), keyed_footer);
}

/// The editor's footer gives both ways through the queries run: back and
/// forward, together.
#[test]
fn the_footer_gives_both_history_keys() {
    let (mut app, _dir) = query_app();
    app.focus = Focus::Editor;
    app.notes.status.clear();
    app.settings.hints = crate::config::settings::Hints::Full;
    let screen = render(&mut app, 200, 30);
    assert!(screen.contains("Alt+↑↓  query history"), "{screen}");
}

/// Mouse first on a narrow bar: every hint runs what it says when
/// clicked; those that don't fit are `⋯ +N`, whose menu, above the bar,
/// lists them, each run by a click. With room, no `⋯`.
#[test]
fn the_status_bars_hints_are_clicked_and_the_hidden_ones_listed() {
    use crate::app::commands::Command;
    use crate::config::keys::Action;
    let click = |app: &mut App, x: u16, y: u16| {
        app.handle_mouse(crossterm::event::MouseEvent {
            kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
            column: x,
            row: y,
            modifiers: KeyModifiers::NONE,
        });
    };
    let (mut app, _dir) = query_app();
    app.settings.hints = crate::config::settings::Hints::Full;
    app.notes.status.clear();
    app.focus = Focus::Editor;
    let wide = render(&mut app, 240, 24);
    assert!(!wide.lines().last().unwrap().contains('⋯'), "{wide}");

    let screen = render(&mut app, 90, 24);
    let bar = screen.lines().last().unwrap();
    assert!(bar.contains("⋯ ") && bar.contains(&format!("+{}", app.hits.footer_hidden.len())), "{bar}");
    assert!(!app.hits.footer_hidden.is_empty() && !app.hits.footer_hints.is_empty());
    // A hint shown: its click runs it (a new tab here).
    let (place, _) = *app
        .hits
        .footer_hints
        .iter()
        .find(|(_, c)| *c == Command::Action(Action::NewTab))
        .unwrap_or_else(|| panic!("{bar}"));
    let tabs = app.tabs.len();
    click(&mut app, place.x + 1, place.y);
    assert_eq!(app.tabs.len(), tabs + 1);
    // Not kept with what's picked from menus and the palette.
    assert!(!app.recently_run(Command::Action(Action::NewTab)));
    // A double click's second runs nothing more.
    render(&mut app, 90, 24);
    let place = app.hits.footer_hints.iter().find(|(_, c)| *c == Command::Action(Action::NewTab)).unwrap().0;
    let text = app.hits.editor_text;
    click(&mut app, text.x, text.y);
    click(&mut app, place.x + 1, place.y);
    click(&mut app, place.x + 1, place.y);
    assert_eq!(app.tabs.len(), tabs + 2);
    // A right click runs nothing.
    render(&mut app, 90, 24);
    app.handle_mouse(crossterm::event::MouseEvent {
        kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Right),
        column: place.x + 1,
        row: place.y,
        modifiers: KeyModifiers::NONE,
    });
    assert_eq!(app.tabs.len(), tabs + 2);
    app.popups.menu = None;

    // `⋯`: the hidden ones, in a menu above the bar.
    let screen = render(&mut app, 90, 24);
    let hidden = app.hits.footer_hidden.clone();
    let more = app.hits.footer_more;
    click(&mut app, more.x + 1, more.y);
    let menu = app.popups.menu.as_ref().unwrap_or_else(|| panic!("{screen}"));
    assert_eq!(menu.items.iter().map(|i| i.command).collect::<Vec<_>>(), hidden);
    let screen = render(&mut app, 90, 24);
    assert!(app.hits.menu.bottom() <= more.y, "above the bar: {screen}");
    // A new size closes it: the `⋯` it rose from is gone or moved.
    app.resized();
    assert!(app.popups.menu.is_none());
    let wide = render(&mut app, 240, 24);
    assert!(!wide.contains("More keys") && !wide.lines().last().unwrap().contains('⋯'), "{wide}");
    render(&mut app, 90, 24);
    click(&mut app, text.x, text.y);
    click(&mut app, more.x + 1, more.y);
    let screen = render(&mut app, 90, 24);
    assert!(screen.contains("More keys"), "{screen}");
    // A click on one of them runs it.
    let (row, _) = *app.hits.menu_rows.iter().find(|(_, i)| hidden[*i] == Command::Action(Action::Explain)).unwrap();
    let menu_x = app.hits.menu.x;
    click(&mut app, menu_x + 2, row);
    assert!(app.popups.menu.is_none());
}

/// A footer hint is a click away, like its key: a step through the history
/// goes on with each click, even two quick ones; `⋯` opens again right
/// after its menu was closed.
#[test]
fn quick_clicks_on_the_status_bars_hints() {
    use crate::app::commands::Command;
    use crate::config::keys::Action;
    let click = |app: &mut App, x: u16, y: u16| {
        app.handle_mouse(crossterm::event::MouseEvent {
            kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
            column: x,
            row: y,
            modifiers: KeyModifiers::NONE,
        });
    };
    let (mut app, _dir) = query_app();
    app.settings.hints = crate::config::settings::Hints::Full;
    app.notes.status.clear();
    app.focus = Focus::Editor;
    for sql in ["select 1", "select 2", "select 3"] {
        app.push_history_for_tests(sql);
    }
    render(&mut app, 240, 24);
    let history = app.hits.footer_hints.iter().find(|(_, c)| *c == Command::Action(Action::HistoryPrev)).unwrap().0;
    click(&mut app, history.x + 1, history.y);
    app.notes.status.clear();
    render(&mut app, 240, 24);
    click(&mut app, history.x + 1, history.y);
    assert_eq!(app.tab.editor.text(), "select 2", "two quick clicks, two steps");

    app.notes.status.clear();
    render(&mut app, 90, 24);
    let more = app.hits.footer_more;
    click(&mut app, more.x + 1, more.y);
    assert!(app.popups.menu.is_some());
    click(&mut app, 0, 0);
    assert!(app.popups.menu.is_none());
    render(&mut app, 90, 24);
    click(&mut app, more.x + 1, more.y);
    assert!(app.popups.menu.is_some(), "opened again at once");
    app.popups.menu = None;
}

/// A Ctrl+K group's letters, before the window shows, come in a prefix
/// menu as Ctrl+W's: a small box above the status bar, the panes in sight.
/// ⌫ goes back to the window, `m` opens it whole.
#[test]
fn a_group_shows_its_letters_in_a_prefix_menu() {
    let (mut app, _dir) = query_app();
    app.focus = Focus::Editor;
    app.tab.editor.set_text("select 1");
    app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
    app.handle_key(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE));
    app.show_palette_menu();
    let screen = render(&mut app, 100, 24);
    assert!(screen.contains("CTRL+K E") && screen.contains("editor") && screen.contains("f  format SQL"), "{screen}");
    assert!(!screen.contains("Keys  Query") && screen.contains("select 1"), "the panes in sight:\n{screen}");
    assert!(screen.contains("m all commands"), "{screen}");
    assert_snapshot!("group_prefix_menu", screen);
    // Its letter runs it.
    app.handle_key(KeyEvent::new(KeyCode::Char('-'), KeyModifiers::NONE));
    assert!(app.popups.palette.is_none());
    assert!(app.tab.editor.text().starts_with("--"), "{}", app.tab.editor.text());
    // ⌫: back to Ctrl+K's letters, in the window.
    app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
    app.handle_key(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE));
    app.show_palette_menu();
    app.handle_key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
    let screen = render(&mut app, 100, 24);
    assert!(screen.contains("Keys  Query") && !screen.contains("CTRL+K E"), "{screen}");
    // `m`: the whole window.
    app.popups.palette = None;
    app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
    app.handle_key(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE));
    app.handle_key(KeyEvent::new(KeyCode::Char('m'), KeyModifiers::NONE));
    let screen = render(&mut app, 100, 24);
    assert!(screen.contains("Keys  Query"), "{screen}");
    // The window's keys (↓, Tab, Enter…) open it on the group, and only
    // that: Enter in the transaction's runs nothing unseen.
    app.popups.palette = None;
    app.connection.txn = TxnState::Open;
    app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
    app.handle_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
    app.show_palette_menu();
    app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    let palette = app.popups.palette.as_ref().expect("still open, as the window");
    assert!(palette.prefix_menu().is_none() && palette.group() == Some('x') && palette.menu_shown());
    assert_eq!(app.connection.txn, TxnState::Open, "nothing committed");
    assert!(app.popups.confirm.is_none());
    app.popups.palette = None;
    app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
    app.handle_key(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE));
    app.show_palette_menu();
    app.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    let palette = app.popups.palette.as_ref().unwrap();
    assert!(palette.prefix_menu().is_none() && palette.group() == Some('e') && !palette.searching());
    let screen = render(&mut app, 100, 24);
    assert!(screen.contains("Keys  Query") && screen.contains("Editor"), "{screen}");
    // A click closes the prefix menu and goes on to what's under it.
    app.popups.palette = None;
    app.focus = Focus::Results;
    app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
    app.handle_key(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE));
    app.show_palette_menu();
    let _ = render(&mut app, 100, 24);
    let r = app.hits.editor;
    app.handle_mouse(crossterm::event::MouseEvent {
        kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
        column: r.x + 4,
        row: r.y + 2,
        modifiers: KeyModifiers::NONE,
    });
    assert!(app.popups.palette.is_none());
    assert_eq!(app.focus, Focus::Editor, "the click reached the editor");
    // Once the window shows, a group opens beside its item there, as before.
    app.popups.palette = None;
    app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
    app.show_palette_menu();
    app.handle_key(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE));
    assert_eq!(app.popups.palette.as_ref().and_then(crate::app::query_screen::palette::Palette::prefix_menu), None);
}
