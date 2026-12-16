use super::*;

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn connection_health_follows_the_connection_when_hidden_tabs_are_applied() {
    let (mut app, dir) = test_app();
    app.data_dir = Some(dir.path().to_path_buf());
    let project = project_id(&app);
    let (a, b) = (file_profile("alpha", &dir.path().join("a.db")), file_profile("beta", &dir.path().join("b.db")));
    app.store.upsert(&project, None, a.clone()).unwrap();
    app.store.upsert(&project, None, b.clone()).unwrap();
    app.load_tabs(&project);
    connect_profile(&mut app, &a).await;
    open_in_new_tab(&mut app);
    connect_profile(&mut app, &b).await;
    assert_eq!(app.active_tab, 1);

    app.connection.state.lose();
    let mut alpha_lost = true;
    app.in_tab(0, |app| {
        app.connection.state.answered();
        alpha_lost = app.connection.state.is_lost();
    });
    assert!(app.connection.state.is_lost(), "alpha's success must not clear beta's lost state");
    assert!(!alpha_lost);

    app.connection.state.answered();
    app.in_tab(0, |app| {
        app.connection.state.lose();
        alpha_lost = app.connection.state.is_lost();
    });
    assert!(!app.connection.state.is_lost(), "alpha's failure must not mark beta as lost");
    assert!(alpha_lost);
}

