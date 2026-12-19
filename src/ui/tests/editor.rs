use super::*;

#[test]
fn a_hint_says_its_line_and_a_click_goes_there() {
    let (mut app, _dir) = query_app();
    // "where" on line 3, while the cursor is on line 1.
    app.tab.syntax_hint = Some(SyntaxHint {
        message: "Unknown column".into(),
        offset: Some(34),
        len: Some(5),
        source: HintSource::Server,
        nth: None,
    });
    app.tab.editor.set_cursor((0, 0));
    let screen = render(&mut app, 100, 30);
    assert!(screen.contains("SERVER line 3  Unknown column"), "{screen}");
    let at = app.hits.syntax_hint;
    app.focus = Focus::Results;
    app.handle_mouse(crossterm::event::MouseEvent {
        kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
        column: at.x + 3,
        row: at.y,
        modifiers: KeyModifiers::NONE,
    });
    assert_eq!((app.focus, app.tab.editor.cursor_row, app.tab.editor.cursor_col), (Focus::Editor, 2, 0));
}

#[test]
fn the_active_tabs_line_joins_the_panes_border() {
    let (mut app, _dir) = query_app();
    app.panes.schema_visible = false;
    app.handle_key(KeyEvent::new(KeyCode::Char('t'), KeyModifiers::CONTROL));
    let screen = render(&mut app, 70, 16);
    let lines: Vec<&str> = screen.lines().collect();
    // Second tab active: the separator before it is thick, joined above.
    let tabs = lines.iter().position(|l| l.contains('┃')).unwrap_or_else(|| panic!("{screen}"));
    let x = lines[tabs].chars().position(|c| c == '┃').unwrap();
    assert!(x > 1, "the second tab's line, not the pane's border: {screen}");
    assert_eq!(lines[tabs - 1].chars().nth(x), Some('┰'), "{screen}");
    // And the line on its right.
    let right = lines[tabs].chars().skip(x + 1).position(|c| c == '┃' || c == '│').unwrap() + x + 1;
    assert_eq!(lines[tabs].chars().nth(right), Some('┃'), "{screen}");
    assert_eq!(lines[tabs - 1].chars().nth(right), Some('┰'), "{screen}");
}

#[test]
fn lint_warning_names_its_rule() {
    let (mut app, _dir) = query_app();
    app.tab.editor.set_text("select * from users\nwhere note = null;");
    app.tab.syntax_hint =
        crate::sql::lint::lints(&crate::sql::parse::parse(&app.tab.editor.text(), app.engine()), "").into_iter().next();
    assert_snapshot!(render(&mut app, 160, 14));
}

#[test]
fn the_footer_says_which_statement_f6_runs() {
    let (mut app, _dir) = query_app();
    app.tab.editor.set_text("select 1;\nselect ';' as semi;\n\nselect 3");
    app.tab.editor.set_cursor((1, 3));
    assert_snapshot!(render(&mut app, 100, 24));
    // A blank line goes with the statement before it, as F6 picks it.
    app.tab.editor.set_cursor((2, 0));
    assert!(render(&mut app, 100, 24).contains("stmt 2/3"));
    // F6 runs a selection instead, and one statement needs no count.
    app.tab.editor.select_all();
    assert!(!render(&mut app, 100, 24).contains("stmt "));
    app.tab.editor.set_text("select 1;");
    assert!(!render(&mut app, 100, 24).contains("stmt "));
}

#[test]
fn completion_popup() {
    let (mut app, _dir) = query_app();
    app.tab.editor.set_text("select em");
    let cand = |label: &str, kind, detail: &str| Candidate {
        label: label.into(),
        insert: label.into(),
        kind,
        detail: detail.into(),
    };
    app.popups.completion = Some(Completion {
        items: vec![
            cand("email", CandKind::Column, "text · users"),
            cand("employee_id", CandKind::Column, "integer · orders"),
            cand("employees", CandKind::Table, "table"),
        ],
        selected: 1,
        prefix_len: 2,
    });
    assert_snapshot!(render(&mut app, 80, 20));
}

