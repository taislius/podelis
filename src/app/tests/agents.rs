use super::*;

#[test]
fn memory_changes_name_the_fact() {
    use crate::app::windows::memory::{Change, GatewayPurpose};
    let (mut app, _dir) = test_app();
    let project = project_id(&app);
    app.current_project = Some(project.clone());
    // Confirmed or forgotten: the fact as the window showed it (the answer
    // has only its number).
    let shown = Some("orders.total unit euro cents".to_string());
    app.gateway_done(
        GatewayPurpose::MemoryChanged(Change::Confirmed, project.clone(), shown),
        Ok(serde_json::json!({ "id": 8 })),
    );
    assert_eq!(app.notes.status, "Confirmed orders.total unit euro cents");
    // Added: the fact the gateway kept, worded the same way.
    let kept = serde_json::json!({ "id": 9, "subject": "customers.email", "relation": "means", "value": "unique, lower-case" });
    app.gateway_done(GatewayPurpose::MemoryChanged(Change::Remembered, project, None), Ok(kept));
    assert_eq!(app.notes.status, "Remembered customers.email means unique, lower-case");
}

/// The agent activity window: sessions, a session's calls, a call in full,
/// opening one in a tab; and the status bar's note until it's looked at.
#[test]
fn agent_activity_by_session() {
    use crate::agents::{Entry, append, log_path};
    let (mut app, dir) = test_app();
    app.set_data_dir(dir.path().to_path_buf());
    let shared = ConnectionDraft { name: "dev".into(), agents: crate::db::AgentAccess::Read, ..ConnectionDraft::new() };
    app.store.upsert(&project_id(&app), None, shared.to_profile()).unwrap();
    let log = log_path(dir.path(), &project_id(&app));
    let entry = |session: &str, at: &str, sql: &str| Entry {
        session: session.into(),
        at: format!("2026-10-13T{at}:00+03:00"),
        agent: "claude-code".into(),
        agent_version: Some("2.0".into()),
        dir: Some("/src/shop".into()),
        connection: "dev".into(),
        tool: "query".into(),
        sql: sql.into(),
        ..Entry::default()
    };
    append(&log, entry("a", "09:00", "select 1")).unwrap();
    append(&log, Entry { name: Some("billing".into()), ..entry("b", "10:00", "select * from invoices") }).unwrap();
    append(&log, Entry { refused: Some("destructive".into()), ..entry("a", "11:00", "delete from users") }).unwrap();

    // Nothing looked at yet: the note says what's worth a look.
    app.agents.checked = None;
    app.update_agent_alerts();
    assert_eq!(app.agent_note().as_deref(), Some("agents: 1 refused"));

    app.open_agents();
    assert_eq!(app.agent_note(), None, "looked at");
    let labels: Vec<&str> = app.agents_rows().iter().map(|&i| app.agents.sessions[i].label()).collect();
    assert_eq!(labels, ["claude-code", "billing"], "the most recently active first");
    // Only what's worth a look; then search.
    app.handle_agents_key(key(KeyCode::Char('!')));
    assert_eq!(app.agents_rows().len(), 1);
    app.handle_agents_key(key(KeyCode::Char('!')));
    app.handle_agents_key(key(KeyCode::Char('/')));
    for c in "billing".chars() {
        app.handle_agents_key(key(KeyCode::Char(c)));
    }
    app.handle_agents_key(key(KeyCode::Enter));
    assert_eq!(app.agents_rows().len(), 1);
    app.handle_agents_key(key(KeyCode::Char('/')));
    app.handle_agents_key(key(KeyCode::Esc));

    // A session's calls, newest first, and one in full.
    app.handle_agents_key(key(KeyCode::Enter));
    let calls: Vec<&str> = app.agents_rows().iter().map(|&i| app.agents.log[i].entry.sql.as_str()).collect();
    assert_eq!(calls, ["delete from users", "select 1"]);
    app.handle_agents_key(key(KeyCode::Enter));
    let detail = &app.popups.cell_view.as_ref().unwrap().text;
    assert!(detail.contains("Agent       claude-code 2.0") && detail.contains("Refused: destructive"), "{detail}");
    assert_eq!(app.top_overlay(), Some(Overlay::CellView), "in front of the window");
    app.popups.cell_view = None;

    // Open in a tab: named for the agent; the status says where it ran.
    app.handle_agents_key(key(KeyCode::Char('o')));
    assert!(app.agents.view.is_none());
    assert_eq!(app.tab.editor.text(), "delete from users");
    assert_eq!(app.tabs[app.active_tab].name, "claude-code");
    assert!(app.notes.status.contains("ran this on dev"), "{}", app.notes.status);

    // Something new after looking brings the note back.
    append(&log, Entry { changed: Some(3), ..entry("a", "12:00", "update t set x = 1 where id = 1") }).unwrap();
    app.agents.checked = None;
    app.update_agent_alerts();
    assert_eq!(app.agent_note().as_deref(), Some("agents: 1 wrote"));

    // Another project, nothing shared: no note, nothing from this one.
    let other = app.store.add_project("other").unwrap();
    app.open_project(&other);
    assert_eq!(app.agent_note(), None);
    assert!(app.agents.log.is_empty() && app.agents.view.is_none());
}