#[test]
fn drafts_survive_project_switches_and_restarts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("c.toml");
    let (mut store, _) = ConnectionStore::load_from(path.clone());
    store.add_project("a").unwrap();
    store.add_project("b").unwrap();
    let mut app = App::new(store, None, Some(dir.path().to_path_buf()));
    app.open_project_by_name("a").unwrap();
    app.tab.editor.insert_str("select 'draft a'");
    app.open_project_by_name("b").unwrap();
    assert!(app.tab.editor.is_empty());
    app.open_project_by_name("a").unwrap();
    assert_eq!(app.tab.editor.text(), "select 'draft a'");
    app.save_draft();

    // A new app (restart) restores it too.
    let (store, _) = ConnectionStore::load_from(path);
    let mut app = App::new(store, None, Some(dir.path().to_path_buf()));
    app.open_project_by_name("a").unwrap();
    assert_eq!(app.tab.editor.text(), "select 'draft a'");

    // An emptied editor comes back empty.
    app.tab.editor.set_text("");
    app.save_draft();
    let (store, _) = ConnectionStore::load_from(dir.path().join("c.toml"));
    let mut app = App::new(store, None, Some(dir.path().to_path_buf()));
    app.open_project_by_name("a").unwrap();
    assert!(app.tab.editor.is_empty());
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn tabs_on_different_connections_run_at_once_and_esc_stops_only_its_own() {
    let (mut app, dir) = test_app();
    app.data_dir = Some(dir.path().to_path_buf());
    let project = project_id(&app);
    let (a, b) = (file_profile("alpha", &dir.path().join("a.db")), file_profile("beta", &dir.path().join("b.db")));
    app.store.upsert(&project, None, a.clone()).unwrap();
    app.store.upsert(&project, None, b.clone()).unwrap();
    app.load_tabs(&project);
    connect_profile(&mut app, &a).await;
    open_in_new_tab(&mut app);
    connect_profile(&mut app, &b).await;
    // A read that never ends, in alpha's tab.
    app.press_leader("1");
    app.tab.editor.set_text("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n) SELECT count(*) FROM n");
    app.handle_key(key(KeyCode::F(5)));
    assert!(app.tab.run.executing);
    // Beta's tab runs its own meanwhile, to the end.
    app.press_leader("2");
    assert_eq!((app.active_tab, app.connection.form.name.as_str()), (1, "beta"));
    app.tab.editor.set_text("select 42");
    app.handle_key(key(KeyCode::F(5)));
    assert!(app.tab.run.executing && app.tab_running(0), "both run");
    while app.tab.run.executing {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }
    assert_eq!(app.tab.grid.results.as_ref().unwrap().rows, vec![vec![Some("42".to_string())]]);
    assert!(app.tab_running(0), "alpha's still runs");
    // Esc here stops nothing of alpha's.
    app.focus = Focus::Editor;
    app.handle_key(key(KeyCode::Esc));
    assert!(app.tab_running(0) && !app.tab_run(0).unwrap().cancelling);
    // A tab on alpha's connection waits for it: F5 and Esc there say whose
    // query holds the connection, and how to get there.
    app.press_leader("1");
    app.new_tab(None, "select 1", None);
    app.handle_key(key(KeyCode::F(5)));
    assert!(!app.tab.run.executing, "not started on a busy session");
    app.focus = Focus::Editor;
    app.handle_key(key(KeyCode::Esc));
    assert_eq!(
        said(&app),
        "One query at a time per session: tab “Query 1” on alpha is running one: Ctrl+K 1 goes to it, Esc there stops it"
    );
    // (Once it's under way: a cancel before the run starts is cleared by it.)
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    // In its own tab, Esc stops it on its own connection.
    app.press_leader("1");
    app.handle_key(key(KeyCode::Esc));
    assert!(app.tab.run.cancelling);
    tokio::time::timeout(std::time::Duration::from_secs(5), finish(&mut app)).await.expect("stopped");
    assert!(!app.tab.run.executing && !app.tab.run.cancel_failed);
    assert!(!app.notes.status.contains("Couldn't cancel"), "{}", app.notes.status);
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn runs_show_their_tab_at_once_and_f7_waits_for_a_running_query() {
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    run_sql(&mut app, "create table t (id integer primary key)").await;
    // F7 shows QUERY PLAN as it starts, F5 the RESULT tab.
    app.tab.editor.set_text("select * from t");
    app.handle_key(key(KeyCode::F(7)));
    assert!(app.tab.run.executing && app.tab.result_tab == ResultTab::Plan);
    finish(&mut app).await;
    // (Showing the plan moved to the results; back to typing.)
    app.focus = Focus::Editor;
    app.handle_key(key(KeyCode::F(5)));
    assert!(app.tab.run.executing && app.tab.result_tab == ResultTab::Rows);
    // While it runs, F5 says why it does nothing, and F7 waits for it.
    app.handle_key(key(KeyCode::F(5)));
    assert_eq!(said(&app), "One query at a time per session, and one is running here: wait for it, or Esc cancels it");
    assert!(app.notes.editor_note_is_error);
    app.tab.editor.set_text("select id from t where id = 1");
    app.handle_key(key(KeyCode::F(7)));
    assert!(said(&app).starts_with("The plan follows"), "{}", said(&app));
    // In the editor's footer: the results pane still says it's running.
    assert_eq!(app.notes.status, "Running… (Esc to cancel)");
    // Waits for the query, then the plan made after it.
    finish(&mut app).await;
    assert_eq!(app.tab.result_tab, ResultTab::Plan);
    let plan = app.tab.plan.as_ref().map(|p| p.text.as_str()).expect("plan");
    assert!(plan.contains("SEARCH t"), "{plan}");

    // A failed query keeps its error in view: the plan isn't made.
    app.focus = Focus::Editor;
    app.tab.editor.set_text("select nope from t");
    app.handle_key(key(KeyCode::F(5)));
    app.handle_key(key(KeyCode::F(7)));
    finish(&mut app).await;
    assert!(
        app.notes.status.contains("nope") && app.notes.status.ends_with(" · the plan wasn't made"),
        "{}",
        app.notes.status
    );
    assert!(app.tab.run.queued_plan.is_none() && app.tab.result_tab != ResultTab::Plan);
    // Esc stops both the query and the plan waiting for it.
    app.tab.editor.set_text("select * from t");
    app.handle_key(key(KeyCode::F(5)));
    app.handle_key(key(KeyCode::F(7)));
    assert!(app.tab.run.queued_plan.is_some());
    app.handle_key(key(KeyCode::Esc));
    assert!(app.tab.run.queued_plan.is_none());
    finish(&mut app).await;
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn other_tabs_can_be_used_while_a_read_runs() {
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    run_sql(&mut app, "create table t (id integer primary key); insert into t values (1), (2)").await;
    // A page of one row: the read streams.
    app.settings.row_limit = 1;
    app.tab.editor.set_text("select id from t");
    app.handle_key(key(KeyCode::F(5)));
    assert!(app.tab.run.executing && app.tab_running(0) && !app.tab.run.holds_tabs);
    // A new tab opens meanwhile; there, the run is another tab's.
    app.new_tab(None, "select 2", None);
    assert_eq!(app.active_tab, 1);
    assert!(
        app.notes.status.starts_with(
            "One query at a time per session: tab “Query 1” on :memory: is running one: Ctrl+K 1 goes to it"
        ),
        "{}",
        app.notes.status
    );
    assert_eq!(app.running_label(), None, "this tab's results aren't running");
    // A leader of one's own is the one said.
    let overrides =
        std::collections::HashMap::from([("palette".to_string(), crate::config::keys::KeySpec::One("Ctrl+B".into()))]);
    app.keymap = crate::config::keys::KeyMap::new(&overrides).0;
    app.new_tab(None, "select 3", None);
    assert!(app.notes.status.contains(": Ctrl+B 1 goes to it"), "{}", app.notes.status);
    app.handle_key(key(KeyCode::F(5)));
    assert!(said(&app).ends_with("wait for it, or Esc there stops it"), "{}", said(&app));
    // (Esc here says whose it is: `esc_stops_only_its_own_tabs_query_and_others_say_whose_runs`.)
    // The outcome lands in its own tab, and the status bar says so here.
    finish(&mut app).await;
    assert!(app.tab.grid.results.is_none());
    assert!(app.notes.status.starts_with("Query 1: "), "{}", app.notes.status);
    // Its stream was closed while hidden: M runs it again for the rest.
    assert!(app.tab.run.stream.is_none());
    app.switch_tab(0);
    assert!(app.tab.grid.cut_short && app.tab.grid.results.as_ref().unwrap().rows.len() == 1);
    app.focus = Focus::Results;
    app.handle_key(key(KeyCode::Char('M')));
    finish(&mut app).await;
    assert_eq!(app.tab.grid.results.as_ref().unwrap().rows.len(), 2);
    app.focus = Focus::Editor;
    // A write keeps every tab where it is.
    app.tab.editor.set_text("insert into t values (3)");
    app.handle_key(key(KeyCode::F(5)));
    assert!(app.tab.run.executing && app.tab.run.holds_tabs);
    app.switch_tab(1);
    assert_eq!(app.active_tab, 0);
    finish(&mut app).await;
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn result_tabs_messages_and_help() {
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    run_sql(&mut app, "select 1").await;
    run_sql(&mut app, "select nope").await;
    assert_eq!(app.notes.log.iter().filter(|m| m.is_error).count(), 1);
    assert!(app.notes.log.iter().any(|m| m.text.starts_with("Connected to")));

    app.focus = Focus::Results;
    app.handle_key(key(KeyCode::Char(']')));
    assert_eq!(app.tab.result_tab, ResultTab::Messages);
    app.handle_key(key(KeyCode::Char('3')));
    assert_eq!(app.tab.result_tab, ResultTab::Plan);
    app.handle_key(key(KeyCode::Char('[')));
    assert_eq!(app.tab.result_tab, ResultTab::Messages);

    // F1 shows every key; any key but Esc/?/F1 is swallowed.
    app.handle_key(key(KeyCode::F(1)));
    assert!(app.help.visible);
    app.handle_key(key(KeyCode::Char('1')));
    assert!(app.help.visible && app.tab.result_tab == ResultTab::Messages);
    app.handle_key(key(KeyCode::Esc));
    assert!(!app.help.visible);
    // `?` isn't a second key for them: F1 is.
    app.handle_key(key(KeyCode::Char('?')));
    assert!(!app.help.visible);
    // In the editor `?` is just a character.
    app.focus = Focus::Editor;
    app.tab.editor.set_text("");
    app.handle_key(key(KeyCode::Char('?')));
    assert!(!app.help.visible && app.popups.palette.is_none() && app.tab.editor.text() == "?");
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn tabs_keep_their_own_sql_and_results() {
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    run_sql(&mut app, "select 1 as one").await;
    app.handle_key(ctrl('t'));
    assert_eq!((app.tabs.len(), app.active_tab), (2, 1));
    assert!(app.tab.editor.is_empty() && app.tab.grid.results.is_none());
    run_sql(&mut app, "select 2 as two").await;

    app.press_leader("[");
    assert_eq!(app.active_tab, 0);
    assert_eq!(app.tab.editor.text(), "select 1 as one");
    assert_eq!(app.tab.grid.results.as_ref().unwrap().columns, ["one"]);
    app.press_leader("2");
    assert_eq!(app.tab.grid.results.as_ref().unwrap().columns, ["two"]);

    // Closing a tab with unsaved text asks first.
    app.handle_key(ctrl('w'));
    assert!(matches!(app.popups.confirm.as_ref().unwrap().action, ConfirmAction::CloseTab));
    app.handle_key(key(KeyCode::Char('y')));
    assert_eq!((app.tabs.len(), app.active_tab), (1, 0));
    assert_eq!(app.tab.editor.text(), "select 1 as one");
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn save_rename_group_and_search_queries() {
    let (mut app, dir) = connected_app(ConnectionMode::Normal).await;
    // Persist to the temp dir so the restart below has something to load.
    app.data_dir = Some(dir.path().to_path_buf());
    let project = project_id(&app);
    app.load_tabs(&project);
    app.tab.editor.set_text("select * from customers where status = 'paused'");
    app.handle_key(ctrl('s'));
    assert!(app.popups.tab_prompt.is_some());
    type_text(&mut app, "reports/churn");
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.tabs[0].name, "churn");
    assert!(!app.tab_dirty(0));
    app.tab.editor.set_text("select 1");
    assert!(app.tab_dirty(0));
    app.handle_key(ctrl('s')); // saves in place, no prompt
    assert!(app.popups.tab_prompt.is_none() && !app.tab_dirty(0));

    // F4 renames and moves it to another group.
    app.press_leader("t");
    assert_eq!(app.popups.tab_prompt.as_ref().unwrap().text.text(), "reports/churn");
    for _ in 0.."reports/churn".len() {
        app.handle_key(key(KeyCode::Backspace));
    }
    type_text(&mut app, "finance/churn by month");
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.library.iter().next().unwrap().path(), "finance/churn by month");
    assert_eq!(app.tabs[0].name, "churn by month");

    // History entries are searchable too; F3 opens one in a new tab.
    app.handle_key(ctrl('t'));
    run_sql(&mut app, "select 42 as answer").await;
    app.press_leader("l");
    type_text(&mut app, "answer");
    // On the saved queries first: the run is a `]` away.
    assert!(app.library_items().is_empty());
    app.handle_key(key(KeyCode::Char(']')));
    assert!(
        matches!(app.library_items().as_slice(), [LibraryItem::History(sql, Some(_), _)] if sql == "select 42 as answer")
    );
    app.handle_key(key(KeyCode::Enter));
    assert_eq!((app.tabs.len(), app.tab.editor.text().as_str()), (3, "select 42 as answer"));

    // Searching by group finds the saved query; opening it switches to its tab.
    app.press_leader("l");
    type_text(&mut app, "finance");
    assert!(matches!(app.library_items()[0], LibraryItem::Saved(_)));
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.active_tab, 0);

    // Everything survives a restart: tabs, names, links, saved queries.
    app.save_draft();
    let (store, _) = ConnectionStore::load_from(dir.path().join("c.toml"));
    let mut again = App::new(store, None, Some(dir.path().to_path_buf()));
    again.open_project_by_name("p").unwrap();
    assert_eq!(
        again.tabs.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
        ["churn by month", "Query 1", "Query 2"]
    );
    assert_eq!(again.tab_text(1), "select 42 as answer");
    assert_eq!(again.library.len(), 1);
    assert!(!again.tab_dirty(0));
}

#[cfg(all(feature = "sqlite", unix))]
#[tokio::test]
async fn a_delete_that_fails_keeps_the_tab_linked() {
    use std::os::unix::fs::PermissionsExt;
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    let library = tempfile::tempdir().unwrap();
    let folder = library.path().to_path_buf();
    app.library = crate::config::library::Library::load_from(Some(folder.join("q.json"))).0;
    app.tab.editor.set_text("select 1");
    app.handle_key(ctrl('s'));
    type_text(&mut app, "one");
    app.handle_key(key(KeyCode::Enter));
    let saved = app.tabs[0].saved_id.clone().expect("saved");
    // The library's folder can't be written: the delete fails.
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o500)).unwrap();
    if std::fs::write(folder.join("probe"), "").is_ok() {
        return; // Running as root: permissions don't stop it.
    }
    app.press_leader("l");
    app.handle_key(ctrl('d'));
    app.handle_key(key(KeyCode::Char('y')));
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert!(!app.library.is_empty(), "the delete failed");
    assert_eq!(app.tabs[0].saved_id, Some(saved), "still its query's tab");
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn deleting_a_saved_query_unlinks_its_tab() {
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    app.tab.editor.set_text("select 1");
    app.handle_key(ctrl('s'));
    type_text(&mut app, "one");
    app.handle_key(key(KeyCode::Enter));
    app.press_leader("l");
    app.handle_key(ctrl('d'));
    app.handle_key(key(KeyCode::Char('y')));
    assert!(app.library.is_empty());
    assert_eq!(app.tabs[0].saved_id, None);
    app.handle_key(key(KeyCode::Esc));
    assert!(app.popups.library_view.is_none());
}

#[test]
fn old_single_draft_becomes_the_first_tab() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, _) = ConnectionStore::load_from(dir.path().join("c.toml"));
    let id = store.add_project("p").unwrap();
    std::fs::create_dir_all(dir.path().join("drafts")).unwrap();
    std::fs::write(dir.path().join("drafts").join(format!("{id}.sql")), "select 'old draft'").unwrap();
    let mut app = App::new(store, None, Some(dir.path().to_path_buf()));
    app.open_project_by_name("p").unwrap();
    assert_eq!(app.tab.editor.text(), "select 'old draft'");
    app.save_draft();
    assert!(!dir.path().join("drafts").join(format!("{id}.sql")).exists(), "superseded by the tabs file");
}

