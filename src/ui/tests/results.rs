use super::*;

#[test]
fn query_screen_with_results_sort_and_filter() {
    let (mut app, _dir) = query_app();
    app.focus = Focus::Results;
    for c in ['s', 's', '/', 'c', 'l', 'e', 'o'] {
        app.handle_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
    }
    app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    app.tab.syntax_hint = Some(SyntaxHint {
        message: "relation \"users\" does not exist".into(),
        offset: Some(28),
        len: Some(5),
        source: HintSource::Server,
        nth: None,
    });
    assert_snapshot!(render(&mut app, 90, 20));
}

#[test]
fn results_one_column_per_line() {
    let (mut app, _dir) = query_app();
    app.focus = Focus::Results;
    let press = |app: &mut App, code| app.handle_key(KeyEvent::new(code, KeyModifiers::NONE));
    press(&mut app, KeyCode::Char('X'));
    assert!(app.tab.grid.vertical);
    let screen = render(&mut app, 100, 30);
    assert!(screen.contains("1. row") && screen.contains("email: ana@example.com"), "{screen}");
    // ↓ goes field by field, then on to the next row.
    for _ in 0..3 {
        press(&mut app, KeyCode::Down);
    }
    assert_eq!((app.tab.grid.table_state.selected(), app.tab.grid.selected_col), (Some(1), 0));
    press(&mut app, KeyCode::Up);
    assert_eq!((app.tab.grid.table_state.selected(), app.tab.grid.selected_col), (Some(0), 2));
    press(&mut app, KeyCode::PageDown);
    assert_eq!(app.tab.grid.table_state.selected(), Some(1));
    assert_snapshot!(render(&mut app, 70, 24));
    press(&mut app, KeyCode::Char('X'));
    assert!(!app.tab.grid.vertical);
}

#[test]
fn the_row_view_steps_to_the_next_row_with_arrows() {
    let (mut app, _dir) = query_app();
    app.focus = Focus::Results;
    let press = |app: &mut App, code| app.handle_key(KeyEvent::new(code, KeyModifiers::NONE));
    press(&mut app, KeyCode::Char('x'));
    let screen = render(&mut app, 100, 30);
    assert_eq!(app.popups.cell_view.as_ref().unwrap().title, "ROW 1 of 3");
    // Its keys are on a line of its own inside it, not the status bar.
    let lines: Vec<&str> = screen.lines().collect();
    let keys = lines.iter().position(|l| l.contains("↑↓ scroll, next row")).unwrap_or_else(|| panic!("{screen}"));
    assert!(lines[keys].contains("Esc close") && lines[keys + 1].contains('└'), "{screen}");
    assert!(!lines.last().unwrap().contains("next row"), "{screen}");
    // The row fits: ↓ is the next row, ↑ the one before.
    press(&mut app, KeyCode::Down);
    let screen = render(&mut app, 100, 30);
    assert!(screen.contains("ROW 2 of 3") && screen.contains("ben@example.com"), "{screen}");
    press(&mut app, KeyCode::Right);
    let _ = render(&mut app, 100, 30);
    press(&mut app, KeyCode::Down);
    assert_eq!(app.popups.cell_view.as_ref().unwrap().title, "ROW 3 of 3", "stays on the last row");
    press(&mut app, KeyCode::Up);
    assert_eq!(app.popups.cell_view.as_ref().unwrap().title, "ROW 2 of 3");
    // A row taller than the popup scrolls first.
    let _ = render(&mut app, 100, 9);
    assert!(app.popups.cell_view.as_ref().unwrap().max_scroll > 0);
    press(&mut app, KeyCode::Down);
    assert_eq!(app.popups.cell_view.as_ref().unwrap().title, "ROW 2 of 3");
    assert_eq!(app.popups.cell_view.as_ref().unwrap().scroll, 1);
}

#[test]
fn the_filter_shows_only_with_its_grid() {
    let (mut app, _dir) = query_app();
    app.focus = Focus::Results;
    let press = |app: &mut App, code| app.handle_key(KeyEvent::new(code, KeyModifiers::NONE));
    for code in [KeyCode::Char('/'), KeyCode::Char('a'), KeyCode::Char('n'), KeyCode::Enter] {
        press(&mut app, code);
    }
    assert!(render(&mut app, 100, 30).contains("filter: an"));
    press(&mut app, KeyCode::Char('2'));
    assert!(!render(&mut app, 100, 30).contains("filter:"), "not over MESSAGES");
    press(&mut app, KeyCode::Char('1'));
    assert!(render(&mut app, 100, 30).contains("filter: an"), "back with the rows");
}