#[test]
fn command_palette_and_find_bar() {
    let (mut app, _dir) = query_app();
    app.handle_key(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL));
    for c in "id".chars() {
        app.handle_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
    }
    app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
    for c in "trab".chars() {
        app.handle_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
    }
    assert_snapshot!(render(&mut app, 100, 28));
}

#[test]
fn the_active_tab_shows_its_whole_name_and_stays_in_sight() {
    let (mut app, _dir) = query_app();
    let press = |app: &mut App, code, modifiers| app.handle_key(KeyEvent::new(code, modifiers));
    for _ in 2..=12 {
        press(&mut app, KeyCode::Char('t'), KeyModifiers::CONTROL);
    }
    for (i, tab) in app.tabs.iter_mut().enumerate().skip(1) {
        tab.name = format!("monthly revenue report {}", i + 1);
    }
    for _ in 0..3 {
        app.press_leader("[");
    }
    assert_eq!(app.active_tab, 8);
    // Tabs after it that don't fit are said too, and the `+` stays.
    let screen = render(&mut app, 105, 24);
    let row = screen.lines().nth(2).unwrap();
    assert!(row.contains("›") && row.contains(" + "), "{row}");
    assert!(app.hits.new_tab.is_some());
    // There its 24 columns of name don't fit beside "‹8", "›3" and the `+`
    // (40 columns of tabs): cut. With 10 more, whole.
    assert!(row.contains("monthly revenue report…"), "{row}");
    let screen = render(&mut app, 120, 24);
    let row = screen.lines().nth(2).unwrap();
    assert!(row.contains("monthly revenue report 9") && row.contains(" + "), "the active tab's name, whole: {row}");
    // Many tabs: the others squeezed, those before it cut from the start.
    for _ in 0..3 {
        app.press_leader("]");
    }
    let screen = render(&mut app, 160, 24);
    let tabs = screen.lines().nth(2).unwrap();
    assert!(tabs.contains("monthly revenue report 12"), "{tabs}");
    assert!(tabs.contains("‹"), "says some are left out: {tabs}");
    // Clicking a tab still picks the one drawn there.
    let hit = app.hits.tabs.iter().find(|(_, _, i)| *i == 10).copied().unwrap();
    app.handle_mouse(crossterm::event::MouseEvent {
        kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
        column: hit.0 + 1,
        row: app.hits.tabs_y,
        modifiers: KeyModifiers::NONE,
    });
    assert_eq!(app.active_tab, 10);
    // "‹N": every tab, in the list to search and pick from.
    let _ = render(&mut app, 110, 24);
    let (start, _) = app.hits.tab_more[0];
    app.handle_mouse(crossterm::event::MouseEvent {
        kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
        column: start,
        row: app.hits.tabs_y,
        modifiers: KeyModifiers::NONE,
    });
    assert!(
        app.popups.palette.as_ref().is_some_and(crate::app::query_screen::palette::Palette::tabs_only),
        "the tab list"
    );
    assert_eq!(app.active_tab, 10, "no tab picked yet");
    app.popups.palette = None;
    // Even with wide names and a left line after "‹N", a narrow row keeps
    // the active tab and `+`.
    let active = app.active_tab;
    app.tabs[active].saved_id = Some("changed".into());
    app.tab.editor.set_text("select 1;");
    for name in ["x".repeat(60), "月次売上レポート".repeat(6)] {
        app.tabs[active].name = name;
        for width in [40, 50, 70, 90] {
            let screen = render(&mut app, width, 24);
            let row = screen.lines().nth(2).unwrap();
            assert!(row.contains(" + ") && app.hits.new_tab.is_some(), "the + in sight at {width}: {row}");
            assert!(!row.contains(" ! "), "tabs don't show dirty-state markers: {row}");
            assert!(app.hits.tabs.iter().any(|(_, _, i)| *i == active), "the active tab at {width}: {row}");
        }
    }
}