#[tokio::test]
async fn the_pause_save_runs_in_the_background_and_the_newest_wins() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, _) = ConnectionStore::load_from(dir.path().join("c.toml"));
    let id = store.add_project("p").unwrap();
    let mut app = App::new(store, None, Some(dir.path().to_path_buf()));
    app.open_project_by_name("p").unwrap();
    app.screen = Screen::Query;
    let file = dir.path().join("drafts").join(format!("{id}.json"));
    let saved = || std::fs::read_to_string(&file).unwrap_or_default();

    type_text(&mut app, "select 'typed'");
    app.editing.lint_due = Some(Instant::now());
    app.tick();
    let started = Instant::now();
    while !saved().contains("select 'typed'") {
        assert!(started.elapsed() < Duration::from_secs(5), "never saved");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }

    // A write prepared earlier but finishing later doesn't undo a newer one.
    let older = app.draft_job().unwrap();
    app.tab.editor.set_text("select 'newer'");
    app.draft_job().unwrap().write();
    older.write();
    assert!(saved().contains("select 'newer'"), "{}", saved());
}

#[test]
fn tabs_are_autosaved_when_typing_pauses() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, _) = ConnectionStore::load_from(dir.path().join("c.toml"));
    let id = store.add_project("p").unwrap();
    let mut app = App::new(store, None, Some(dir.path().to_path_buf()));
    app.open_project_by_name("p").unwrap();
    app.screen = Screen::Query;
    type_text(&mut app, "select 'unsaved work'");
    // Simulate the pause: the background syntax check (and autosave) is due.
    app.editing.lint_due = Some(Instant::now());
    app.tick();
    let saved = std::fs::read_to_string(dir.path().join("drafts").join(format!("{id}.json"))).unwrap();
    assert!(saved.contains("select 'unsaved work'"), "{saved}");
}

