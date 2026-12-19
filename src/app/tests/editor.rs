use super::*;

#[test]
fn ctrl_y_copies_the_focused_field_in_the_settings() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Connect;
    app.connection.form.host = "db.example.com".into();
    app.connection.form.password = "secret".into();
    let ctrl = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
    app.connection.form.focus = ConnectField::Host;
    app.handle_key(ctrl('y'));
    assert_eq!(app.take_clipboard().as_deref(), Some("db.example.com"));
    app.connection.form.focus = ConnectField::Password;
    app.handle_key(ctrl('y'));
    assert_eq!(app.take_clipboard(), None);
    app.connection.form.focus = ConnectField::Mode;
    app.handle_key(ctrl('y'));
    assert_eq!(app.take_clipboard().as_deref(), Some(app.connection.form.mode.label()));
    // Ctrl+Q quits; Ctrl+C doesn't (one key).
    app.handle_key(ctrl('c'));
    assert!(!app.should_quit);
    app.handle_key(ctrl('q'));
    assert!(app.should_quit);
}

#[test]
fn truncated_status() {
    let (mut app, _dir) = test_app();
    let mut o = outcome(&["a"], &[&[Some("1")]]);
    o.total_rows = 5000;
    o.statements = 2;
    app.show_results(o);
    assert!(app.notes.status.starts_with("Showing first 1 of 5000 rows"));
    assert!(app.notes.status.ends_with("· 2 statements"));
}

#[test]
fn ctrl_c_copies_on_the_query_screen_and_ctrl_q_quits() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    app.tab.editor.insert_str("select 1\nfrom t\n");
    let ctrl = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
    app.handle_key(ctrl('a'));
    app.handle_key(ctrl('c'));
    assert_eq!(app.take_clipboard().as_deref(), Some("select 1\nfrom t\n"));
    // Nothing selected: the cursor's line.
    app.handle_key(key(KeyCode::Esc));
    app.tab.editor.set_cursor((1, 2));
    app.handle_key(ctrl('c'));
    assert_eq!((app.take_clipboard().as_deref(), said(&app)), (Some("from t"), "Copied line 2"));
    // An empty line has nothing to copy; Ctrl+C never quits here.
    app.tab.editor.set_cursor((2, 0));
    app.handle_key(ctrl('c'));
    assert!(app.take_clipboard().is_none() && !app.should_quit);
    assert_eq!(said(&app), "Nothing to copy here · Ctrl+Q quits");
    app.handle_key(ctrl('q'));
    assert!(app.should_quit);
}

#[test]
fn undo_redo_and_shift_selection_keys() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    type_text(&mut app, "select abc");
    app.handle_key(KeyEvent::new(KeyCode::Left, KeyModifiers::SHIFT | KeyModifiers::CONTROL));
    assert_eq!(app.tab.editor.selected_text().as_deref(), Some("abc"));
    app.handle_key(key(KeyCode::Backspace));
    assert_eq!(app.tab.editor.text(), "select ");
    app.handle_key(KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL));
    assert_eq!(app.tab.editor.text(), "select abc");
    app.handle_key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL));
    assert_eq!(app.tab.editor.text(), "select ");
}

#[test]
fn ctrl_arrows_move_by_word_without_selecting() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    type_text(&mut app, "select abc from t");
    // After a click, which leaves an empty selection to drag from.
    app.tab.editor.set_anchor(Some(app.tab.editor.cursor()));
    for (code, at) in [(KeyCode::Left, (0, 16)), (KeyCode::Left, (0, 11)), (KeyCode::Right, (0, 15))] {
        app.handle_key(KeyEvent::new(code, KeyModifiers::CONTROL));
        assert_eq!(app.tab.editor.cursor(), at);
        assert_eq!(app.tab.editor.selected_text(), None);
    }
}