#[test]
fn the_statement_zoom_shows_the_statement_alone() {
    let (mut app, _dir) = query_app();
    app.tab.editor.set_text("select 1;\n\nselect id,\n  name\nfrom t;\n\nselect 3;");
    app.tab.editor.set_cursor((3, 2));
    app.panes.statement_zoom = true;
    let screen = render(&mut app, 110, 30);
    assert!(screen.contains("THE STATEMENT ALONE"), "{screen}");
    assert!(screen.contains("3  select id,") && screen.contains("5  from t;"), "{screen}");
    assert!(!screen.contains("select 1;") && !screen.contains("select 3;"), "only it: {screen}");
    assert!(screen.contains("QUERY RESULT"), "the results under it: {screen}");
}

#[test]
fn ctrl_k_menu_shows_its_letters_by_group() {
    let (mut app, _dir) = query_app();
    app.panes.schema_visible = true;
    app.focus = Focus::Schema;
    app.notes.status.clear();
    let screen = render(&mut app, 90, 30);
    assert!(
        !screen.contains("^K  commands") && screen.contains("F1  all keys") && !screen.contains("REFRESH"),
        "minimal hints, no pane footer:\n{screen}"
    );
    // Ctrl+K's menu here (Space opens it in the navigator too).
    app.handle_key(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE));
    app.show_palette_menu();
    keys_tab(&mut app);
    let screen = render(&mut app, 90, 30);
    assert!(screen.contains("TRANSACTION") && screen.contains("x  transaction ►"), "{screen}");
    // The pane's own keys are in its menu, not here.
    assert!(!screen.contains("REFRESH") && screen.contains("m  the menu now"), "{screen}");
    // The groups are there from everywhere, by their letters.
    assert!(screen.contains("e  editor ►") && screen.contains("t  tab ►"), "{screen}");
    assert_snapshot!(screen);
    // A group's letter, then its own, runs the action.
    app.handle_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
    app.handle_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
    assert!(app.popups.tx_picker.is_some() && app.popups.palette.is_none());
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    // Anything else (or `/`) searches every command.
    app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
    for c in "/export".chars() {
        app.handle_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
    }
    let screen = render(&mut app, 90, 30);
    assert!(screen.contains("COMMANDS") && screen.contains("Export the rows shown as CSV"), "{screen}");
    // From the editor, its own keys are there.
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    app.panes.zoomed = false;
    app.focus = Focus::Editor;
    app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
    app.show_palette_menu();
    keys_tab(&mut app);
    let screen = render(&mut app, 90, 30);
    assert!(
        screen.contains("e  editor ►")
            && screen.contains("explain analyze")
            && screen.contains("t  tab ►")
            && screen.contains("x  transaction ►"),
        "{screen}"
    );
    // In the transaction's group commit and roll back keep their places,
    // dimmed with no transaction.
    app.handle_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
    let screen = render(&mut app, 90, 30);
    assert!(screen.contains("c  commit") && screen.contains("r  roll back") && screen.contains("x  mode"), "{screen}");
    app.connection.txn = TxnState::Open;
    let screen = render(&mut app, 90, 30);
    assert!(screen.contains("c  commit") && screen.contains("r  roll back"), "{screen}");
}

#[test]
fn run_buttons_sit_right_of_the_tabs_and_click() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let (mut app, _dir) = query_app();
    app.focus = Focus::Results;
    app.notes.status.clear();
    let screen = render(&mut app, 120, 20);
    assert!(screen.contains("F5 Run") && !screen.contains("▶") && screen.contains("F7 Explain"), "{screen}");
    let &(x, _, action) = app.hits.run_buttons.first().unwrap();
    assert_eq!(action, crate::config::keys::Action::Run);
    app.handle_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: x + 1,
        row: app.hits.tabs_y,
        modifiers: KeyModifiers::NONE,
    });
    // It ran (here: there's no database behind the test connection).
    assert_eq!(app.focus, Focus::Editor);
    let note = app.notes.editor_note.as_deref().unwrap_or_default();
    assert!(note.contains("connect"), "in the editor's footer: {note}");
}