#[test]
fn the_tab_list_finds_a_tab_by_name_connection_or_sql() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    for i in 2..=12 {
        app.handle_key(ctrl('t'));
        app.tab.editor.set_text(&format!("select {i} from orders_{i}"));
        app.tabs[app.active_tab].name = format!("report {i}");
    }
    let saved_id = app.library.add("saved query", "select original").unwrap();
    app.tabs[app.active_tab].saved_id = Some(saved_id);
    app.tab.editor.set_text("select edited");
    assert!(app.tab_dirty(app.active_tab));
    assert!(app.tab_entry(app.active_tab).contains("edited"), "{}", app.tab_entry(app.active_tab));
    app.handle_key(ctrl('k'));
    app.handle_key(key(KeyCode::Char('g')));
    let palette = app.popups.palette.as_ref().expect("the tab list");
    assert!(palette.tabs_only() && palette.selected == app.active_tab);
    // All of them, the shown one marked.
    assert_eq!(app.palette_items().len(), 12);
    assert!(app.tab_entry(app.active_tab).ends_with("(this one)"), "{}", app.tab_entry(app.active_tab));
    // By the SQL in a tab.
    type_text(&mut app, "orders_7");
    assert_eq!(app.palette_items(), [crate::app::commands::Command::SwitchTab(6)]);
    app.handle_key(key(KeyCode::Enter));
    assert!(app.popups.palette.is_none());
    assert_eq!((app.active_tab, app.tabs[app.active_tab].name.as_str()), (6, "report 7"));
    // By name, then Esc keeps the tab.
    app.handle_key(ctrl('k'));
    app.handle_key(key(KeyCode::Char('g')));
    type_text(&mut app, "report 1");
    assert_eq!(app.palette_items().len(), 3, "reports 10, 11 and 12");
    // Backspace past the start stays in the list (no letters menu there).
    for _ in 0..12 {
        app.handle_key(key(KeyCode::Backspace));
    }
    assert!(app.popups.palette.as_ref().is_some_and(|p| p.tabs_only() && p.searching()));
    app.handle_key(key(KeyCode::Esc));
    assert_eq!(app.active_tab, 6);
}