/// An agent's write waiting for the user: asked about with its SQL and dry
/// run (and a bell); y approves, anything else says no.
#[test]
fn agent_writes_wait_for_your_answer() {
    use crate::agents::{Request, answer, ask, pending_dir, read_answer};
    let (mut app, dir) = test_app();
    app.set_data_dir(dir.path().to_path_buf());
    let shared =
        ConnectionDraft { name: "prod".into(), agents: crate::db::AgentAccess::Approve, ..ConnectionDraft::new() };
    app.store.upsert(&project_id(&app), None, shared.to_profile()).unwrap();
    let pending = pending_dir(dir.path(), &project_id(&app));
    let request = |id: &str| Request {
        id: id.into(),
        agent: "billing".into(),
        connection: "prod".into(),
        production: true,
        sql: "update invoices set paid = true\nwhere id = 7".into(),
        dry_run: "dry run: would change 1 row(s)".into(),
    };
    ask(&pending, &request("1")).unwrap();
    ask(&pending, &request("2")).unwrap();
    app.approvals_tick();
    // A key typed as it appears, or any but y / n / Esc, doesn't answer.
    app.handle_key(key(KeyCode::Char('y')));
    assert_eq!(read_answer(&pending, &"1".into()), None, "too soon");
    app.agents.asked = None;
    app.handle_key(key(KeyCode::Char('x')));
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(read_answer(&pending, &"1".into()), None);
    let confirm = app.popups.confirm.as_ref().unwrap();
    assert_eq!(confirm.message, "billing asks to write on prod (PRODUCTION). Allow it?");
    assert_eq!(
        confirm.details,
        ["update invoices set paid = true", "where id = 7", "", "dry run: would change 1 row(s)"]
    );
    assert!(confirm.danger);
    assert!(app.take_notification().is_some_and(|n| n.contains("billing asks to write")));
    app.handle_key(key(KeyCode::Char('y')));
    assert_eq!(read_answer(&pending, &"1".into()), Some(true));
    // The next one, once this is answered; Esc says no.
    app.approvals_tick();
    app.agents.asked = None;
    app.handle_key(key(KeyCode::Esc));
    assert_eq!(read_answer(&pending, &"2".into()), Some(false));
    app.approvals_tick();
    assert!(app.popups.confirm.is_none());
    // The agent gave up while the question was up.
    ask(&pending, &request("3")).unwrap();
    app.approvals_tick();
    app.agents.asked = None;
    crate::agents::forget(&pending, &"3".into());
    app.handle_key(key(KeyCode::Char('y')));
    assert!(app.notes.status.contains("stopped waiting"), "{}", app.notes.status);
    assert!(!answer(&pending, &"3".into(), true));
}