#[test]
fn the_write_mode_is_one_word_and_a_click_picks_another() {
    let click = |app: &mut App, x: u16, y: u16| {
        app.handle_mouse(crossterm::event::MouseEvent {
            kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
            column: x,
            row: y,
            modifiers: KeyModifiers::NONE,
        });
        render(app, 120, 30)
    };
    use crate::app::TxMode;
    let (mut app, _dir) = query_app();
    app.focus = Focus::Editor;
    render(&mut app, 120, 30);

    // Only the current mode: the others are in the picker.
    let screen = render(&mut app, 120, 30);
    assert!(screen.contains("auto-commit") && !screen.contains(TxMode::Manual.short()), "{screen}");
    // A click on it opens the picker, changing nothing yet; the row stays.
    let modes = app.hits.tx_mode;
    let height = app.panes.editor_height;
    click(&mut app, modes.x + 1, modes.y);
    assert_eq!(app.popups.tx_picker, Some(TxMode::AutoCommit));
    assert_eq!(app.connection.tx_mode, TxMode::AutoCommit);
    assert_eq!((app.hits.tx_mode.y, app.panes.editor_height), (modes.y, height));
    // Its second row picks manual, said in the row.
    let picker = app.hits.tx_picker;
    let screen = click(&mut app, picker.x + 2, picker.y + 2);
    assert!(app.popups.tx_picker.is_none());
    assert_eq!(app.connection.tx_mode, TxMode::Manual);
    assert!(screen.contains(TxMode::Manual.short()), "{screen}");

    // The picker's key is with the key hints, not after the mode; a click
    // on the mode opens every mode's explanation, keeping the mode.
    // (Hints are said while no message is.)
    app.notes.status.clear();
    let bar = render(&mut app, 120, 30).lines().last().unwrap().to_string();
    assert!(bar.contains("manual  ") && bar.contains("^K x x  transaction"), "{bar}");
    let modes = app.hits.tx_mode;
    let screen = click(&mut app, modes.x + 1, modes.y);
    assert_eq!(app.popups.tx_picker, Some(TxMode::Manual));
    assert_eq!(app.connection.tx_mode, TxMode::Manual);
    for mode in TxMode::ALL {
        assert!(screen.contains(mode.explain()), "{}: {screen}", mode.label());
    }
    // A click outside closes it, keeping the mode.
    click(&mut app, 0, 0);
    assert!(app.popups.tx_picker.is_none());
    assert_eq!(app.connection.tx_mode, TxMode::Manual);
    // A click on a row picks that mode; on its border, nothing happens.
    click(&mut app, modes.x + 1, modes.y);
    let picker = app.hits.tx_picker;
    click(&mut app, picker.x + 2, picker.y);
    assert!(app.popups.tx_picker.is_some(), "the border");
    click(&mut app, picker.x + 2, picker.y + 3);
    assert!(app.popups.tx_picker.is_none());
    assert_eq!(app.connection.tx_mode, TxMode::RollbackOnly);

    // Read-only has no modes to pick: neither the mode nor its key.
    app.connection.mode = ConnectionMode::ReadOnly;
    let screen = render(&mut app, 120, 30);
    assert_eq!(app.hits.tx_mode.width, 0);
    assert!(!screen.lines().last().unwrap().contains("^K x"), "{screen}");
}