#[test]
fn the_statement_at_the_cursor_goes_to_the_library_alone() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    app.tab.editor.set_text("select 1;\nselect * from orders where id = 2;\nselect 3;");
    app.tab.editor.set_cursor((1, 5));
    app.run_action(Action::SaveStatement);
    type_text(&mut app, "reports/order two");
    app.handle_key(key(KeyCode::Enter));
    let saved = app.library.iter().find(|q| q.name == "order two").unwrap();
    assert_eq!((saved.group.as_str(), saved.sql.as_str()), ("reports", "select * from orders where id = 2"));
    assert!(saved.changed.is_some());
    // The tab isn't tied to it, and keeps all its text.
    assert!(app.tabs[0].saved_id.is_none());
    assert!(app.tab.editor.text().starts_with("select 1;"));
    // A selection is what's saved, when there is one.
    app.tab.editor.select_offsets(0, 8);
    app.run_action(Action::SaveStatement);
    type_text(&mut app, "one");
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.library.iter().find(|q| q.name == "one").unwrap().sql, "select 1");
}

#[test]
fn closing_the_last_tab_forgets_its_text_for_good() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("c.toml");
    let (mut store, _) = ConnectionStore::load_from(path.clone());
    store.add_project("a").unwrap();
    let mut app = App::new(store, None, Some(dir.path().to_path_buf()));
    app.open_project_by_name("a").unwrap();
    app.tab.editor.insert_str("select 'gone'");
    app.save_draft();
    app.close_tab();
    assert!(app.tab.editor.is_empty());
    // A restart doesn't bring it back.
    let (store, _) = ConnectionStore::load_from(path);
    let mut app = App::new(store, None, Some(dir.path().to_path_buf()));
    app.open_project_by_name("a").unwrap();
    assert!(app.tab.editor.is_empty());
}

#[test]
fn snippets_start_with_everything_when_there_is_no_snippets_group() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    app.library.add("adhoc/top", "select * from orders").unwrap();
    app.run_action(Action::InsertSnippet);
    assert_eq!(app.popups.library_view.as_ref().unwrap().query.text(), "");
    assert_eq!(app.library_items().len(), 1);
    app.popups.library_view = None;
    app.library.add("snippets/now", "select now()").unwrap();
    app.run_action(Action::InsertSnippet);
    assert_eq!(app.popups.library_view.as_ref().unwrap().query.text(), "snippets");
}

#[test]
fn the_library_finds_by_date() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    app.library.add("today", "select 1").unwrap();
    let old = app.library.add("old", "select 2").unwrap();
    app.library.set_changed_for_tests(&old, 1_600_000_000);
    app.history.push("select 3", None);
    app.open_library();
    type_text(&mut app, "@today");
    let items = app.library_items();
    assert!(
        matches!(items.as_slice(), [LibraryItem::Saved(id)] if app.library.get(id).is_some_and(|q| q.changed.is_some())),
        "{items:?}"
    );
    app.handle_key(key(KeyCode::Char(']')));
    assert!(matches!(app.library_items().as_slice(), [LibraryItem::History(sql, Some(_), _)] if sql == "select 3"));
    app.popups.library_view = None;
    app.open_library();
    type_text(&mut app, "@2020-09 select");
    let items = app.library_items();
    assert_eq!(items, [LibraryItem::Saved(old)]);
}

/// A query that ends in a hidden tab is announced (a bell and a desktop
/// notification), with the tab's name, even with the terminal in front.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn a_hidden_tabs_finished_query_is_announced() {
    let (mut app, dir) = test_app();
    app.data_dir = Some(dir.path().to_path_buf());
    let project = project_id(&app);
    let (a, b) = (file_profile("alpha", &dir.path().join("a.db")), file_profile("beta", &dir.path().join("b.db")));
    app.store.upsert(&project, None, a.clone()).unwrap();
    app.store.upsert(&project, None, b.clone()).unwrap();
    app.load_tabs(&project);
    connect_profile(&mut app, &a).await;
    open_in_new_tab(&mut app);
    connect_profile(&mut app, &b).await;
    app.set_terminal_focus(true);
    app.settings.notify_after = 1;
    app.press_leader("1");
    app.tab.editor.set_text("select 1");
    app.handle_key(key(KeyCode::F(5)));
    // As if it had run a while.
    app.tab.run.extra.started = Instant::now().checked_sub(Duration::from_secs(5));
    app.press_leader("2");
    finish(&mut app).await;
    let said = app.take_notification().expect("announced");
    assert!(said.starts_with("Query 1: "), "{said}");
    // Its own tab, shown, with the terminal in front: not announced.
    app.press_leader("1");
    app.tab.editor.set_text("select 2");
    app.handle_key(key(KeyCode::F(5)));
    app.tab.run.extra.started = Instant::now().checked_sub(Duration::from_secs(5));
    finish(&mut app).await;
    assert!(app.take_notification().is_none());
}