#[test]
fn messages_can_be_selected_copied_and_opened() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    app.log("Connected".into(), false);
    app.log("relation \"nowhere\" does not exist\nLINE 1: select * from nowhere".into(), true);
    app.focus = Focus::Results;
    app.tab.result_tab = ResultTab::Messages;
    // From the newest; Ctrl+C or `y` copies it whole.
    app.handle_key(key(KeyCode::Up));
    assert_eq!(app.notes.selected, Some(1));
    app.handle_key(key(KeyCode::Up));
    app.handle_key(key(KeyCode::Up));
    assert_eq!(app.notes.selected, Some(0));
    app.handle_key(key(KeyCode::Down));
    app.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert!(app.take_clipboard().is_some_and(|c| c.contains("LINE 1:")));
    app.handle_key(KeyEvent::new(KeyCode::Char('Y'), KeyModifiers::SHIFT));
    assert!(
        app.take_clipboard()
            .is_some_and(|c| c.starts_with(&format!("{}  Connected\n", app.notes.log[0].time)) && c.contains("LINE 1:"))
    );
    app.handle_key(key(KeyCode::Enter));
    let view = app.popups.cell_view.as_ref().unwrap();
    assert!(view.title.contains("error") && view.text.contains("LINE 1:"));
    app.handle_key(key(KeyCode::Char('y')));
    assert!(app.take_clipboard().is_some_and(|c| c.starts_with("relation")));
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn the_statement_at_the_cursor_is_selected_or_zoomed_alone() {
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    app.tab.editor.set_text("select 'one';\n\nselect 'two'\n  as n;\n\nselect 'three';");
    app.tab.editor.set_cursor((3, 2));
    app.run_action(Action::SelectStatement);
    assert_eq!(app.tab.editor.selected_text().as_deref(), Some("select 'two'\n  as n"));
    assert_eq!(said(&app), "Selected the statement (2 of 3)");
    // Zoomed, F5 runs the statement in sight, not the whole script.
    app.tab.editor.clear_selection();
    app.run_action(Action::ZoomStatement);
    assert!(app.panes.statement_zoom && !app.panes.zoomed);
    app.handle_key(key(KeyCode::F(5)));
    finish(&mut app).await;
    let shown = app.tab.grid.results.as_ref().map(|r| r.rows.clone());
    assert_eq!(shown, Some(vec![vec![Some("two".to_string())]]));
    // Esc drops a selection first, then shows the whole text again.
    app.focus = Focus::Editor;
    app.tab.editor.select_offsets(0, 3);
    app.handle_key(key(KeyCode::Esc));
    assert!(app.panes.statement_zoom && app.tab.editor.selection().is_none());
    app.handle_key(key(KeyCode::Esc));
    assert!(!app.panes.statement_zoom);
    // Another pane taking the keys (an Explain's plan) leaves it open.
    app.run_action(Action::ZoomStatement);
    app.focus = Focus::Results;
    app.handle_key(key(KeyCode::Char(']')));
    assert!(app.panes.statement_zoom);
    app.run_action(Action::ZoomStatement);
    assert!(!app.panes.statement_zoom);
    // The pane zoom and this one don't go together.
    app.run_action(Action::ZoomStatement);
    app.run_action(Action::Zoom);
    assert!(app.panes.zoomed && !app.panes.statement_zoom);
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn autocomplete_from_catalog() {
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    run_sql(&mut app, "create table users (id int, email text)").await;
    // DDL triggers a catalog reload; wait for it.
    while app.connection.schema.as_ref().is_none_or(|s| s.loading) {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }

    app.tab.editor.set_text("select em");
    app.handle_key(key(KeyCode::Tab));
    let c = app.popups.completion.as_ref().expect("Tab after a word opens completion");
    assert_eq!(c.items[0].label, "email");
    app.handle_key(key(KeyCode::Tab));
    assert_eq!(app.tab.editor.text(), "select email");
    assert!(app.popups.completion.is_none());

    type_text(&mut app, " from users u where u.");
    let labels: Vec<_> = app.popups.completion.as_ref().unwrap().items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(labels, ["email", "id"]);
    type_text(&mut app, "i");
    assert_eq!(app.popups.completion.as_ref().unwrap().items.len(), 1);
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.tab.editor.text(), "select email from users u where u.id");

    // Tab with no word before the cursor indents; it never leaves the editor.
    type_text(&mut app, " ");
    app.handle_key(key(KeyCode::Tab));
    assert_eq!(app.focus, Focus::Editor);
    assert!(app.tab.editor.text().ends_with("u.id    "), "{:?}", app.tab.editor.text());
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn rebound_keys_take_effect() {
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    let overrides =
        std::collections::HashMap::from([("run".to_string(), crate::config::keys::KeySpec::One("Ctrl+G".into()))]);
    app.keymap = crate::config::keys::KeyMap::new(&overrides).0;
    app.tab.editor.set_text("select 7");
    app.handle_key(key(KeyCode::F(5)));
    assert!(!app.tab.run.executing, "F5 is no longer bound to run");
    app.handle_key(ctrl('g'));
    finish(&mut app).await;
    assert_eq!(app.tab.grid.results.as_ref().unwrap().rows, vec![vec![Some("7".to_string())]]);
}

#[cfg(sql_engine)] // SQL's own: not with MongoDB alone
#[test]
fn find_replace_comment_and_format() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    app.tab.editor.set_text("select a from t where a = 1;\nselect A from u");
    app.handle_key(ctrl('f'));
    // Ctrl+W in the find bar takes a word back: not the panes' key.
    type_text(&mut app, "from wh");
    app.handle_key(ctrl('w'));
    assert_eq!(app.editing.find.as_ref().unwrap().query.text(), "from ");
    assert!(!app.panes.window_prefix && app.focus == Focus::Editor);
    app.handle_key(ctrl('w'));
    app.handle_key(ctrl('w'));
    assert!(app.editing.find.as_ref().unwrap().query.is_empty());
    type_text(&mut app, "a");
    let (matches, current) = app.find_matches();
    assert_eq!((matches.len(), current), (3, Some(0)));
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.find_matches().1, Some(1));
    app.handle_key(key(KeyCode::Up));
    assert_eq!(app.find_matches().1, Some(0));
    // Replace one, then all of the rest.
    app.handle_key(key(KeyCode::Tab));
    type_text(&mut app, "id");
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.tab.editor.text(), "select id from t where a = 1;\nselect A from u");
    app.handle_key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::ALT));
    assert_eq!(app.tab.editor.text(), "select id from t where id = 1;\nselect id from u");
    assert!(app.tab.editor.undo());
    app.handle_key(key(KeyCode::Esc));
    assert!(app.editing.find.is_none());

    app.tab.editor.set_text("select 1");
    app.press_leader("e-");
    assert_eq!(app.tab.editor.text(), "-- select 1");
    app.press_leader("e-");
    app.tab.editor.set_text("select a, b from t join u on t.id = u.id where a > 1 order by b");
    app.press_leader("ef");
    assert_eq!(app.tab.editor.text(), "select a, b\nfrom t join u on t.id = u.id\nwhere a > 1\norder by b");
    // In a script, only the statement at the cursor.
    app.tab.editor.set_text("select a,b from t where x=1;\nselect c,d from u where y=2;\nselect e from v;");
    app.tab.editor.set_cursor((1, 3));
    app.press_leader("ef");
    let text = app.tab.editor.text();
    assert!(text.starts_with("select a,b from t where x=1;\n"), "{text}");
    assert!(text.contains("select c, d\nfrom u\nwhere y = 2;") && text.ends_with("select e from v;"), "{text}");
}