#[test]
fn a_long_message_is_cut_and_opens_whole() {
    let click = |app: &mut App, r: ratatui::layout::Rect| {
        app.handle_mouse(crossterm::event::MouseEvent {
            kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
            column: r.x + 1,
            row: r.y,
            modifiers: KeyModifiers::NONE,
        });
    };
    let long = format!("Refused because {} the end", "this is a very long reason ".repeat(12));
    let (mut app, _dir) = query_app();
    app.notes.log.clear();
    app.notes.status.clear();
    app.focus = Focus::Editor;
    app.notes.editor_note = Some(long.clone());
    let screen = render(&mut app, 120, 30);
    let row = screen.lines().find(|l| l.contains("Refused because")).unwrap_or_else(|| panic!("{screen}"));
    assert!(row.contains('…') && !row.contains("the end"), "{row}");

    // A click opens it whole.
    let note = app.hits.editor_note;
    click(&mut app, note);
    assert!(app.popups.cell_view.as_ref().is_some_and(|v| v.text.contains(&long)));
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert!(app.popups.cell_view.is_none());

    // Ctrl+K Space: the list, the newest first, each once.
    let said =
        |text: &str| crate::app::Message { time: "10:00:00".into(), text: text.into(), is_error: false, at: None };
    app.notes.log = vec![said("older"), said("newer")];
    app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
    app.handle_key(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE));
    let text = app.popups.cell_view.as_ref().map(|v| v.text.clone()).unwrap_or_default();
    assert_eq!(text, "10:00:00  newer\n\n10:00:00  older");
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));

    // A logged message on show isn't listed twice.
    app.notes.editor_note = Some("newer".into());
    render(&mut app, 120, 30);
    let note = app.hits.editor_note;
    click(&mut app, note);
    assert_eq!(app.popups.cell_view.as_ref().map(|v| v.text.matches("newer").count()), Some(1));
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));

    // In the results' footer too, first, though it isn't in the list.
    app.focus = Focus::Results;
    app.notes.results_note = Some((long.clone(), true));
    let screen = render(&mut app, 120, 30);
    assert!(screen.contains("Refused because") && screen.contains('…'), "{screen}");
    let note = app.hits.results_note;
    click(&mut app, note);
    assert!(app.popups.cell_view.as_ref().is_some_and(|v| v.text.starts_with(&long)));
}

#[test]
fn where_no_message_shows_there_is_nothing_to_click_and_the_popup_says_so() {
    let (mut app, _dir) = query_app();
    app.focus = Focus::Editor;
    app.notes.log.clear();
    app.notes.editor_note = None;
    app.notes.results_note = None;
    app.notes.status.clear();
    render(&mut app, 120, 30);
    assert_eq!((app.hits.editor_note.width, app.hits.results_note.width), (0, 0));
    // Nothing said yet: the key still answers.
    app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
    app.handle_key(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE));
    let view = app.popups.cell_view.as_ref().expect("the messages");
    assert_eq!((view.title.as_str(), view.text.as_str()), (t!("results.messages"), t!("results.no_messages")));
}

#[test]
fn space_typed_in_the_editor_is_a_space_with_a_message_showing() {
    let (mut app, _dir) = query_app();
    app.focus = Focus::Editor;
    app.tab.editor.set_text("");
    app.notes.editor_note = Some("Something".into());
    app.handle_key(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE));
    assert!(app.popups.cell_view.is_none());
    assert_eq!(app.tab.editor.text(), " ");
}