#[test]
fn hidden_columns_show_in_the_footer() {
    let (mut app, _dir) = query_app();
    app.panes.schema_visible = false;
    let columns: Vec<String> = (0..30).map(|i| format!("column_{i}")).collect();
    let row: Vec<Option<String>> = (0..30).map(|i| Some(format!("value {i}"))).collect();
    let outcome = QueryOutcome {
        column_types: vec!["TEXT".into(); 30],
        columns,
        rows: vec![row],
        total_rows: 1,
        statements: 1,
        ..QueryOutcome::default()
    };
    app.show_results_for_tests(outcome);
    app.focus = Focus::Results;
    let screen = render(&mut app, 100, 20);
    assert!(screen.contains("cols 1–") && screen.contains("of 30 ▶"), "{screen}");
    app.handle_key(KeyEvent::new(KeyCode::Char('$'), KeyModifiers::NONE));
    let screen = render(&mut app, 100, 20);
    assert!(screen.contains("◀ cols") && screen.contains("–30 of 30") && screen.contains("column_29"), "{screen}");
}

#[test]
fn a_scripts_result_sets() {
    let (mut app, _dir) = query_app();
    let set = |statement: usize, column: &str, rows: usize| QueryOutcome {
        columns: vec![column.into()],
        column_types: vec!["INT4".into()],
        rows: (0..rows).map(|i| vec![Some(i.to_string())]).collect(),
        total_rows: rows as u64,
        statements: 3,
        statement,
        ..QueryOutcome::default()
    };
    let outcome = QueryOutcome { earlier: vec![set(1, "a", 1), set(2, "b", 2)], ..set(3, "c", 3) };
    app.show_results_for_tests(outcome);
    app.focus = Focus::Results;
    app.handle_key(KeyEvent::new(KeyCode::Char('>'), KeyModifiers::NONE));
    assert_snapshot!(render(&mut app, 90, 16));
}

#[test]
fn cell_view_popup() {
    let (mut app, _dir) = query_app();
    app.popups.cell_view = Some(CellView::new("note".into(), "{\n  \"vip\": true\n}".into()));
    assert_snapshot!(render(&mut app, 70, 16));
}

/// ↑↓ is offered only when there's more to see: on a value that fits,
/// they'd do nothing.
#[test]
fn a_value_that_fits_offers_no_scrolling() {
    let (mut app, _dir) = query_app();
    app.popups.cell_view = Some(CellView::new("name".into(), "AC/DC".into()));
    let screen = render(&mut app, 100, 30);
    assert!(!screen.contains("scroll"), "{screen}");
    app.popups.cell_view = Some(CellView::new("long".into(), "line\n".repeat(100)));
    let screen = render(&mut app, 100, 30);
    assert!(screen.contains("scroll"), "{screen}");
}

/// A text window's measures are kept between frames, and taken anew for
/// another text.
#[test]
fn a_text_windows_measures_are_kept_until_its_text_changes() {
    let (mut app, _dir) = query_app();
    app.popups.cell_view = Some(CellView::new("big".into(), "word ".repeat(2000)));
    render(&mut app, 120, 40);
    let measured = app.popups.cell_view.as_ref().unwrap().measured.expect("measured");
    assert!(measured.wrapped.is_some_and(|(_, lines)| lines > 50), "{measured:?}");
    render(&mut app, 120, 40);
    assert_eq!(app.popups.cell_view.as_ref().unwrap().measured, Some(measured));
    let view = app.popups.cell_view.as_mut().unwrap();
    view.set_text("short".into());
    assert!(view.measured.is_none());
    render(&mut app, 120, 40);
    let measured = app.popups.cell_view.as_ref().unwrap().measured.expect("measured");
    assert_eq!((measured.lines, measured.wrapped.map(|(_, l)| l)), (1, Some(1)));
}

#[test]
fn a_followed_rows_popover_says_it_opens_in_a_tab() {
    let (mut app, _dir) = query_app();
    app.popups.cell_view = Some(crate::app::CellView {
        follow: Some(("→ customers".into(), "SELECT * FROM customers WHERE id = 1;".into())),
        ..crate::app::CellView::new("→ customers · id = 1".into(), "id    1\nname  Ona\n".into())
    });
    let screen = render(&mut app, 110, 24);
    assert!(screen.contains("→ customers · id = 1") && screen.contains("name  Ona"), "{screen}");
    assert!(screen.contains("e open in a tab"), "{screen}");
}