#[cfg(sql_engine)] // SQL's own: not with MongoDB alone
#[test]
fn command_palette_finds_and_runs_commands() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    app.tab.editor.set_text("select a,b from t");
    // Ctrl+K waits for a letter; its menu shows only after a pause.
    app.handle_key(ctrl('k'));
    assert!(app.popups.palette.as_ref().is_some_and(|p| !p.menu_shown()) && app.notes.status == "^K");
    assert!(app.palette_menu_due().is_some_and(|due| due > Instant::now()));
    app.show_palette_menu();
    assert!(
        app.popups.palette.as_ref().is_some_and(crate::app::query_screen::palette::Palette::menu_shown)
            && app.palette_menu_due().is_none()
    );
    // `/` searches (a letter alone would run its Ctrl+K action).
    type_text(&mut app, "/form sql");
    let items = app.palette_items();
    assert_eq!(items.len(), 1);
    app.handle_key(key(KeyCode::Enter));
    assert!(app.popups.palette.is_none());
    assert_eq!(app.tab.editor.text(), "select a, b\nfrom t");
    app.handle_key(ctrl('k'));
    type_text(&mut app, "/zzz");
    assert!(app.palette_items().is_empty());
    app.handle_key(key(KeyCode::Esc));
    assert!(app.popups.palette.is_none());
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn following_a_foreign_key_shows_the_referenced_row() {
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    run_sql(
        &mut app,
        "create table parent (id integer primary key, name text);
         create table child (id integer primary key, parent_id integer references parent (id));
         insert into parent values (1, 'one'), (2, 'two'); insert into child values (10, 2);",
    )
    .await;
    finish_catalog(&mut app).await;
    run_sql(&mut app, "select * from child").await;
    app.focus = Focus::Results;
    app.tab.grid.selected_col = 1;
    app.handle_key(key(KeyCode::Char('f')));
    // The foreign keys load first, then the row, in a pop-over: no new tab.
    while app.popups.cell_view.is_none() {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }
    let view = app.popups.cell_view.as_ref().unwrap();
    assert_eq!(view.title, "→ parent · id = 2");
    assert!(view.text.contains("id    2") && view.text.contains("name  two"), "{}", view.text);
    assert_eq!(app.tabs.len(), 1);
    // `e` opens it in a tab of its own, and runs it.
    app.handle_key(key(KeyCode::Char('e')));
    finish(&mut app).await;
    assert_eq!(app.tabs[app.active_tab].name, "→ parent");
    assert_eq!(app.tab.editor.text(), "SELECT * FROM parent WHERE id = 2;");
    assert_eq!(app.tab.grid.results.as_ref().unwrap().rows, vec![vec![Some("2".to_string()), Some("two".to_string())]]);

    // While rows are still streaming (they hold the session): the stream
    // stops, and the row comes.
    run_sql(
        &mut app,
        "insert into child with recursive n(i) as (select 1 union all select i + 1 from n where i < 5000) \
         select i + 100, 1 from n",
    )
    .await;
    run_sql(&mut app, "select * from child").await;
    assert!(app.tab.run.stream.is_some(), "still streaming");
    app.focus = Focus::Results;
    app.tab.grid.selected_col = 1;
    app.popups.cell_view = None;
    app.handle_key(key(KeyCode::Char('f')));
    let shown = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while app.popups.cell_view.is_none() {
            let event = app.poll_db_event().await.unwrap();
            app.handle_db_event(event);
        }
    })
    .await;
    assert!(shown.is_ok(), "the lookup waited for the stream");
    assert!(app.tab.run.stream.is_none());

    // From a join too: the column is a foreign key in one of its tables.
    app.popups.cell_view = None;
    run_sql(&mut app, "select c.id, c.parent_id, p.name from child c join parent p on p.id = c.parent_id").await;
    app.focus = Focus::Results;
    app.tab.grid.selected_col = 1;
    app.popups.cell_view = None;
    app.handle_key(key(KeyCode::Char('f')));
    let got = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while app.popups.cell_view.is_none() {
            let event = app.poll_db_event().await.unwrap();
            app.handle_db_event(event);
        }
    })
    .await;
    assert!(got.is_ok(), "{:?}", said(&app));
    assert_eq!(app.popups.cell_view.as_ref().unwrap().title, "→ parent · id = 2");

    // Not a foreign key: says so, and which ones are.
    app.popups.cell_view = None;
    app.focus = Focus::Results;
    app.tab.grid.selected_col = 2;
    app.handle_key(key(KeyCode::Char('f')));
    assert_eq!(said(&app), "Can't follow: name isn't a foreign key; these are: parent_id → parent");

    // A table written two ways (a self-join) is one table, not two.
    app.popups.cell_view = None;
    run_sql(&mut app, "select c.id, c.parent_id from main.child c join child d on d.id = c.id").await;
    app.focus = Focus::Results;
    app.tab.grid.selected_col = 1;
    app.handle_key(key(KeyCode::Char('f')));
    while app.popups.cell_view.is_none() {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }
    assert_eq!(app.popups.cell_view.as_ref().unwrap().title, "→ parent · id = 2");
    // An answer for another tab (or connection) than the one now shown:
    // dropped, so `e` can't run it on the wrong database.
    app.popups.cell_view = None;
    let found = crate::app::query_screen::results::follow_fk::Followed {
        title: "parent · id = 2".into(),
        tab_name: "→ parent".into(),
        sql: "SELECT 1".into(),
        asked_from: (TabId::default(), None),
    };
    app.followed(found, Ok(outcome(&["id"], &[&[Some("2")]])));
    assert!(app.popups.cell_view.is_none());
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn enter_after_a_fully_typed_name_is_a_new_line() {
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    run_sql(&mut app, "create table users (id int, email text)").await;
    finish_catalog(&mut app).await;
    app.tab.editor.set_text("select * from users u where ");
    app.focus = Focus::Editor;
    type_text(&mut app, "u.id");
    assert!(app.popups.completion.is_some());
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.tab.editor.text(), "select * from users u where u.id\n");
    assert!(app.popups.completion.is_none());
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn menus_offer_what_each_pane_can_do() {
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    run_sql(&mut app, "select 1 as a, 'x' as b union all select 2, 'y'").await;
    app.focus = Focus::Results;
    app.open_pane_menu_for_tests();
    let menu = app.popups.menu.as_ref().expect("results menu");
    assert_eq!(menu.title, "RESULTS");
    assert!(menu.items.iter().any(|i| i.label == "Copy the rows as" && i.keys == "C"));
    // An item's key works inside the menu, doing what the key does.
    app.handle_key(key(KeyCode::Char('Y')));
    assert!(app.popups.menu.is_none());
    assert_eq!(app.take_clipboard().as_deref(), Some("1\tx"));
    // Esc closes; the editor menu lists actions with their keys.
    app.focus = Focus::Editor;
    app.open_pane_menu_for_tests();
    let menu = app.popups.menu.as_ref().unwrap();
    let labels: Vec<_> = menu.items.iter().map(|i| (i.label.as_str(), i.keys.as_str(), i.dimmed)).collect();
    assert_eq!(menu.title, "EDITOR");
    assert_eq!(
        labels[..4],
        [
            ("Copy", "Ctrl+C", false),
            ("Cut", "Ctrl+X", true),
            ("Paste", "Ctrl+V", false),
            ("Run (the selection, or everything)", "F5", false)
        ]
    );
    app.handle_key(key(KeyCode::Esc));
    assert!(app.popups.menu.is_none());
    // With a selection, Copy and Cut apply; Copy copies it.
    app.handle_key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL));
    app.open_pane_menu_for_tests();
    let labels: Vec<_> = app.popups.menu.as_ref().unwrap().items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(labels[..3], ["Copy", "Cut", "Paste"]);
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.take_clipboard(), Some(app.tab.editor.text()));
    // The results pane without rows on show has its own menu, not the editor's.
    app.focus = Focus::Results;
    app.handle_key(key(KeyCode::Char('2')));
    app.open_pane_menu_for_tests();
    let menu = app.popups.menu.as_ref().unwrap();
    assert_eq!((menu.title, menu.items[0].label.as_str()), ("RESULTS", "Show the rows"));
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn tab_and_shift_tab_go_round_the_panes() {
    let (mut app, dir) = test_app();
    let project = project_id(&app);
    app.store.add_project("other").unwrap();
    app.store.upsert(&project, None, file_profile("alpha", &dir.path().join("a.db"))).unwrap();
    app.screen = Screen::Query;
    show_projects(&mut app);
    // Another project selected: Tab opens it, into its connections; then
    // back to the first one the same way.
    let other = app.store.projects[1].id.clone();
    app.manager.project_selected = 1;
    app.handle_key(key(KeyCode::Tab));
    assert!(matches!(app.screen, Screen::Connections));
    assert_eq!(app.current_project.as_ref(), Some(&other));
    app.handle_key(key(KeyCode::BackTab));
    app.manager.project_selected = 0;
    app.handle_key(key(KeyCode::Tab));
    assert!(matches!(app.screen, Screen::Connections));
    assert_eq!(app.current_project.as_ref(), Some(&project));
    app.manager.connection_selected = 0;
    app.handle_key(key(KeyCode::Tab));
    read_password(&mut app).await;
    assert!(matches!(app.screen, Screen::Connect));
    // In the settings ↑↓ move between fields, Tab goes round to the projects.
    app.handle_key(key(KeyCode::Down));
    assert_eq!(app.connection.form.focus, ConnectField::Engine);
    app.handle_key(key(KeyCode::Tab));
    assert!(matches!(app.screen, Screen::Projects));
    // And back the other way.
    app.handle_key(key(KeyCode::BackTab));
    read_password(&mut app).await;
    assert!(matches!(app.screen, Screen::Connect));
    app.handle_key(key(KeyCode::BackTab));
    assert!(matches!(app.screen, Screen::Connections));
    app.handle_key(key(KeyCode::BackTab));
    assert!(matches!(app.screen, Screen::Projects));
}