#[test]
fn renaming_a_tab_copies_and_pastes() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    app.tabs[0].name = "monthly churn".into();
    app.run_action(Action::RenameTab);
    assert!(app.popups.tab_prompt.is_some());
    // Ctrl+C copies what's typed (not the editor behind it, not quitting).
    app.handle_key(ctrl('c'));
    assert_eq!(app.for_terminal.clipboard.as_deref(), Some("monthly churn"));
    assert!(app.popups.confirm.is_none() && app.popups.tab_prompt.is_some());
    // A paste (the terminal's, or Ctrl+V's from the clipboard) goes in.
    app.handle_key(ctrl('u'));
    app.handle_paste("weekly churn");
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.tabs[0].name, "weekly churn");
}

#[test]
fn a_paste_doesnt_reach_the_library_search_behind_its_delete_question() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    app.library.add("adhoc/top", "select * from orders").unwrap();
    app.run_action(Action::Library);
    app.handle_paste("top");
    assert_eq!(app.popups.library_view.as_ref().unwrap().query.text(), "top");
    app.handle_key(ctrl('d'));
    assert!(app.popups.library_view.as_ref().unwrap().confirm_delete);
    // Pasted while asked: the search stays, and nothing's copied from it.
    app.handle_paste("other");
    assert_eq!(app.popups.library_view.as_ref().unwrap().query.text(), "top");
    assert!(app.prompt_text().is_none());
}

/// Past nine tabs: Ctrl+K 0 and Alt+0 go to the last, Ctrl+K ] and [ step
/// (Ctrl+PgDn is the terminal's own on Linux).
#[test]
fn more_than_nine_tabs_are_reached_by_keys_every_terminal_sends() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    for _ in 0..11 {
        app.handle_key(ctrl('t'));
    }
    app.switch_tab(0);
    app.handle_key(ctrl('k'));
    app.handle_key(key(KeyCode::Char('0')));
    assert_eq!(app.active_tab, 11);
    app.handle_key(ctrl('k'));
    app.handle_key(key(KeyCode::Char('[')));
    assert_eq!(app.active_tab, 10);
    app.handle_key(ctrl('k'));
    app.handle_key(key(KeyCode::Char(']')));
    assert_eq!(app.active_tab, 11);
    app.switch_tab(0);
    app.press_leader("0");
    assert_eq!(app.active_tab, 11);
}

#[test]
fn renaming_a_saved_query_renames_every_tab_tied_to_it() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    let id = app.library.add("one", "select 1").unwrap();
    app.tabs[0].saved_id = Some(id.clone());
    app.new_tab(Some("one".into()), "select 1", Some(id.clone()));
    app.rename_tab();
    app.popups.tab_prompt.as_mut().unwrap().text = LineInput::new("reports/two");
    app.handle_key(key(KeyCode::Enter));
    assert!(app.popups.tab_prompt.is_none());
    assert_eq!(app.tabs.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["two", "two"]);
    assert_eq!(app.library.get(&id).unwrap().path(), "reports/two");
}

#[test]
fn a_tab_whose_saved_query_is_gone_saves_anew() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    let id = app.library.add("one", "select 1").unwrap();
    app.tabs[0].saved_id = Some(id.clone());
    app.tab.editor.set_text("select 2");
    // Deleted elsewhere (another window, say).
    app.library.delete(&id).unwrap();
    app.save_tab();
    assert_eq!(app.tabs[0].saved_id, None, "no longer tied to it");
    app.save_tab();
    assert!(matches!(app.popups.tab_prompt.as_ref().map(|p| &p.kind), Some(TabPromptKind::SaveAs)));
}

/// Keyboard first: Ctrl+D in the tab list closes the tab selected (what a
/// middle click on it does), and the one shown stays shown.
#[test]
fn ctrl_d_in_the_tab_list_closes_the_selected_tab() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    app.new_tab(None, "", None);
    app.tab.editor.set_text("select 'second'");
    app.run_action(Action::TabList);
    let first = app.palette_items().iter().position(|c| *c == crate::app::commands::Command::SwitchTab(0)).unwrap();
    app.popups.palette.as_mut().unwrap().selected = first;
    app.handle_key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL));
    assert_eq!(app.tabs.len(), 1);
    assert_eq!(app.tab.editor.text(), "select 'second'", "the shown one stays");
    assert!(app.popups.palette.is_none());
}

/// In the tab list's search Ctrl+W deletes a word, closing nothing (Ctrl+D
/// closes the one selected).
#[test]
fn ctrl_w_in_the_tab_lists_search_deletes_a_word() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    app.new_tab(None, "", None);
    app.tab.editor.set_text("select 'second'");
    app.run_action(Action::TabList);
    let first = app.palette_items().iter().position(|c| *c == crate::app::commands::Command::SwitchTab(0)).unwrap();
    app.popups.palette.as_mut().unwrap().selected = first;
    // While a search is typed, Ctrl+W deletes a word, closing nothing.
    for c in "select sec".chars() {
        app.handle_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
    }
    app.handle_key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
    assert_eq!(app.tabs.len(), 2, "nothing closed while typing");
    assert_eq!(app.popups.palette.as_ref().unwrap().query.text(), "select ");
    app.handle_key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
    assert_eq!(app.popups.palette.as_ref().unwrap().query.text(), "");
    assert_eq!(app.tabs.len(), 2);
}