#[test]
fn kept_results_and_the_statement_above_a_result() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let (mut app, _dir) = query_app();
    let one = || QueryOutcome {
        columns: vec!["id".into()],
        column_types: vec!["INT4".into()],
        rows: vec![vec![Some("1".into())]],
        total_rows: 1,
        statements: 1,
        ..QueryOutcome::default()
    };
    app.tab.editor.set_text("select 1;\nselect id, email, note\nfrom users\nwhere id < 4;");
    app.open_run_for_tests(0..9);
    app.show_results_for_tests(one());
    app.open_run_for_tests(10..app.tab.editor.text().len());
    app.show_results_for_tests(one());
    app.tab.runs[1].source.as_mut().unwrap().at = chrono::Local::now();
    app.focus = Focus::Results;
    let screen = render(&mut app, 140, 22);
    // The statement in its own row, the kept results' tabs under it.
    let lines: Vec<&str> = screen.lines().collect();
    let at = lines
        .iter()
        .position(|l| l.contains(" select id, email, note from users where id < 4;  l: 2–4"))
        .expect(&screen);
    assert!(lines[at + 1].contains(" #1  #2 "), "{screen}");
    // A click on #1 shows it; on the lines, its statement in the editor.
    let (x0, _, i) = app.hits.run_tabs[0];
    let click = |x, y| MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: x,
        row: y,
        modifiers: KeyModifiers::NONE,
    };
    app.handle_mouse(click(x0 + 1, app.hits.run_tabs_y.unwrap()));
    assert_eq!((i, app.tab.run_at), (0, 0));
    let screen = render(&mut app, 140, 22);
    assert!(screen.contains("select 1;  l: 1"), "{screen}");
    let source = app.hits.run_source;
    app.handle_mouse(click(source.x + source.width - 30, source.y));
    assert_eq!((app.focus, app.tab.editor.selected_text().as_deref()), (Focus::Editor, Some("select 1;")));
    // A run that failed says so where its result would be.
    app.open_run_for_tests(10..app.tab.editor.text().len());
    app.tab.run_error = Some("relation \"users\" does not exist".into());
    let screen = render(&mut app, 140, 22);
    assert!(screen.contains("The query failed:") && screen.contains("relation \"users\" does not exist"), "{screen}");
    assert!(screen.contains("Fix it in the editor"), "{screen}");
    // One whose link dropped (a new session open) has nothing to fix in
    // the SQL; one whose server doesn't answer, the network to check.
    app.tab.run_error = Some("connection lost; reconnected (any open transaction was lost): …".into());
    app.tab.run_error_cause = crate::app::ErrorCause::Reconnected;
    let screen = render(&mut app, 140, 22);
    assert!(screen.contains("The connection dropped, and a new session is open:"), "{screen}");
    assert!(screen.contains("Nothing to fix in the SQL") && !screen.contains("Fix it in the editor"), "{screen}");
    app.tab.run_error_cause = crate::app::ErrorCause::Link;
    let screen = render(&mut app, 140, 22);
    assert!(screen.contains("The server doesn't answer:") && screen.contains("Check the network"), "{screen}");
}

#[test]
fn a_runs_outcome_is_shown_in_the_results_pane() {
    let (mut app, _dir) = query_app();
    app.notes.status = "relation \"nope\" does not exist (line 1, col 15)".into();
    app.notes.status_is_error = true;
    app.notes.status_in_results = true;
    let screen = render(&mut app, 100, 24);
    let lines: Vec<&str> = screen.lines().collect();
    let last = lines.last().unwrap();
    assert!(!last.contains("does not exist") && last.contains("keys"), "not in the status bar: {last}");
    // The results pane's footer, just above its bottom border.
    assert!(lines[lines.len() - 3].contains("does not exist"), "{screen}");
    assert!(
        !screen.contains("ran in") && !screen.contains("EXEC"),
        "the time is in the footer, not the title: {screen}"
    );
}

#[test]
fn a_scripts_result_set_shows_the_statement_that_made_it() {
    let (mut app, _dir) = query_app();
    let script = "select 1 as a;\nselect 2 as b;\nselect 3 as c;";
    app.tab.editor.set_text(script);
    app.open_run_for_tests(0..script.len());
    let set = |statement: usize, column: &str| QueryOutcome {
        columns: vec![column.into()],
        column_types: vec!["INT4".into()],
        rows: vec![vec![Some(statement.to_string())]],
        total_rows: 1,
        statements: 3,
        statement,
        ..QueryOutcome::default()
    };
    app.show_results_for_tests(QueryOutcome { earlier: vec![set(1, "a"), set(2, "b")], ..set(3, "c") });
    app.focus = Focus::Results;
    let header = |app: &mut App| {
        let screen = render(app, 110, 24);
        // Below the results pane's title, not the editor's lines.
        screen
            .lines()
            .skip_while(|l| !l.contains("QUERY RESULT"))
            .find(|l| l.contains("select "))
            .unwrap_or_default()
            .to_string()
    };
    let shown = header(&mut app);
    assert!(shown.contains("select 3 as c ") && shown.contains("l: 3") && !shown.contains("select 1"), "{shown}");
    app.handle_key(KeyEvent::new(KeyCode::Char('<'), KeyModifiers::NONE));
    let shown = header(&mut app);
    assert!(shown.contains("select 2 as b ") && shown.contains("l: 2"), "{shown}");
    // A click on it selects that statement in the editor, not the script.
    let source = app.hits.run_source;
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let click = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: source.x + source.width - 3,
        row: source.y,
        modifiers: KeyModifiers::NONE,
    };
    app.handle_mouse(click);
    assert_eq!((app.focus, app.tab.editor.selected_text().as_deref()), (Focus::Editor, Some("select 2 as b")));
    // Run as more result sets than it splits into (a CALL's status): the
    // numbers can't be trusted, so the whole script is shown.
    app.focus = Focus::Results;
    app.show_results_for_tests(QueryOutcome { statements: 4, ..set(3, "c") });
    let shown = header(&mut app);
    assert!(shown.contains("select 1 as a") && shown.contains("l: 1–3"), "{shown}");
}