#[test]
fn no_completions_is_said_in_the_editor_footer() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    type_text(&mut app, "select zzqx");
    app.handle_key(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL));
    assert!(app.popups.completion.is_none());
    assert_eq!(app.notes.editor_note.as_deref(), Some("No completions"));
    assert!(app.notes.status.is_empty(), "not in the status bar: {}", app.notes.status);
    // Gone with the next key.
    app.handle_key(key(KeyCode::Char('y')));
    assert!(app.notes.editor_note.is_none());
}

#[test]
fn a_key_hides_the_reopening_card_and_only_then_counts() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    app.splash = Some(session::Splash::for_tests(true));
    app.handle_key(key(KeyCode::Char('x')));
    assert!(app.splash.is_none() && app.tab.editor.text().is_empty(), "the key only hid the card");
    // Before the card shows, typing goes through.
    app.splash = Some(session::Splash::for_tests(false));
    app.handle_key(key(KeyCode::Char('x')));
    assert!(app.splash.is_none() && app.tab.editor.text() == "x");
}

#[test]
fn space_twice_opens_the_command_menu_when_enabled() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    let space = |app: &mut App| app.handle_key(key(KeyCode::Char(' ')));

    // Off by default: two spaces are two spaces.
    type_text(&mut app, "select");
    space(&mut app);
    space(&mut app);
    assert_eq!(app.tab.editor.text(), "select  ");
    assert!(app.popups.palette.is_none());

    // On: the second takes the first back and opens the menu.
    app.settings.leader_double_space = true;
    app.tab.editor.set_text("");
    type_text(&mut app, "select");
    space(&mut app);
    space(&mut app);
    assert_eq!(app.tab.editor.text(), "select");
    assert!(app.popups.palette.is_some());
    app.handle_key(key(KeyCode::Esc));

    // Not when something was typed in between, or after a pause.
    type_text(&mut app, " a");
    space(&mut app);
    assert_eq!(app.tab.editor.text(), "select a ");
    app.editing.last_space =
        app.editing.last_space.map(|(at, pos)| (at.checked_sub(std::time::Duration::from_millis(500)).unwrap(), pos));
    space(&mut app);
    assert_eq!(app.tab.editor.text(), "select a  ");
    assert!(app.popups.palette.is_none());
}