#[test]
fn picking_a_mode_by_key_is_quiet_too_and_what_stops_a_change_still_says_why() {
    use crate::app::TxMode;
    let (mut app, _dir) = query_app();
    app.focus = Focus::Editor;
    app.notes.status.clear();
    for key in [
        KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL),
        KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE),
        KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE),
        KeyEvent::new(KeyCode::Char('r'), KeyModifiers::NONE),
    ] {
        app.handle_key(key);
    }
    assert_eq!(app.connection.tx_mode, TxMode::RollbackOnly);
    assert!(app.notes.editor_note.is_none() && app.notes.status.is_empty());

    // Read-only: no mode in the status bar (its badge says it), and the
    // picker's key changes nothing, saying why.
    app.connection.mode = ConnectionMode::ReadOnly;
    render(&mut app, 120, 30);
    assert_eq!(app.hits.tx_mode.width, 0);
    app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
    app.handle_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
    app.handle_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
    assert_eq!(app.connection.tx_mode, TxMode::RollbackOnly);
    assert_eq!(app.notes.editor_note.as_deref(), Some(t!("review.read_only")));
    assert!(app.notes.editor_note_is_error);
}

#[test]
fn ctrl_k_lists_the_tabs_and_finds_them_by_name() {
    let (mut app, _dir) = query_app();
    app.focus = Focus::Results;
    app.handle_key(KeyEvent::new(KeyCode::Char('t'), KeyModifiers::CONTROL));
    assert_eq!(app.active_tab, 1);
    app.focus = Focus::Results;
    let first = app.tabs[0].name.clone();
    app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
    app.show_palette_menu();
    keys_tab(&mut app);
    let screen = render(&mut app, 100, 40);
    assert!(screen.contains("TABS") && screen.contains("(this one)") && screen.contains(&first), "{screen}");
    assert_snapshot!(screen);
    // The number switches.
    app.handle_key(KeyEvent::new(KeyCode::Char('1'), KeyModifiers::NONE));
    assert!(app.active_tab == 0 && app.popups.palette.is_none());
    // Searching finds the other tab by name.
    app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
    app.handle_key(KeyEvent::new(KeyCode::Char('/'), KeyModifiers::NONE));
    for c in format!("switch to tab: {}", app.tabs[1].name).chars() {
        app.handle_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
    }
    app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert_eq!(app.active_tab, 1);
}

#[test]
fn the_tab_browser_marks_a_changed_library_query_as_edited() {
    let (mut app, _dir) = query_app();
    let saved_id = app.library.add("saved query", "select original").unwrap();
    app.tabs[app.active_tab].saved_id = Some(saved_id);
    app.tab.editor.set_text("select changed");
    app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
    app.handle_key(KeyEvent::new(KeyCode::Char('g'), KeyModifiers::NONE));
    let screen = render(&mut app, 100, 30);
    assert!(screen.contains("Query 1") && screen.contains("edited"), "{screen}");
    assert_snapshot!(screen);
}

#[test]
fn clicking_the_editor_tabs_focuses_the_editor() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let click = |kind, x, y| MouseEvent { kind, column: x, row: y, modifiers: KeyModifiers::NONE };
    let (mut app, _dir) = query_app();
    // Even while a query runs (the tab can't be switched then).
    app.tab.run.executing = true;
    let _ = render(&mut app, 110, 26);
    let (tab, y) = (app.hits.tabs[0].0 + 2, app.hits.tabs_y);
    app.focus = Focus::Results;
    app.handle_mouse(click(MouseEventKind::Down(MouseButton::Left), tab, y));
    assert_eq!(app.focus, Focus::Editor);
    // A right-click there opens the editor's menu, not the results'.
    app.focus = Focus::Results;
    app.handle_mouse(click(MouseEventKind::Down(MouseButton::Right), tab, y));
    assert_eq!(app.popups.menu.as_ref().map(|m| m.title), Some("EDITOR"));
}