/// MESSAGES: several selected by keys (Shift+↑/↓) or the mouse (a drag,
/// Shift+click), drawn as one, and `y` copies them, each with its time.
#[test]
fn several_messages_are_selected_by_keys_or_mouse_and_copied() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let (mut app, _dir) = query_app();
    app.notes.log.clear();
    for i in 1..=5 {
        let text = format!("message {i}");
        app.notes.log.push(crate::app::Message { time: format!("10:0{i}"), text, is_error: i == 4, at: None });
    }
    app.tab.result_tab = crate::app::ResultTab::Messages;
    app.focus = Focus::Results;
    let _ = render(&mut app, 110, 30);
    // Shift+click with nothing selected: from the newest.
    {
        let area = app.hits.messages;
        let row = area.y + u16::try_from(2 - app.hits.messages_offset).unwrap();
        let click = |kind| MouseEvent { kind, column: area.x + 4, row, modifiers: KeyModifiers::SHIFT };
        app.handle_mouse(click(MouseEventKind::Down(MouseButton::Left)));
        app.handle_mouse(click(MouseEventKind::Up(MouseButton::Left)));
        assert_eq!(app.selected_messages(), Some(2..=4));
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    }
    // ↑ selects the newest, Shift+↑ twice the two before it too.
    app.handle_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
    app.handle_key(KeyEvent::new(KeyCode::Up, KeyModifiers::SHIFT));
    app.handle_key(KeyEvent::new(KeyCode::Up, KeyModifiers::SHIFT));
    assert_eq!(app.selected_messages(), Some(2..=4));
    app.handle_key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
    let copied = app.take_clipboard().unwrap();
    assert_eq!(copied.lines().count(), 3, "{copied}");
    assert!(copied.lines().next().unwrap().ends_with("message 3") && copied.ends_with("message 5"), "{copied}");
    // An arrow alone: one again.
    app.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    assert_eq!(app.selected_messages(), None);

    // A drag from the first to the third.
    let _ = render(&mut app, 110, 30);
    let area = app.hits.messages;
    let offset = app.hits.messages_offset;
    let row = |i: usize| area.y + u16::try_from(i - offset).unwrap();
    let mouse = |kind, y, modifiers| MouseEvent { kind, column: area.x + 4, row: y, modifiers };
    app.handle_mouse(mouse(MouseEventKind::Down(MouseButton::Left), row(0), KeyModifiers::NONE));
    app.handle_mouse(mouse(MouseEventKind::Drag(MouseButton::Left), row(2), KeyModifiers::NONE));
    app.handle_mouse(mouse(MouseEventKind::Up(MouseButton::Left), row(2), KeyModifiers::NONE));
    assert_eq!(app.selected_messages(), Some(0..=2));
    // Shift+click further: from where it started.
    app.handle_mouse(mouse(MouseEventKind::Down(MouseButton::Left), row(4), KeyModifiers::SHIFT));
    app.handle_mouse(mouse(MouseEventKind::Up(MouseButton::Left), row(4), KeyModifiers::SHIFT));
    assert_eq!(app.selected_messages(), Some(0..=4));
    let screen = render(&mut app, 110, 30);
    assert!(screen.contains("message 1") && screen.contains("message 5"), "{screen}");
    app.handle_key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
    assert_eq!(app.take_clipboard().unwrap().lines().count(), 5);
}

/// A running query's line says why Esc now stops waiting: a cancel the
/// server didn't take, or (no cancel asked) its session looking lost.
#[test]
fn a_stuck_run_says_why_esc_stops_waiting() {
    let (mut app, _dir) = query_app();
    app.tab.grid.results = None;
    app.tab.run.executing = true;
    app.tab.run.cancel_failed = true;
    let screen = render(&mut app, 110, 26);
    assert!(screen.contains("didn't take the cancel"), "{screen}");
    app.tab.run.session_lost = true;
    let screen = render(&mut app, 110, 26);
    assert!(screen.contains("connection looks lost") && !screen.contains("didn't take"), "{screen}");
}