#[cfg(sql_engine)] // SQL's own: not with MongoDB alone
#[test]
fn tab_completes_a_word_or_indents_and_never_leaves_the_editor() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    type_text(&mut app, "sel");
    assert!(app.tab_completes());
    app.handle_key(key(KeyCode::Tab));
    assert_eq!(app.focus, Focus::Editor, "Tab after a partial word completes");
    assert!(app.popups.completion.is_some());
    app.popups.completion = None;

    // Esc first changes nothing: the editor keeps the keys.
    app.tab.editor.set_text("select 1 limit");
    app.handle_key(key(KeyCode::Esc));
    // A keyword typed in full: completing it would only give it back, so
    // Tab indents to the next stop of four. (Not `desc`: MySQL's
    // `describe` starts so.)
    app.handle_key(key(KeyCode::Tab));
    assert_eq!(app.focus, Focus::Editor);
    assert!(app.popups.completion.is_none());
    assert_eq!(app.tab.editor.text(), "select 1 limit  ");

    // After a number nothing completes: Tab indents.
    app.tab.editor.set_text("limit 100");
    app.handle_key(key(KeyCode::Tab));
    assert_eq!(app.focus, Focus::Editor);
    assert_eq!(app.tab.editor.text(), "limit 100   ");
}

#[test]
fn tab_and_shift_tab_indent_and_outdent_lines() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    app.tab.editor.set_text("select a,\nb\nfrom t");
    // Several lines selected: each goes four in, and back out.
    app.tab.editor.set_anchor(Some((0, 0)));
    app.tab.editor.set_cursor((1, 1));
    app.handle_key(key(KeyCode::Tab));
    assert_eq!(app.tab.editor.text(), "    select a,\n    b\nfrom t");
    assert_eq!(app.tab.editor.selected_text().as_deref(), Some("    select a,\n    b"));
    app.handle_key(key(KeyCode::BackTab));
    assert_eq!(app.tab.editor.text(), "select a,\nb\nfrom t");
    // No selection: Shift+Tab takes the cursor's line out, what's there of
    // the four spaces.
    app.tab.editor.set_text("  x");
    app.handle_key(key(KeyCode::BackTab));
    assert_eq!(app.tab.editor.text(), "x");
    assert_eq!(app.focus, Focus::Editor);
    // One undo takes an indent back.
    app.tab.editor.set_text("a\nb");
    app.tab.editor.select_all();
    app.handle_key(key(KeyCode::Tab));
    assert!(app.tab.editor.undo());
    assert_eq!(app.tab.editor.text(), "a\nb");
}

#[test]
fn the_popup_in_front_takes_the_keys() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    assert_eq!(app.top_overlay(), None);
    // A session's full query opens over the activity monitor.
    app.popups.activity = Some(windows::activity::ActivityView::default());
    app.popups.cell_view = Some(CellView::new("Query".into(), "select 1".into()));
    assert_eq!(app.overlays(), [Overlay::CellView, Overlay::Activity]);
    app.handle_key(key(KeyCode::Esc));
    assert!(app.popups.cell_view.is_none() && app.popups.activity.is_some());
    // A pipe prompt over the activity monitor gets the typing.
    app.popups.pipe_prompt = Some(LineInput::default());
    app.handle_key(key(KeyCode::Char('?')));
    assert_eq!(app.popups.pipe_prompt.as_ref().map(LineInput::text), Some("?"));
    assert!(app.popups.palette.is_none() && app.popup_open());
}