/// While the agent window is open, new calls don't move its rows; Esc out
/// of a session found by searching goes back to it, still searched.
#[test]
fn agent_window_stays_put() {
    use crate::agents::{Entry, append, log_path};
    let (mut app, dir) = test_app();
    app.set_data_dir(dir.path().to_path_buf());
    let shared = ConnectionDraft { name: "dev".into(), agents: crate::db::AgentAccess::Read, ..ConnectionDraft::new() };
    app.store.upsert(&project_id(&app), None, shared.to_profile()).unwrap();
    let log = log_path(dir.path(), &project_id(&app));
    for (session, at, name) in [("a", "09", "alpha"), ("b", "10", "billing"), ("c", "11", "cron")] {
        let at = format!("2026-10-13T{at}:00:00+03:00");
        let entry =
            Entry { session: session.into(), at, agent: "bot".into(), name: Some(name.into()), ..Entry::default() };
        append(&log, entry).unwrap();
    }
    app.open_agents();
    app.handle_agents_key(key(KeyCode::Char('/')));
    for c in "bill".chars() {
        app.handle_agents_key(key(KeyCode::Char(c)));
    }
    app.handle_agents_key(key(KeyCode::Enter));
    app.handle_agents_key(key(KeyCode::Enter));
    assert_eq!(app.agents.view.as_ref().unwrap().session.map(|i| app.agents.sessions[i].label()), Some("billing"));

    // Another agent call meanwhile: the open window isn't reloaded.
    let late = Entry { session: "d".into(), at: "2026-10-13T12:00:00+03:00".into(), ..Entry::default() };
    append(&log, late).unwrap();
    app.agents.checked = None;
    app.agents_tick();
    assert_eq!(app.agents.sessions.len(), 3);

    app.handle_agents_key(key(KeyCode::Esc));
    let view = app.agents.view.as_ref().unwrap();
    assert_eq!(view.filter.text(), "bill");
    let rows = app.agents_rows();
    assert_eq!(app.agents.sessions[rows[view.selected]].label(), "billing");
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn a_question_puts_the_models_sql_in_the_editor_without_running_it() {
    let answer = "```sql\nSELECT c.country, count(*) AS orders FROM orders o JOIN customers c ON c.id = o.customer_id GROUP BY c.country\n```\nCounts orders per country.";
    let (url, _server) =
        crate::gateway::tests::fake_model(vec![(200, crate::gateway::tests::claude_answer(answer))]).await;
    let dir = tempfile::tempdir().unwrap();
    let config =
        format!("[[models]]\nname = \"near\"\napi = \"anthropic\"\nurl = \"{url}\"\nmodel = \"claude-opus-5-5\"\n");
    let mut app = asking_app(dir.path(), &config).await;
    let _gateway = crate::gateway::tests::start(dir.path(), None);
    app.tab.editor.set_text("select 1;");
    app.focus = Focus::Editor;
    // Ctrl+K q off a question: a question line to type, under the cursor.
    app.run_action(Action::Ask);
    assert_eq!(app.tab.editor.text(), "select 1;\n-- ? ");
    assert!(app.ask.asking.is_none(), "nothing asked yet");
    type_text(&mut app, "orders per country");
    // Ctrl+K q on it asks it.
    app.run_action(Action::Ask);
    assert!(app.ask.asking.is_some() && said(&app).starts_with("Asking…"));
    until_answered(&mut app).await;
    assert_eq!(
        app.tab.editor.text(),
        "select 1;\n-- ? orders per country\n-- ↳ near\n-- Counts orders per country.\n\
         SELECT c.country, count(*) AS orders FROM orders o JOIN customers c ON c.id = o.customer_id GROUP BY c.country;"
    );
    assert!(said(&app).contains("nothing ran"), "{}", said(&app));
    assert!(!app.tab.run.executing && app.tab.grid.results.is_none(), "nothing ran");
    assert_eq!(app.focus, Focus::Editor);
}

/// A key the provider refuses: a window says how to set a new one, and
/// `y` copies the command.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn a_refused_key_says_how_to_set_a_new_one() {
    let refused = r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#;
    let (url, _server) = crate::gateway::tests::fake_model(vec![(401, refused.to_string())]).await;
    let dir = tempfile::tempdir().unwrap();
    let config =
        format!("[[models]]\nname = \"near\"\napi = \"anthropic\"\nurl = \"{url}\"\nmodel = \"claude-opus-5-5\"\n");
    let mut app = asking_app(dir.path(), &config).await;
    let _gateway = crate::gateway::tests::start(dir.path(), None);
    ask_in_editor(&mut app, "orders per country");
    // Meanwhile, the user asks to close the tab (it asks first).
    app.popups.confirm = Some(Confirm {
        message: "Close?".into(),
        details: Vec::new(),
        danger: false,
        action: ConfirmAction::CloseTab,
        offer_transaction: false,
    });
    until_answered(&mut app).await;
    assert!(matches!(app.popups.confirm.as_ref().unwrap().action, ConfirmAction::CloseTab), "not replaced");
    assert!(app.ask.pending_key.is_some());
    // Answered: then the key's window shows.
    app.handle_key(key(KeyCode::Char('n')));
    let confirm = app.popups.confirm.as_ref().expect("a window about the key");
    assert!(confirm.message.contains("“near”"), "{}", confirm.message);
    assert!(confirm.details.iter().any(|d| d.contains("podelis gateway key near")), "{:?}", confirm.details);
    assert!(matches!(&confirm.action, ConfirmAction::CopyKeyCommand(c) if c == "podelis gateway key near"));
    // A key typed as it appeared doesn't close it.
    app.handle_key(key(KeyCode::Char('x')));
    assert!(app.popups.confirm.is_some());
    settle(&mut app);
    app.handle_key(key(KeyCode::Char('y')));
    assert!(app.popups.confirm.is_none());
    assert_eq!(app.for_terminal.clipboard.as_deref(), Some("podelis gateway key near"));
    // It only tells: Ctrl+Q quits all the same.
    app.popups.confirm = Some(Confirm {
        message: String::new(),
        details: Vec::new(),
        danger: false,
        action: ConfirmAction::CopyKeyCommand(String::new()),
        offer_transaction: false,
    });
    app.handle_key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL));
    let quitting =
        app.should_quit || matches!(app.popups.confirm.as_ref().map(|c| &c.action), Some(ConfirmAction::Quit));
    assert!(quitting, "Ctrl+Q went through");
    // Waiting, then asked again: that window is out of date.
    app.popups.confirm = None;
    app.should_quit = false;
    app.ask.pending_key = Some(Confirm {
        message: String::new(),
        details: Vec::new(),
        danger: false,
        action: ConfirmAction::CopyKeyCommand(String::new()),
        offer_transaction: false,
    });
    ask_in_editor(&mut app, "orders per city");
    assert!(app.ask.asking.is_some() && app.ask.pending_key.is_none());
}