/// Closing a tab rebound to a plain letter: in the tab list that letter is
/// typed into the search, never taken for closing.
#[test]
fn a_plain_close_key_is_typed_in_the_tab_list() {
    use crate::config::keys::{KeyMap, KeySpec};
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    app.new_tab(None, "", None);
    let overrides = std::collections::HashMap::from([("close_tab".to_string(), KeySpec::One("x".into()))]);
    app.keymap = KeyMap::new(&overrides).0;
    app.run_action(Action::TabList);
    app.handle_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
    assert_eq!(app.tabs.len(), 2, "nothing closed");
    assert_eq!(app.popups.palette.as_ref().unwrap().query.text(), "x");
}

/// Keyboard first: `w` in the results goes to the shown result's
/// statement in the editor, as a click on the line above it does (`g` is
/// the first row's, as in vim).
#[test]
fn w_in_the_results_goes_to_its_statement() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    app.tab.editor.set_text("select 1;\nselect 2");
    app.open_run_for_tests(10..18);
    app.tab.grid.results = Some(crate::db::QueryOutcome::default());
    app.tab.editor.set_cursor((0, 0));
    app.focus = Focus::Results;
    app.handle_key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::NONE));
    assert_eq!(app.focus, Focus::Editor, "{}", app.notes.status);
    assert_eq!(app.tab.editor.cursor(), (1, 0), "at its start, the rest selected");
}

/// Keyboard first: the top bar's lists open from the keyboard, as a click
/// on them does (Ctrl+K P projects, Ctrl+K O the tab's connection).
#[test]
fn the_top_bars_lists_open_from_the_keyboard() {
    use crate::app::query_screen::palette::PaletteMode;
    let (mut app, _dir) = test_app();
    app.run_action(Action::ProjectList);
    assert!(matches!(app.popups.palette.as_ref().map(|p| &p.mode), Some(PaletteMode::Projects)));
    app.popups.palette = None;
    app.run_action(Action::TabConnection);
    assert!(matches!(app.popups.palette.as_ref().map(|p| &p.mode), Some(PaletteMode::Saved)));
}

/// A menu item picked (not by its key) runs as its key would, nothing more
/// said; the palette lists it first next time, as a shell's history does.
#[test]
fn a_command_reached_without_its_key_comes_first_next_time() {
    use crate::app::commands::Command;
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    app.focus = Focus::Editor;
    app.open_pane_menu_for_tests();
    let menu = app.popups.menu.as_ref().expect("the editor's menu");
    let at = menu.items.iter().position(|i| i.command == Command::Action(Action::Format)).unwrap();
    app.popups.menu.as_mut().unwrap().selected = at;
    app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    app.open_command_list("");
    assert_eq!(app.palette_items().first(), Some(&Command::Action(Action::Format)));
    assert!(app.ran_lately(Command::Action(Action::Format)));
}

/// A refused command says why, and isn't kept; a list to pick
/// from (the watch's intervals) has only its picks, not the command that
/// opened it again; with no snapshots, Ctrl+K C o says how to save one.
#[test]
fn refused_commands_arent_kept_and_pick_lists_have_only_picks() {
    use crate::app::commands::Command;
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    app.run_command_reached(Command::GoToStatement);
    assert!(!app.ran_lately(Command::GoToStatement));
    app.run_action(Action::Watch);
    let items = app.palette_items();
    assert!(!items.is_empty() && items.iter().all(|c| matches!(c, Command::Watch(_))), "{items:?}");
    app.popups.palette = None;
    app.run_command_reached(Command::Action(Action::CompareSnapshot));
    assert!(app.popups.palette.is_none());
    assert!(!app.ran_lately(Command::Action(Action::CompareSnapshot)), "refused: not kept");
    assert!(app.notes.status.contains(&app.keymap.label(Action::SnapshotSchema).to_string()), "{}", app.notes.status);
}

/// `w` on a failed run goes to where that run failed: its own place, kept
/// with it, not the last place gone to; in MESSAGES too; and none once the
/// text's edited.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn w_goes_to_the_shown_runs_own_error() {
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    app.tab.editor.set_text("selec 1");
    run_sql(&mut app, "selec 1").await;
    let first = app.failed_place().expect("a place");
    app.tab.editor.set_text("select 1;\nselect 2;\nselec 3");
    run_sql(&mut app, "select 1;\nselect 2;\nselec 3").await;
    let second = app.failed_place().expect("a place");
    assert_ne!(first, second);
    // The mark moved to the first's place (`g` on its message in MESSAGES):
    // `w` still goes to the shown run's.
    app.tab.error_marker = Some(first);
    assert_eq!(app.failed_place(), Some(second));
    app.run_command_for_tests(crate::app::commands::Command::GoToStatement);
    assert_eq!(app.tab.error_marker, Some(second));
    assert_eq!(app.focus, Focus::Editor);
    // In MESSAGES too.
    app.set_result_tab_for_tests(ResultTab::Messages);
    assert_eq!(app.failed_place(), Some(second));
    // The text edited (the mark gone): no place, it would be wrong.
    app.tab.error_marker = None;
    assert_eq!(app.failed_place(), None);
}