#[test]
fn pastes_go_to_the_input_in_front() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    app.popups.tab_prompt = Some(TabPrompt { kind: TabPromptKind::SaveAs, text: LineInput::new("reports/") });
    app.handle_paste("churn\n");
    assert_eq!(app.popups.tab_prompt.as_ref().unwrap().text.text(), "reports/churn");
    assert_eq!(app.tab.editor.text(), "", "nothing reached the editor behind it");
    app.popups.tab_prompt = None;
    app.popups.pipe_prompt = Some(LineInput::default());
    app.handle_paste("grep -i\tvilnius");
    assert_eq!(app.popups.pipe_prompt.as_ref().map(LineInput::text), Some("grep -i vilnius"));
}

#[cfg(sql_engine)] // SQL's own: not with MongoDB alone
#[test]
fn appended_sql_never_joins_the_statement_before_it() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    let after = |app: &mut App, before: &str| {
        app.tab.editor.set_text(before);
        app.append_statement("SELECT 2;");
        app.tab.editor.text()
    };
    assert_eq!(after(&mut app, "select 1"), "select 1;\n\nSELECT 2;");
    // What's there stays as it is.
    assert_eq!(after(&mut app, "select 1;\n\n\n"), "select 1;\n\n\nSELECT 2;");
    let script = "DELIMITER //\nCREATE PROCEDURE p() BEGIN SELECT 1; END //";
    assert_eq!(after(&mut app, script), format!("{script}\n\nSELECT 2;"));
    assert_eq!(after(&mut app, "select 1;\n-- later"), "select 1;\n-- later\n\nSELECT 2;");
    // Before a comment after it, not inside it.
    assert_eq!(after(&mut app, "select 1 -- note"), "select 1; -- note\n\nSELECT 2;");
    assert_eq!(after(&mut app, "select 1 /* x */\n-- y"), "select 1; /* x */\n-- y\n\nSELECT 2;");
    assert_eq!(after(&mut app, "-- only a note"), "-- only a note\n\nSELECT 2;");
    assert_eq!(after(&mut app, ""), "SELECT 2;");
    // One undo takes it back.
    app.tab.editor.set_text("select 1");
    app.append_statement("SELECT 2;");
    app.undo();
    assert_eq!(app.tab.editor.text(), "select 1");
}

#[test]
fn ctrl_k_can_wait_quietly_and_ctrl_shift_k_shows_the_menu_at_once() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    // With the menu coming by itself, Ctrl+K ? shows it at once (every key
    // is F1).
    app.handle_key(ctrl('k'));
    app.handle_key(key(KeyCode::Char('?')));
    assert!(app.popups.palette.as_ref().is_some_and(crate::app::query_screen::palette::Palette::menu_shown));
    assert!(!app.help.visible);
    app.popups.palette = None;
    app.settings.leader_menu = false;
    app.handle_key(ctrl('k'));
    assert!(app.palette_menu_due().is_none(), "no menu by itself");
    assert_eq!(app.notes.status, "^K (? shows the menu)");
    // `?` shows it; again, it stays.
    app.handle_key(key(KeyCode::Char('?')));
    assert!(app.popups.palette.as_ref().is_some_and(crate::app::query_screen::palette::Palette::menu_shown));
    app.handle_key(key(KeyCode::Char('?')));
    assert!(app.popups.palette.as_ref().is_some_and(crate::app::query_screen::palette::Palette::menu_shown));
    assert!(!app.help.visible);
    app.popups.palette = None;
    // In a group too: it says how, and `?` shows the group's letters.
    app.handle_key(ctrl('k'));
    app.handle_key(key(KeyCode::Char('e')));
    assert!(app.palette_menu_due().is_none());
    assert_eq!(app.notes.status, "^K e (? shows the menu)");
    app.handle_key(key(KeyCode::Char('?')));
    let palette = app.popups.palette.as_ref().unwrap();
    assert!(palette.menu_shown() && palette.prefix_menu() == Some('e'), "in the prefix menu");
    app.popups.palette = None;
    app.handle_key(KeyEvent::new(KeyCode::Char('K'), KeyModifiers::CONTROL | KeyModifiers::SHIFT));
    assert!(app.popups.palette.as_ref().is_some_and(|p| p.menu_shown() && !p.searching()));
}

#[test]
fn clearing_the_status_leaves_no_empty_message() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    app.handling_input = true;
    app.set_status("Saved".into(), false);
    app.set_status(String::new(), false);
    app.set_status("  ".into(), false);
    let texts: Vec<&str> = app.notes.log.iter().map(|m| m.text.as_str()).collect();
    assert_eq!(texts, ["Saved"]);
}