#[test]
fn asking_needs_a_saved_connection() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    let before = app.tab.editor.text();
    app.run_action(Action::Ask);
    assert_eq!(app.tab.editor.text(), before, "no question line where it can't be asked");
    assert!(said_error(&app), "{}", said(&app));
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn on_a_saved_connection_the_memory_window_is_its_databases_ontology() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = asking_app(dir.path(), "").await;
    let _gateway = crate::gateway::tests::start(dir.path(), None);
    let mut conn = podelis_ai::memory::open(dir.path(), app.project().unwrap().id.as_str()).await.unwrap();
    // Every database's, this one's, another database's, and a model's guess.
    podelis_ai::memory::add(&mut conn, "revenue", "defined as", "sum(x)", "user", true, "").await.unwrap();
    podelis_ai::memory::add(&mut conn, "orders", "means", "sales", "user", true, "shop").await.unwrap();
    podelis_ai::memory::add(&mut conn, "events", "means", "clicks", "user", true, "analytics").await.unwrap();
    podelis_ai::memory::add(&mut conn, "orders", "is", "a guess", "model:near", false, "shop").await.unwrap();
    drop(conn);
    app.run_action(Action::Memory);
    let facts = |app: &App| -> Vec<String> {
        let view = app.popups.memory_view.as_ref().unwrap();
        view.facts().iter().map(|f| f.value.clone()).collect()
    };
    for _ in 0..50 {
        if app.popups.memory_view.as_ref().is_some_and(|v| !v.loading && !v.lines.is_empty()) {
            break;
        }
        let event = tokio::time::timeout(Duration::from_secs(10), app.poll_db_event()).await.unwrap().unwrap();
        app.handle_db_event(event);
    }
    let view = app.popups.memory_view.as_ref().unwrap();
    assert_eq!(view.database.as_deref(), Some("shop"));
    // The other database's fact isn't here; the rest are, under their lines.
    assert_eq!(facts(&app), ["sales", "sum(x)", "a guess"], "{:?}", view.lines);
    // `c` on the guess (found by its line) confirms it, then `p` moves it to every database.
    let at = view.lines.iter().position(|l| l.fact().is_some_and(|f| f.value == "a guess")).unwrap();
    app.popups.memory_view.as_mut().unwrap().selected = at;
    app.handle_key(key(KeyCode::Char('c')));
    let confirmed = |app: &App| {
        app.popups.memory_view.as_ref().unwrap().facts().iter().any(|f| f.value == "a guess" && f.confirmed)
    };
    for _ in 0..50 {
        if confirmed(&app) {
            break;
        }
        let event = tokio::time::timeout(Duration::from_secs(10), app.poll_db_event()).await.unwrap().unwrap();
        app.handle_db_event(event);
    }
    assert!(confirmed(&app), "{:?}", app.popups.memory_view.as_ref().unwrap().lines);
    let mut conn = podelis_ai::memory::open(dir.path(), app.project().unwrap().id.as_str()).await.unwrap();
    let guess = podelis_ai::memory::list(&mut conn, None, None)
        .await
        .unwrap()
        .into_iter()
        .find(|f| f.value == "a guess")
        .unwrap();
    assert_eq!(guess.database, "shop");
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn the_memory_window_adds_confirms_and_forgets_facts() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = asking_app(dir.path(), "").await;
    let _gateway = crate::gateway::tests::start(dir.path(), None);
    // A model's guess, waiting.
    let mut conn = podelis_ai::memory::open(dir.path(), app.project().unwrap().id.as_str()).await.unwrap();
    podelis_ai::memory::add(&mut conn, "orders.total", "means", "VAT included", "model:near", false, "").await.unwrap();
    drop(conn);
    // No saved connection on the tab: the project's facts, in a list.
    app.connection.form.name.clear();
    app.run_action(Action::Memory);
    until_memory_loaded(&mut app, 1).await;
    assert!(!app.popups.memory_view.as_ref().unwrap().facts()[0].confirmed);
    // `a`: as `podelis memory add`.
    app.handle_key(key(KeyCode::Char('a')));
    type_text(&mut app, "revenue is orders.total minus refunds");
    app.handle_key(key(KeyCode::Enter));
    until_memory_loaded(&mut app, 2).await;
    let added = app.popups.memory_view.as_ref().unwrap().facts()[1].clone();
    assert_eq!((added.relation.as_str(), added.value.as_str()), ("is", "orders.total minus refunds"));
    // `c` on the guess confirms it.
    app.handle_key(key(KeyCode::Char('c')));
    for _ in 0..50 {
        if app.popups.memory_view.as_ref().unwrap().facts()[0].confirmed {
            break;
        }
        let event = tokio::time::timeout(Duration::from_secs(10), app.poll_db_event()).await.unwrap().unwrap();
        app.handle_db_event(event);
    }
    assert!(app.popups.memory_view.as_ref().unwrap().facts()[0].confirmed);
    // `d` forgets the selected one.
    app.handle_key(key(KeyCode::Down));
    app.handle_key(key(KeyCode::Char('d')));
    until_memory_loaded(&mut app, 1).await;
    app.handle_key(key(KeyCode::Esc));
    assert!(app.popups.memory_view.is_none());
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn allowing_the_schema_asks_again_about_the_tab_it_came_from() {
    let dir = tempfile::tempdir().unwrap();
    let config = "[[models]]\nname = \"far\"\napi = \"openai\"\nurl = \"https://models.invalid/v1\"\nmodel = \"x\"\nkey_command = \"echo sk-x\"\n";
    let mut app = asking_app(dir.path(), config).await;
    let _gateway = crate::gateway::tests::start(dir.path(), None);
    ask_in_editor(&mut app, "customers by country");
    // Another tab meanwhile, not connected.
    app.new_tab(None, "", None);
    app.switch_conn(None);
    assert_eq!(app.active_tab, 1);
    until_answered(&mut app).await;
    assert!(app.popups.confirm.is_some());
    settle(&mut app);
    app.handle_key(key(KeyCode::Char('y')));
    let asking = app.ask.asking.as_ref().expect("asked again");
    assert_eq!((asking.question.tab, asking.question.connection.as_str()), (app.tabs[0].id, "shop"));
    // Leaving the project stops it: no answer for a tab of another one.
    app.leave_project();
    assert!(app.ask.asking.is_none());
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn the_sharing_question_waits_for_a_confirmation_already_open() {
    let dir = tempfile::tempdir().unwrap();
    let config = "[[models]]\nname = \"far\"\napi = \"openai\"\nurl = \"https://models.invalid/v1\"\nmodel = \"x\"\nkey_command = \"echo sk-x\"\n";
    let mut app = asking_app(dir.path(), config).await;
    let _gateway = crate::gateway::tests::start(dir.path(), None);
    ask_in_editor(&mut app, "customers by country");
    // Meanwhile, the user asks to close the tab (it asks first).
    app.popups.confirm = Some(Confirm {
        message: "Close?".into(),
        details: Vec::new(),
        danger: false,
        action: ConfirmAction::CloseTab,
        offer_transaction: false,
    });
    until_answered(&mut app).await;
    assert!(matches!(app.popups.confirm.as_ref().unwrap().action, ConfirmAction::CloseTab), "not replaced");
    // Answered: then the sharing question shows, at once.
    app.handle_key(key(KeyCode::Char('n')));
    assert!(matches!(app.popups.confirm.as_ref().unwrap().action, ConfirmAction::ShareSchema { .. }));
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn esc_while_asking_does_its_own_job_first() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = asking_app(
        dir.path(),
        "[[models]]\nname = \"m\"\napi = \"openai\"\nurl = \"http://127.0.0.1:9/v1\"\nmodel = \"x\"\n",
    )
    .await;
    let _gateway = crate::gateway::tests::start(dir.path(), None);
    ask_in_editor(&mut app, "customers");
    assert!(app.ask.asking.is_some());
    // A selection in the editor: Esc drops it, the question goes on.
    app.tab.editor.set_text("select 1");
    app.tab.editor.select_all();
    app.handle_key(key(KeyCode::Esc));
    assert!(app.ask.asking.is_some() && app.tab.editor.selection().is_none());
    // Nothing else to do: Esc stops asking, and says so.
    app.handle_key(key(KeyCode::Esc));
    assert!(app.ask.asking.is_none());
    assert_eq!(said(&app), "Stopped asking");
}

#[test]
fn a_late_memory_answer_for_another_project_is_dropped() {
    let (mut app, _dir) = test_app();
    let shown = app.current_project.clone().unwrap();
    app.popups.memory_view = Some(crate::app::windows::memory::MemoryView { project_id: shown, ..Default::default() });
    let facts = serde_json::json!({ "facts": [{ "id": 1, "subject": "x", "relation": "means", "value": "y" }] });
    let other = crate::app::windows::memory::GatewayPurpose::MemoryList("another-project".into());
    app.gateway_done(other, Ok(facts.clone()));
    assert!(app.popups.memory_view.as_ref().unwrap().lines.is_empty());
    let mine = crate::app::windows::memory::GatewayPurpose::MemoryList(app.current_project.clone().unwrap());
    app.gateway_done(mine, Ok(facts));
    assert_eq!(app.popups.memory_view.as_ref().unwrap().lines.len(), 1);
}

#[test]
fn deleting_a_project_deletes_its_memory() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, _) = ConnectionStore::load_from(dir.path().join("c.toml"));
    let id = store.add_project("gone").unwrap();
    store.add_project("kept").unwrap();
    let mut app = App::new(store, None, Some(dir.path().to_path_buf()));
    let memory = podelis_ai::memory::path(dir.path(), id.as_str());
    std::fs::create_dir_all(memory.parent().unwrap()).unwrap();
    std::fs::write(&memory, "facts").unwrap();
    app.manager.project_selected = app.store.projects.iter().position(|p| p.id == id).unwrap();
    app.delete_selected_project();
    assert!(!memory.exists());
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn closing_another_tab_while_asking_keeps_the_question() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = asking_app(
        dir.path(),
        "[[models]]\nname = \"m\"\napi = \"openai\"\nurl = \"http://127.0.0.1:9/v1\"\nmodel = \"x\"\n",
    )
    .await;
    app.new_tab(None, "", None);
    app.new_tab(None, "", None);
    app.switch_tab(1);
    let asked_tab = app.tabs[1].id;
    app.connection.form.name = "shop".into();
    let _gateway = crate::gateway::tests::start(dir.path(), None);
    ask_in_editor(&mut app, "customers");
    assert_eq!(app.ask.asking.as_ref().unwrap().question.tab, asked_tab);
    // Tab 0 closes: the question keeps the same identity.
    app.switch_tab(0);
    app.close_tab();
    assert_eq!(app.ask.asking.as_ref().map(|a| a.question.tab), Some(asked_tab));
    // Its own tab closes: it stops.
    app.switch_tab(0);
    app.close_tab();
    assert!(app.ask.asking.is_none());
}