/// A failure with no place (the connection's) isn't sent to an older
/// error's place gone to from MESSAGES.
#[test]
fn a_failure_without_a_place_doesnt_go_to_an_older_ones() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    app.tab.run_error = Some("lost".into());
    app.tab.error_marker = Some(((3, 0), (3, 4)));
    assert_eq!(app.failed_place(), None);
}

/// A menu item run by its own key, refused, isn't kept in the history.
#[test]
fn a_refused_menu_key_isnt_kept() {
    use crate::app::commands::Command;
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    app.focus = Focus::Results;
    app.open_pane_menu_for_tests();
    assert!(app.popups.menu.is_some(), "the results' menu");
    app.handle_key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::NONE));
    assert!(!app.ran_lately(Command::GoToStatement), "nothing ran here: refused");
}

/// A click that runs a command isn't kept in the history (that's the
/// palette's, the menus' and Ctrl+K's).
#[test]
fn a_click_isnt_kept() {
    use crate::app::commands::Command;
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    app.focus = Focus::Results;
    app.run_command_clicked(Command::Action(Action::Zoom));
    assert!(!app.ran_lately(Command::Action(Action::Zoom)));
}

/// Back from a pick list (Backspace past its words) to the letters, then
/// the whole list again: every command, not the picks.
#[test]
fn back_from_a_pick_list_the_whole_list_again() {
    use crate::app::commands::Command;
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    app.run_action(Action::Watch);
    app.popups.palette.as_mut().unwrap().query.clear();
    app.handle_key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
    app.handle_key(KeyEvent::new(KeyCode::Char('/'), KeyModifiers::NONE));
    let items = app.palette_items();
    assert!(items.iter().any(|c| !matches!(c, Command::Watch(_))), "{items:?}");
}

/// A pick list keeps to its kind: the watch's intervals, not the
/// comparisons or snapshots, whatever's left of its words.
#[test]
fn a_pick_list_keeps_to_its_kind() {
    use crate::app::commands::Command;
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    app.run_action(Action::Watch);
    app.popups.palette.as_mut().unwrap().query.clear();
    let items = app.palette_items();
    assert!(!items.is_empty() && items.iter().all(|c| matches!(c, Command::Watch(_))), "{items:?}");
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn ctrl_r_in_the_library_renames_the_query_picked() {
    let (mut app, dir) = connected_app(ConnectionMode::Normal).await;
    app.data_dir = Some(dir.path().to_path_buf());
    let project = project_id(&app);
    app.load_tabs(&project);
    app.tab.editor.set_text("select 1");
    app.handle_key(ctrl('s'));
    type_text(&mut app, "reports/one");
    app.handle_key(key(KeyCode::Enter));
    app.handle_key(ctrl('k'));
    app.handle_key(key(KeyCode::Char('l')));
    assert!(app.popups.library_view.is_some());
    app.handle_key(ctrl('r'));
    assert!(app.popups.tab_prompt.is_some());
    app.handle_key(key(KeyCode::Esc));
    // A past run can't be renamed: it says so.
    app.popups.library_view = None;
    run_sql(&mut app, "select 2").await;
    app.handle_key(ctrl('k'));
    app.handle_key(key(KeyCode::Char('l')));
    type_text(&mut app, "select 2");
    app.handle_key(key(KeyCode::Char(']')));
    assert!(matches!(app.library_items().first(), Some(LibraryItem::History(..))));
    app.handle_key(ctrl('r'));
    assert!(app.popups.tab_prompt.is_none());
    assert!(app.notes.status.contains("Ctrl+S"), "{}", app.notes.status);
}

/// One key per command: the keys given up do nothing now (F3 was the
/// library, F8 commit, Ctrl+O the connections, Alt+2 the second tab,
/// Ctrl+PageUp the tab before, `?` every key, Ctrl+C quit elsewhere).
#[test]
fn the_keys_given_up_do_nothing() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    app.focus = Focus::Results;
    app.new_tab(None, "", None);
    app.switch_tab(0);
    let navigator = app.panes.schema_visible;
    for event in [
        key(KeyCode::F(2)),
        key(KeyCode::F(3)),
        key(KeyCode::F(4)),
        key(KeyCode::F(8)),
        key(KeyCode::F(9)),
        key(KeyCode::F(10)),
        key(KeyCode::F(12)),
        ctrl('o'),
        ctrl('e'),
        KeyEvent::new(KeyCode::Char('2'), KeyModifiers::ALT),
        KeyEvent::new(KeyCode::PageDown, KeyModifiers::CONTROL),
        key(KeyCode::Char('?')),
    ] {
        app.handle_key(event);
        assert_eq!(app.active_tab, 0, "{event:?}");
        assert!(!app.popup_open() && !app.help.visible && !app.panes.zoomed, "{event:?}");
        assert!(matches!(app.screen, Screen::Query) && app.panes.schema_visible == navigator, "{event:?}");
    }
    // Ctrl+C on the projects screen quits nothing (Ctrl+Q does).
    app.screen = Screen::Projects;
    app.handle_key(ctrl('c'));
    assert!(!app.should_quit && app.popups.confirm.is_none());
}