#[cfg(sql_engine)] // SQL's own: not with MongoDB alone
#[test]
fn a_question_written_in_the_editor_gets_its_sql_under_it() {
    use crate::app::query_screen::ask::Question;
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    app.tab.editor.set_text("-- ? customers per city\nSELECT 'mine';\n\n-- ? something else");
    let asked = Question {
        text: "customers per city".into(),
        tab: app.tabs[0].id,
        connection: "c".into(),
        explain: false,
        at: Some(0),
    };
    let answer = |sql: &str| as_answer(serde_json::json!({ "model": "local", "sql": sql, "said": "Counts them." }));
    app.insert_answer(&asked, &answer("SELECT city, COUNT(*) FROM customers\n\nGROUP BY city"));
    // Under the question, marked, the model's SQL as it wrote it (a blank
    // line too); the user's own SQL kept, apart.
    assert_eq!(
        app.tab.editor.text(),
        "-- ? customers per city\n-- ↳ local\n-- Counts them.\nSELECT city, COUNT(*) FROM customers\n\nGROUP BY city;\n\nSELECT 'mine';\n\n-- ? something else"
    );
    assert_eq!(app.tab.editor.cursor_row, 3, "on the SQL");
    // Asked again: the answer replaced, not added: to its statement's end,
    // blank line and all.
    app.insert_answer(&asked, &answer("SELECT 2"));
    assert_eq!(
        app.tab.editor.text(),
        "-- ? customers per city\n-- ↳ local\n-- Counts them.\nSELECT 2;\n\nSELECT 'mine';\n\n-- ? something else"
    );
    // A line added above meanwhile: the question is found where it is now.
    app.tab.editor.set_text(&format!("SELECT 0;\n{}", app.tab.editor.text()));
    app.insert_answer(&asked, &answer("SELECT 3"));
    assert!(
        app.tab.editor.text().starts_with(
            "SELECT 0;\n-- ? customers per city\n-- ↳ local\n-- Counts them.\nSELECT 3;\n\nSELECT 'mine';"
        ),
        "{}",
        app.tab.editor.text()
    );
    // One undo takes it back.
    app.handle_key(KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL));
    assert!(app.tab.editor.text().contains("SELECT 2;"), "{}", app.tab.editor.text());
}

#[cfg(sql_engine)] // SQL's own: not with MongoDB alone
#[test]
fn asking_again_keeps_what_the_user_wrote_right_under_the_answer() {
    use crate::app::query_screen::ask::Question;
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    // The user's statement right after the answer, no blank line between.
    app.tab.editor.set_text("-- ? notes\n-- ↳ local\n-- Old.\nSELECT 1;\nSELECT 'mine';");
    let asked =
        Question { text: "notes".into(), tab: app.tabs[0].id, connection: "c".into(), explain: false, at: Some(0) };
    let sql = "INSERT INTO notes VALUES ('line 1\n\nline 3')";
    app.insert_answer(&asked, &as_answer(serde_json::json!({ "model": "local", "sql": sql, "said": "New." })));
    assert_eq!(
        app.tab.editor.text(),
        "-- ? notes\n-- ↳ local\n-- New.\nINSERT INTO notes VALUES ('line 1\n\nline 3');\n\nSELECT 'mine';",
        "the string's blank line kept, and the user's SELECT (set apart)"
    );
}

#[cfg(sql_engine)] // SQL's own: not with MongoDB alone
#[test]
fn a_models_words_stay_inside_their_comments() {
    use crate::app::query_screen::ask::Question;
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    app.tab.editor.set_text("-- ? anything");
    let asked =
        Question { text: "anything".into(), tab: app.tabs[0].id, connection: "c".into(), explain: false, at: Some(0) };
    // A line break in what it assumed would end the `--` comment and make
    // the rest SQL.
    let answer = serde_json::json!({
        "model": "local", "sql": "SELECT 1", "said": "Fine.\rDROP TABLE a;",
        "suggested": [{ "id": 1, "subject": "t", "relation": "means", "value": "x\r\nDROP TABLE b;" }],
        "problems": ["no\nDROP TABLE c;"],
    });
    app.insert_answer(&asked, &as_answer(answer));
    let text = app.tab.editor.text();
    for line in text.lines().filter(|l| l.contains("DROP")) {
        assert!(line.starts_with("-- "), "{text}");
    }
    assert!(!text.contains('\r'), "{text:?}");
}

#[test]
fn any_change_by_a_key_does_what_an_edit_does() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    app.tab.editor.set_text("select 1");
    app.tab.error_marker = Some(((0, 0), (0, 6)));
    app.editing.lint_due = None;
    // An edit path that forgets `edited()`.
    app.on_input(|app| app.tab.editor.insert_str(" -- x"));
    assert_eq!(app.tab.error_marker, None, "the old error mark goes");
    assert!(app.editing.lint_due.is_some(), "the checks run");
    // Nothing changed: nothing done.
    app.tab.error_marker = Some(((0, 0), (0, 6)));
    app.on_input(|app| app.tab.editor.move_left());
    assert!(app.tab.error_marker.is_some());
}

#[test]
fn going_back_through_the_history_keeps_its_place() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    app.focus = Focus::Editor;
    for sql in ["select 1", "select 2", "select 3"] {
        app.history.push(sql, None);
    }
    app.on_input(App::history_older);
    app.on_input(App::history_older);
    assert_eq!(app.tab.editor.text(), "select 2", "the second step goes further back");
    assert!(app.editing.lint_due.is_some(), "a query brought back is checked too");
}

/// An answer as the gateway sends it, read as the app reads it.
fn as_answer(sent: serde_json::Value) -> crate::gateway::methods::AskResult {
    serde_json::from_value(sent).expect("an answer the gateway could send")
}