/// Questions for the model are drawn in the accent, a block one on every
/// line it spans, from the highlighting alone; a look-alike in a string,
/// after code or inside a plain block comment isn't.
#[test]
fn questions_in_the_editor_are_drawn_in_the_accent() {
    let (mut app, _dir) = query_app();
    app.tab.editor.set_text(
        "-- ? alpha\nSELECT '-- ? beta';\nSELECT 1; -- ? gamma\n/*? delta\n   epsilon */\n/* plain\n-- ? zeta\n*/",
    );
    app.tab.editor.set_cursor((0, 0));
    let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();
    terminal.draw(|f| draw(f, &mut app)).unwrap();
    let buffer = terminal.backend().buffer().clone();
    let accent = crate::ui::theme().accent;
    let colour_of = |word: &str| {
        let width = buffer.area.width;
        let text: Vec<String> = (0..buffer.area.height)
            .map(|y| (0..width).map(|x| buffer[(x, y)].symbol().to_string()).collect())
            .collect();
        let (y, line) = text
            .iter()
            .enumerate()
            .find(|(_, l)| l.contains(word))
            .unwrap_or_else(|| panic!("{word}: {}", text.join("\n")));
        let x = line[..line.find(word).unwrap()].chars().count();
        buffer[(u16::try_from(x).unwrap(), u16::try_from(y).unwrap())].fg
    };
    for word in ["alpha", "delta", "epsilon"] {
        assert_eq!(colour_of(word), accent, "{word}");
    }
    for word in ["beta", "gamma", "zeta"] {
        assert_ne!(colour_of(word), accent, "{word}");
    }
    // A block question opened above the rows in sight: still one.
    app.tab.editor.set_text(&format!("/*? a long one\n{}omega */\nSELECT 2;", "more of it\n".repeat(60)));
    app.tab.editor.set_cursor((61, 0));
    terminal.draw(|f| draw(f, &mut app)).unwrap();
    let buffer = terminal.backend().buffer().clone();
    let at = |word: &str| {
        (0..buffer.area.height).find_map(|y| {
            let line: String = (0..buffer.area.width).map(|x| buffer[(x, y)].symbol().to_string()).collect();
            let x = line.find(word).map(|i| line[..i].chars().count())?;
            Some(buffer[(u16::try_from(x).unwrap(), y)].fg)
        })
    };
    assert_eq!(at("omega"), Some(accent));
    assert_ne!(at("SELECT 2"), Some(accent));
}

/// The footer says a problem only while the cursor is in its statement:
/// after running the next one, the error about the one before isn't shown
/// as if it were about what just ran (its mark stays in the text).
#[test]
fn the_footer_says_only_the_cursors_statements_problem() {
    let (mut app, _dir) = query_app();
    app.tab.editor.set_text("select * from nope;\nselect * from users;");
    app.tab.syntax_hint = Some(SyntaxHint {
        message: "Table 'shop.nope' doesn't exist".into(),
        offset: Some(14),
        len: Some(4),
        source: HintSource::Server,
        nth: None,
    });
    let footer = |app: &mut App| render(app, 100, 20);
    app.tab.editor.set_cursor((0, 3));
    assert!(footer(&mut app).contains("SERVER line 1"), "{}", footer(&mut app));
    app.tab.editor.set_cursor((1, 3));
    assert!(!footer(&mut app).contains("SERVER"), "{}", footer(&mut app));
}