#[cfg(sql_engine)] // SQL's own: not with MongoDB alone
/// What an agent wrote in its sandbox comes back as a script: its writes
/// that ran, in order, never its reads or failures.
#[test]
fn an_agents_sandbox_writes_become_a_script() {
    use crate::agents::{Entry, append, log_path};
    let (mut app, dir) = test_app();
    app.set_data_dir(dir.path().to_path_buf());
    let shared =
        ConnectionDraft { name: "dev".into(), agents: crate::db::AgentAccess::Sandbox, ..ConnectionDraft::new() };
    app.store.upsert(&project_id(&app), None, shared.to_profile()).unwrap();
    let log = log_path(dir.path(), &project_id(&app));
    let call = |at: &str, sql: &str| Entry {
        session: "s1".into(),
        at: format!("2026-10-24T{at}:00+03:00"),
        agent: "claude-code".into(),
        connection: "dev".into(),
        tool: "query".into(),
        sql: sql.into(),
        sandbox: Some(1),
        ..Entry::default()
    };
    append(&log, Entry { changed: Some(1), ..call("09:00", "insert into t values (1)") }).unwrap();
    append(&log, call("09:01", "select * from t")).unwrap();
    append(&log, Entry { error: Some("no such table".into()), ..call("09:02", "insert into nope values (1)") })
        .unwrap();
    // In the same second as the insert before it: still after it.
    append(&log, Entry { changed: Some(2), ..call("09:00", "update t set x = 2 where id < 3;") }).unwrap();
    // Another connection's, and a later sandbox's: not in this script.
    append(&log, Entry { connection: "shop".into(), changed: Some(1), ..call("09:04", "insert into s values (9)") })
        .unwrap();
    append(&log, Entry { sandbox: Some(2), changed: Some(1), ..call("09:05", "insert into t values (5)") }).unwrap();
    app.open_agents();
    app.handle_agents_key(key(KeyCode::Enter));
    // Marked in the session's calls.
    let flags: Vec<Option<String>> = app.agents_rows().iter().map(|&i| app.agents.log[i].flag.clone()).collect();
    assert!(flags.contains(&Some("in the sandbox: changed 2 rows".into())), "{flags:?}");
    // On a call of the first sandbox (the newest is the second's, then
    // shop's): its script.
    app.handle_agents_key(key(KeyCode::Down));
    app.handle_agents_key(key(KeyCode::Down));
    app.handle_agents_key(key(KeyCode::Char('s')));
    let script = app.tab.editor.text();
    assert!(script.starts_with("-- What claude-code wrote in its sandbox on dev"), "{script}");
    assert!(script.ends_with("insert into t values (1);\nupdate t set x = 2 where id < 3;\n"), "{script}");
    assert_eq!(app.tabs[app.active_tab].name, "Agent sandbox");
}

/// Asks `question` as a user does: `Ctrl+K q` starts a question line in
/// the editor, the question is typed, `Ctrl+K q` on it asks it.
fn ask_in_editor(app: &mut App, question: &str) {
    app.focus = Focus::Editor;
    app.run_action(Action::Ask);
    type_text(app, question);
    app.run_action(Action::Ask);
}