/// Right after a run the editor holds the query just run: the first Alt+↑
/// goes to the one before it, not to the same text again; the note says
/// which one, when it ran and on which connection.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn back_after_a_run_goes_to_the_query_before() {
    let alt_up = || KeyEvent::new(KeyCode::Up, KeyModifiers::ALT);
    let alt_down = || KeyEvent::new(KeyCode::Down, KeyModifiers::ALT);
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    app.focus = Focus::Editor;
    run_sql(&mut app, "select 1 as one").await;
    run_sql(&mut app, "select 2 as two").await;
    app.focus = Focus::Editor;
    assert_eq!(app.tab.editor.text(), "select 2 as two");
    app.handle_key(alt_up());
    assert_eq!(app.tab.editor.text(), "select 1 as one");
    // Which one, when it ran and where, beside it.
    let conn = app.connection.form.label();
    let note = app.notes.editor_note.clone().unwrap_or_default();
    assert!(note.starts_with("1/2 · ran ") && note.ends_with(&format!(" · {conn}")), "{note}");
    app.handle_key(alt_down());
    assert_eq!(app.tab.editor.text(), "select 2 as two");
    assert!(app.notes.editor_note.as_deref().is_some_and(|n| n.starts_with("2/2 ")));
    // The whole list from there: the library's History, on the one shown.
    app.handle_key(alt_up());
    app.press_leader("l");
    let view = app.popups.library_view.as_ref().expect("the library");
    assert_eq!(view.tab, crate::app::windows::library::LibraryTab::History);
    let items = app.library_items();
    assert!(
        matches!(&items[app.popups.library_view.as_ref().unwrap().selected], crate::app::windows::library::LibraryItem::History(s, _, _) if s == "select 1 as one"),
        "{items:?}"
    );
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    app.handle_key(alt_down());
    // Past the newest: back to what was typed, nothing said.
    app.handle_key(alt_down());
    assert!(app.notes.editor_note.is_none());
}

#[test]
fn alt_up_steps_back_in_history_while_completion_is_open() {
    let (mut app, _dir) = crate::ui::tests::query_app();
    app.focus = Focus::Editor;
    app.push_history_for_tests("select 1");
    app.tab.editor.set_text("sel");
    app.handle_key(key(KeyCode::Tab));
    assert!(app.popups.completion.is_some(), "Tab after a word opens completion");
    app.handle_key(KeyEvent::new(KeyCode::Up, KeyModifiers::ALT));
    assert_eq!(app.tab.editor.text(), "select 1");
    // The list made for `sel` is gone: Tab doesn't choose from it.
    assert!(app.popups.completion.is_none());
    app.handle_key(key(KeyCode::Tab));
    assert!(app.tab.editor.text().starts_with("select 1"), "{}", app.tab.editor.text());
}

#[test]
fn the_library_finds_a_query_stepped_back_to_past_its_newest_300() {
    let (mut app, _dir) = crate::ui::tests::query_app();
    app.focus = Focus::Editor;
    for n in 0..320 {
        app.push_history_for_tests(&format!("select {n}"));
    }
    for _ in 0..315 {
        app.handle_key(KeyEvent::new(KeyCode::Up, KeyModifiers::ALT));
    }
    assert_eq!(app.tab.editor.text(), "select 5");
    app.press_leader("l");
    let items = app.library_items();
    let selected = app.popups.library_view.as_ref().unwrap().selected;
    assert!(
        matches!(&items[selected], crate::app::windows::library::LibraryItem::History(s, _, _) if s == "select 5"),
        "{:?}",
        items.get(selected)
    );
    // The newest 300 are listed as before, the recalled one besides.
    assert_eq!(items.len(), 301);
}

#[test]
fn only_the_history_keys_close_completion() {
    let (mut app, _dir) = crate::ui::tests::query_app();
    app.focus = Focus::Editor;
    app.tab.editor.set_text("sel");
    app.handle_key(key(KeyCode::Tab));
    assert!(app.popups.completion.is_some());
    // AltGr comes as Ctrl+Alt on Windows: a character, the list stays.
    app.handle_key(KeyEvent::new(KeyCode::Char('@'), KeyModifiers::CONTROL | KeyModifiers::ALT));
    assert!(app.popups.completion.is_some());
}

#[test]
fn the_library_keeps_the_recalled_query_when_old_history_goes() {
    let (mut app, _dir) = crate::ui::tests::query_app();
    app.focus = Focus::Editor;
    for n in 0..500 {
        app.push_history_for_tests(&format!("select {n}"));
    }
    for _ in 0..450 {
        app.handle_key(KeyEvent::new(KeyCode::Up, KeyModifiers::ALT));
    }
    assert_eq!(app.tab.editor.text(), "select 50");
    app.press_leader("l");
    // A run meanwhile: the oldest entry goes and every index moves.
    app.push_history_for_tests("select new");
    let listed = |app: &App| {
        app.library_items()
            .iter()
            .any(|i| matches!(i, crate::app::windows::library::LibraryItem::History(s, _, _) if s == "select 50"))
    };
    assert!(listed(&app));
    assert!(
        !app.library_items()
            .iter()
            .any(|i| matches!(i, crate::app::windows::library::LibraryItem::History(s, _, _) if s == "select 51"))
    );
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn related_tables_are_said_as_joins_in_the_navigator() {
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    run_sql(
        &mut app,
        "create table artist (id integer primary key); \
         create table album (id integer primary key, artist_id integer references artist(id)); \
         create table track (id integer primary key, album_id integer references album(id))",
    )
    .await;
    while app.connection.schema.as_ref().is_none_or(|s| s.loading) {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }
    let t = app.connection.schema.as_ref().unwrap().tables.iter().position(|t| t.info.name == "album").unwrap();
    app.show_related(t);
    while app.popups.cell_view.is_none() {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }
    let view = app.popups.cell_view.as_ref().unwrap();
    assert_eq!(view.title, "RELATED · album");
    assert_eq!(view.text, "Points to\n  album.artist_id → artist.id\n\nPointed to by\n  track.album_id  → album.id\n");
}