/// The transaction is the connection's: in the status bar, after it, seen
/// whatever pane is shown (the results zoomed too). Labelled where there's
/// room and nothing's said; beside a message only if both fit whole (an
/// open transaction always); under 80 columns F1 keeps its place.
#[test]
fn the_transaction_is_in_the_status_bar_whatever_pane_shows() {
    let (mut app, _dir) = query_app();
    app.notes.status.clear();
    let bar = |app: &mut App, width| render(app, width, 24).lines().last().unwrap().to_string();
    // The picker's key with the key hints, before F1.
    let wide = bar(&mut app, 120);
    assert!(wide.contains("Transaction: auto-commit  ") && wide.contains("^K x x  transaction   F1"), "{wide}");
    let narrow = bar(&mut app, 90);
    assert!(narrow.contains("auto-commit") && !narrow.contains("Transaction:"), "{narrow}");
    let tiny = bar(&mut app, 70);
    assert!(tiny.contains("F1") && !tiny.contains("auto-commit"), "{tiny}");
    // Not in the editor's footer any more.
    let screen = render(&mut app, 120, 24);
    assert_eq!(screen.matches("auto-commit").count(), 1, "{screen}");
    // The results zoomed: still there.
    app.focus = Focus::Results;
    app.panes.zoomed = true;
    assert!(bar(&mut app, 120).contains("auto-commit"));
    // A message: beside it unlabelled while both fit; a long one gets the
    // room; an open transaction stays.
    app.notes.status = "Saved".into();
    let said = bar(&mut app, 120);
    assert!(said.contains("Saved") && said.contains("auto-commit") && !said.contains("Transaction:"), "{said}");
    app.notes.status = format!("Saved {}", "and more ".repeat(8));
    let long = bar(&mut app, 100);
    assert!(long.contains("and more and more") && !long.contains("auto-commit"), "{long}");
    app.notes.status = "Saved".into();
    app.connection.txn = TxnState::Open;
    let open = bar(&mut app, 90);
    assert!(open.contains("● uncommitted · ^K x c commit · ^K x r undo") && open.contains("Saved"), "{open}");
}

/// In Lithuanian the modes agree with *transakcija*: the status bar says
/// "Transakcija: automatinė", then the one picked.
#[test]
fn the_lithuanian_modes_agree_with_transakcija() {
    use crate::app::TxMode;
    let _language = crate::i18n::on_this_thread("lt");
    let (mut app, _dir) = query_app();
    app.focus = Focus::Editor;
    app.notes.status.clear();
    let screen = render(&mut app, 120, 30);
    assert!(screen.contains("Transakcija: automatinė"), "{screen}");
    for (mode, word) in [(TxMode::Manual, "rankinė"), (TxMode::RollbackOnly, "visada atšaukiama")] {
        app.connection.tx_mode = mode;
        let screen = render(&mut app, 120, 30);
        assert!(screen.contains(word), "{screen}");
    }
}

/// An open sandbox is said in the status bar, with how to see it: its
/// steps in orange, whatever pane is shown.
#[test]
fn an_open_sandbox_is_said_in_the_status_bar() {
    let (mut app, _dir) = query_app();
    let step = |i: usize| crate::app::SandboxStep {
        sql: format!("update orders set status = 'shipped' where id = {i}"),
        tables: vec!["orders".into()],
        rows: 1,
        ddl: false,
    };
    app.connection.sandbox = Some(crate::app::Sandbox::for_tests((1..=2).map(step).collect()));
    app.connection.txn = TxnState::Open;
    app.focus = Focus::Results;
    app.panes.zoomed = true;
    let bar = render(&mut app, 140, 24).lines().last().unwrap().to_string();
    assert!(bar.contains("● SANDBOX · 2 steps · ^K x x to see, undo or end it"), "{bar}");
}

/// The idle transaction mode never pushes F1 off the bar: with a long host
/// and AI on at 80 columns it gives way; with room, it's there.
#[test]
fn the_transaction_mode_leaves_f1_its_place() {
    let (mut app, _dir) = query_app();
    app.notes.status.clear();
    let model: podelis_ai::models::ModelConfig = toml::from_str(
        "name = \"claude-opus\"\napi = \"anthropic\"\nmodel = \"claude-opus-5-5\"\nurl = \"http://localhost:11434\"",
    )
    .unwrap();
    app.settings.models = vec![model];
    app.connection.form.host = "replica-07.billing.eu-west-1.internal.example.com".into();
    let bar = render(&mut app, 80, 24).lines().last().unwrap().to_string();
    assert!(bar.contains("F1") && !bar.contains("auto-commit"), "{bar}");
    app.connection.form.host = "db".into();
    app.settings.models.clear();
    let bar = render(&mut app, 80, 24).lines().last().unwrap().to_string();
    assert!(bar.contains("F1") && bar.contains("auto-commit"), "{bar}");
}
