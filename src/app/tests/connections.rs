use super::*;

/// Whatever engines the build has (their order isn't this test's).
#[test]
fn toggling_engine_updates_default_port_only() {
    let mut form = ConnectForm::new();
    let first = form.engine;
    form.cycle_engine(true);
    assert_eq!(form.port, form.engine.default_port(), "the default follows the engine");
    form.port = "13306".into();
    form.cycle_engine(false);
    assert_eq!((form.engine, form.port.as_str()), (first, "13306"), "a typed port stays");
}

/// A field of the connection form is edited at its cursor: the arrows,
/// Home and End move it, Delete and Backspace work there, a paste goes in
/// there, and moving to another field puts it at that one's end.
#[test]
fn a_form_field_is_edited_at_its_cursor() {
    let mut form = ConnectForm::new();
    form.focus = ConnectField::Host;
    form.host = "db.internal".into();
    let press = |form: &mut ConnectForm, code| form.edit_field(key(code));
    press(&mut form, KeyCode::Home);
    press(&mut form, KeyCode::Char('x'));
    assert_eq!(form.host, "xdb.internal");
    press(&mut form, KeyCode::Delete);
    assert_eq!(form.host, "xb.internal");
    press(&mut form, KeyCode::Backspace);
    assert_eq!(form.host, "b.internal");
    form.paste_into_field("my-d");
    assert_eq!(form.host, "my-db.internal");
    assert_eq!(form.before_cursor().as_deref(), Some("my-d"), "where the cursor is drawn");
    press(&mut form, KeyCode::End);
    press(&mut form, KeyCode::Left);
    press(&mut form, KeyCode::Backspace);
    assert_eq!(form.host, "my-db.internl");
    form.next_field();
    assert_eq!(form.cursor, None, "another field: at its end");
    form.password = "pw".into();
    form.focus = ConnectField::Password;
    assert_eq!(form.before_cursor().as_deref(), Some("••"), "the password's dots");
}

/// SQLite, and a server engine either side of it (the engines wrap round).
#[cfg(all(feature = "sqlite", any(feature = "postgres", feature = "mysql")))]
#[test]
fn sqlite_form_shows_only_file_fields() {
    let mut form = ConnectForm::new();
    // The first engine is a server's; SQLite is listed after them.
    while form.engine != Engine::Sqlite {
        form.cycle_engine(false);
    }
    assert!(form.host.is_empty() && form.port.is_empty());
    assert_eq!(form.visible_fields().len(), 7);
    assert!(form.params().unwrap_err().contains("file"));
    form.host = "/tmp/x.db".into();
    form.mode = ConnectionMode::ReadOnly;
    let params = form.params().unwrap();
    assert!(params.read_only && params.ssh.is_none());
    form.cycle_engine(false);
    let server = form.engine;
    assert!(!server.is_file_based(), "{server:?}");
    assert_eq!((form.host.as_str(), form.port.as_str()), ("/tmp/x.db", server.default_port()));
    // An empty file name becomes localhost again.
    form.cycle_engine(true);
    form.host.clear();
    form.cycle_engine(false);
    assert_eq!(form.host, "localhost");
}

/// A server's form (the first engine is one when the build has one).
#[cfg(any(feature = "postgres", feature = "mysql"))]
#[test]
fn password_command_replaces_the_password() {
    let mut form = ConnectForm::new();
    form.password = "typed".into();
    assert_eq!(form.params().unwrap().password, "typed");
    form.password_command = "op read 'op://My Vault/db/password'".into();
    let params = form.params().unwrap();
    assert_eq!(params.password, "");
    assert_eq!(params.password_command, ["op", "read", "op://My Vault/db/password"]);
    // Saved as words, shown again as typed.
    let profile = form.to_profile();
    assert_eq!(profile.password_command, params.password_command);
    assert_eq!(ConnectForm::from_profile(&profile, String::new()).password_command, form.password_command);
    form.password_command = "pass show 'db".into();
    assert!(form.params().unwrap_err().contains("unclosed"));
    form.password_command = "'' show".into();
    assert!(form.params().unwrap_err().contains("program is empty"));
    // A file has no password: the command isn't kept for it.
    #[cfg(feature = "sqlite")]
    {
        form.password_command = "pass show db".into();
        while !form.engine.is_file_based() {
            form.cycle_engine(false);
        }
        form.host = "/tmp/x.db".into();
        assert!(form.params().unwrap().password_command.is_empty());
    }
}

#[test]
fn a_missing_keychain_is_blamed_only_without_another_password() {
    let mut form = ConnectForm::new();
    assert_eq!(form.connect_failure("refused"), "refused");
    form.keychain_note = Some("no Secret Service".into());
    assert_eq!(form.connect_failure("denied"), "denied (no saved password: no Secret Service)");
    form.password = "typed".into();
    assert_eq!(form.connect_failure("denied"), "denied");
    form.password.clear();
    form.password_command = "pass show db".into();
    assert_eq!(form.connect_failure("denied"), "denied");
}

#[test]
fn container_search_request_ids_advance_per_search() {
    let mut request = ContainerRequestId::default();
    assert_eq!(request.next(), ContainerRequestId::from_test_id(1));
    assert_eq!(request.next(), ContainerRequestId::from_test_id(2));
}

#[tokio::test]
async fn picking_a_database_container_fills_in_a_new_connection() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Connections;
    app.handle_key(key(KeyCode::Char('c')));
    assert!(app.manager.containers.as_ref().is_some_and(|p| p.loading));
    let profile = ConnectionProfile {
        unknown: crate::config::store::Unknown::default(),
        name: "shop-db".into(),
        engine: Engine::Postgres,
        host: "localhost".into(),
        port: "5433".into(),
        user: "app".into(),
        database: "shop".into(),
        ssl_mode: crate::db::SslMode::Prefer,
        tls: crate::db::TlsFiles::default(),
        mode: ConnectionMode::Normal,
        transaction: None,
        ssh: String::new(),
        timeout: String::new(),
        password_command: vec![
            "docker".into(),
            "exec".into(),
            "shop-db".into(),
            "printenv".into(),
            "POSTGRES_PASSWORD".into(),
        ],
        agents: crate::db::AgentAccess::None,
        legacy_keychain: false,
    };
    let unpublished =
        crate::system::containers::Container { name: "hidden".into(), image: "mysql:9".into(), profile: None };
    let shop = crate::system::containers::Container {
        name: "shop-db".into(),
        image: "postgres:17".into(),
        profile: Some(profile),
    };
    app.containers_found(ContainerRequestId::from_test_id(1), Ok(vec![unpublished, shop]));
    // Not published: nothing to connect to.
    app.handle_key(key(KeyCode::Enter));
    assert!(app.manager.containers.as_ref().and_then(|p| p.note.as_deref()).is_some_and(|m| m.contains("-p")));
    app.handle_key(key(KeyCode::Down));
    assert!(app.manager.containers.as_ref().is_some_and(|p| p.note.is_none()), "the note was about the other row");
    app.handle_key(key(KeyCode::Enter));
    assert!(app.manager.containers.is_none());
    let form = &app.connection.form;
    assert_eq!(app.screen, Screen::Connect);
    assert_eq!((form.name.as_str(), form.port.as_str(), form.user.as_str()), ("shop-db", "5433", "app"));
    assert!(form.original_name.is_none(), "a new connection");
    assert_eq!(form.password_command, "docker exec shop-db printenv POSTGRES_PASSWORD");
    // Esc closes the picker; so does a failure to list.
    app.screen = Screen::Connections;
    app.handle_key(key(KeyCode::Char('c')));
    // A late result of the earlier search is dropped.
    app.containers_found(ContainerRequestId::from_test_id(1), Err("stale".into()));
    assert!(app.manager.containers.as_ref().is_some_and(|p| p.loading && p.error.is_none()));
    app.containers_found(ContainerRequestId::from_test_id(2), Err("docker isn't running".into()));
    assert_eq!(app.manager.containers.as_ref().and_then(|p| p.error.as_deref()), Some("docker isn't running"));
    app.handle_key(key(KeyCode::Esc));
    assert!(app.manager.containers.is_none());
    // Picked again once saved: the saved connection, not a copy.
    let saved = app.connection.form.to_profile();
    app.store.upsert(&project_id(&app), None, saved.clone()).unwrap();
    app.handle_key(key(KeyCode::Char('c')));
    let again = crate::system::containers::Container {
        name: "shop-db".into(),
        image: "postgres:17".into(),
        profile: Some(saved),
    };
    app.containers_found(ContainerRequestId::from_test_id(3), Ok(vec![again]));
    app.handle_key(key(KeyCode::Enter));
    // Opened as `e` would: its saved password is read first.
    assert!(app.manager.loading_profile);
    // The real container search started by `c` may answer first.
    while app.manager.loading_profile {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }
    assert_eq!(app.connection.form.original_name.as_deref(), Some("shop-db"));
    // Through an SSH tunnel it's another server: not the same connection.
    let mut tunneled = app.store.project(&project_id(&app)).unwrap().connections[0].clone();
    tunneled.ssh = "bastion".into();
    app.store.upsert(&project_id(&app), Some("shop-db"), tunneled).unwrap();
    app.screen = Screen::Connections;
    app.handle_key(key(KeyCode::Char('c')));
    let local = crate::system::containers::Container {
        name: "shop-db".into(),
        image: "postgres:17".into(),
        profile: Some(ConnectionProfile { ssh: String::new(), ..app.profiles()[0].clone() }),
    };
    app.containers_found(ContainerRequestId::from_test_id(4), Ok(vec![local]));
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(
        (app.connection.form.original_name.as_deref(), app.connection.form.name.as_str()),
        (None, "shop-db (2)")
    );
}

#[cfg(any(feature = "postgres", feature = "mysql"))]
#[test]
fn ssh_destination_is_trimmed_into_params() {
    let mut form = ConnectForm::new();
    form.ssh = "  me@bastion  ".into();
    assert_eq!(form.params().unwrap().ssh.as_deref(), Some("me@bastion"));
    assert!(form.summary().ends_with("via me@bastion"));
}

#[test]
fn create_rename_and_delete_projects() {
    let dir = tempfile::tempdir().unwrap();
    let (store, _) = ConnectionStore::load_from(dir.path().join("c.toml"));
    let mut app = App::new(store, None, None);
    assert!(matches!(app.screen, Screen::Projects));

    // Enter on "+ New project" prompts; the new project opens right away.
    app.handle_key(key(KeyCode::Enter));
    type_text(&mut app, "shop");
    app.handle_key(key(KeyCode::Enter));
    assert!(matches!(app.screen, Screen::Connections));
    assert_eq!(app.project().unwrap().name, "shop");

    // Esc stays in the project: its tabs, not connected yet.
    app.handle_key(key(KeyCode::Esc));
    assert!(matches!(app.screen, Screen::Query));
    assert_eq!(app.project().unwrap().name, "shop");

    // The project list (as at a start with no project open): duplicate
    // names keep the prompt open.
    app.leave_project();
    assert!(matches!(app.screen, Screen::Projects));
    app.handle_key(key(KeyCode::Char('n')));
    type_text(&mut app, "SHOP");
    app.handle_key(key(KeyCode::Enter));
    assert!(app.manager.project_prompt.is_some());
    assert!(app.manager.project_message.as_ref().unwrap().1);
    app.handle_key(key(KeyCode::Esc));
    assert!(app.manager.project_prompt.is_none());

    app.manager.project_selected = 0;
    app.handle_key(key(KeyCode::Char('r')));
    assert_eq!(app.manager.project_prompt.as_ref().unwrap().text.text(), "shop");
    type_text(&mut app, "-api");
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.store.projects[0].name, "shop-api");
    assert!(matches!(app.screen, Screen::Projects));

    app.handle_key(key(KeyCode::Char('d')));
    assert!(app.manager.confirm_delete_project);
    app.handle_key(key(KeyCode::Char('y')));
    assert_eq!(app.store.projects, Vec::<Project>::new());
    assert!(app.current_project.is_none());
}

#[test]
fn projects_keep_separate_connections_and_history() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, _) = ConnectionStore::load_from(dir.path().join("c.toml"));
    let a = store.add_project("a").unwrap();
    let b = store.add_project("b").unwrap();
    let conn = |name: &str| ConnectionDraft { name: name.into(), ..ConnectionDraft::new() }.to_profile();
    store.upsert(&a, None, conn("local")).unwrap();
    store.upsert(&b, None, conn("local")).unwrap();
    store.upsert(&b, None, conn("staging")).unwrap();
    let mut app = App::new(store, None, Some(dir.path().to_path_buf()));

    app.open_project_by_name("A").unwrap();
    assert_eq!(app.profiles().len(), 1);
    app.history.push("select 'a'", None);
    app.open_project_by_name("b").unwrap();
    assert_eq!(app.profiles().len(), 2);
    assert_eq!(app.history.older(""), None);
    app.open_project_by_name("a").unwrap();
    assert_eq!(app.history.older(""), Some("select 'a'"));
    assert_eq!(app.store.last_project.as_ref(), Some(&a));
    assert!(app.open_project_by_name("nope").is_err());
}

#[test]
fn new_app_preselects_last_project_and_reports_migration() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("c.toml");
    std::fs::write(
        &path,
        "[[connections]]\nname = \"x\"\nengine = \"Postgres\"\nhost = \"h\"\nport = \"1\"\n\
         user = \"u\"\ndatabase = \"d\"\n",
    )
    .unwrap();
    let (mut store, warning) = ConnectionStore::load_from(path);
    let other = store.add_project("other").unwrap();
    store.set_last_project(&other).unwrap();
    let app = App::new(store, warning, None);
    assert_eq!(app.manager.project_selected, 1);
    assert!(app.manager.project_message.as_ref().unwrap().0.contains("Default"));
}

#[test]
fn move_requires_another_project() {
    let (mut app, _dir) = test_app();
    let id = project_id(&app);
    app.store.upsert(&id, None, ConnectionDraft { name: "x".into(), ..ConnectionDraft::new() }.to_profile()).unwrap();
    app.handle_key(key(KeyCode::Char('m')));
    assert!(app.manager.moving_to.is_none());
    assert!(app.manager.connection_message.as_ref().unwrap().1);
    app.store.add_project("other").unwrap();
    app.handle_key(key(KeyCode::Char('m')));
    assert_eq!(app.manager.moving_to, Some(0));
    app.handle_key(key(KeyCode::Esc));
    assert!(app.manager.moving_to.is_none());
    assert_eq!(app.profiles().len(), 1);
}

/// `m` takes a connection's saved password along: under the new
/// project's account, gone from the old one (the tests' in-memory
/// keychain). A server's connection: a file has no password.
#[cfg(any(feature = "postgres", feature = "mysql"))]
#[test]
fn moving_a_connection_moves_its_password() {
    let (mut app, _dir) = test_app();
    let id = project_id(&app);
    let profile = ConnectionDraft { name: "x".into(), ..ConnectionDraft::new() }.to_profile();
    app.store.upsert(&id, None, profile.clone()).unwrap();
    let other = app.store.add_project("other").unwrap();
    let old = crate::config::store::keychain_account(&id, &profile);
    crate::db::keychain::store_password(&old, "s3cret").unwrap();
    app.handle_key(key(KeyCode::Char('m')));
    app.handle_key(key(KeyCode::Enter));
    assert!(app.profiles().is_empty(), "{:?}", app.manager.connection_message);
    let new = crate::config::store::project_account(&other, "x");
    assert_eq!(crate::db::keychain::get_password(&new).unwrap(), "s3cret");
    assert_eq!(crate::db::keychain::get_password(&old).unwrap(), "");
    crate::db::keychain::delete_password(&new).unwrap();
}

#[test]
fn a_rejected_password_is_ready_to_type_again() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Connect;
    app.connection.form.password = "wrong".into();
    app.connection.form.focus = ConnectField::Host;
    let failed = |app: &mut App, err: &str| {
        app.connection.form.connecting = true;
        let generation = app.generation;
        app.handle_db_event(DbEvent::connection(generation, DbEventKind::ConnectFailed(err.to_string())));
    };
    failed(&mut app, "password authentication failed for user \"app\"");
    let form = &app.connection.form;
    assert_eq!((form.password.as_str(), form.focus), ("", ConnectField::Password));
    assert!(form.error.as_deref().unwrap().contains("type the password and press Enter"));
    // A typed password was wrong: the missing keychain isn't the reason.
    app.connection.form.keychain_note = Some("no Secret Service".into());
    app.connection.form.password = "typo".into();
    failed(&mut app, "password authentication failed for user \"app\"");
    assert!(!app.connection.form.error.as_deref().unwrap().contains("no saved password"));
    failed(&mut app, "password authentication failed for user \"app\"");
    assert!(app.connection.form.error.as_deref().unwrap().contains("no saved password"));
    app.connection.form.keychain_note = None;
    // Other failures, and a password command's password, are left alone.
    app.connection.form.password = "pw".into();
    app.connection.form.focus = ConnectField::Host;
    failed(&mut app, "Connection refused (os error 61)");
    assert_eq!((app.connection.form.password.as_str(), app.connection.form.focus), ("pw", ConnectField::Host));
    app.connection.form.password_command = "pass show db".into();
    failed(&mut app, "Access denied for user 'root'@'h' (using password: YES)");
    assert_eq!(app.connection.form.focus, ConnectField::Host);
}

#[tokio::test]
async fn an_address_on_the_first_run_opens_a_default_project_that_keeps_the_tabs() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("c.toml");
    let file = dir.path().join("shop.db");
    std::fs::write(&file, "").unwrap();
    let address = file.to_string_lossy().into_owned();
    let (store, _) = ConnectionStore::load_from(path.clone());
    let mut app = App::new(store, None, Some(dir.path().to_path_buf()));
    app.start(None, Some(&address));
    assert_eq!(app.store.project_by_name("default").map(|p| Some(p.id.clone())), Some(app.current_project.clone()));
    app.tab.editor.insert_str("select 'kept'");
    app.save_draft();
    // The next run, with the same address, finds that project and its tabs.
    let (store, _) = ConnectionStore::load_from(path);
    let mut app = App::new(store, None, Some(dir.path().to_path_buf()));
    app.start(None, Some(&address));
    assert_eq!(app.store.projects.len(), 1);
    assert_eq!(app.tab.editor.text(), "select 'kept'");
}

/// Stopping waiting while an earlier result is looked at: the error goes
/// on the running query's own result, not on the one browsed.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn stopping_waiting_says_so_on_the_runs_own_result() {
    let (mut app, _dir) = connected_file_app(ConnectionMode::Normal).await;
    app.tab.editor.set_text("select 1");
    app.open_run_for_tests(0..8);
    app.tab.grid.results = Some(crate::db::QueryOutcome::default());
    app.open_run_for_tests(0..8);
    let running = app.tab.run_at;
    app.tab.run.executing = true;
    app.tab.run.task = Some(tokio::spawn(std::future::pending()));
    app.show_run(running - 1);
    app.stop_waiting();
    assert_eq!(app.tab.run_at, running, "its own result shown again");
    assert!(app.tab.run_error.as_ref().is_some_and(|e| e.contains("stopped waiting")));
    assert_eq!(app.tab.run_error_cause, ErrorCause::StoppedWaiting);
    app.show_run(running - 1);
    assert!(app.tab.run_error.is_none() && app.tab.grid.results.is_some(), "the browsed one's untouched");
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn a_cancel_the_server_cant_be_told_lets_esc_stop_waiting() {
    let (mut app, _dir) = connected_file_app(ConnectionMode::Normal).await;
    // A run that never ends (as on a link that died), and Esc.
    app.tab.run.executing = true;
    app.tab.run.task = Some(tokio::spawn(std::future::pending()));
    app.handle_key(key(KeyCode::Esc));
    assert!(app.tab.run.cancelling);
    // A server that answers and refuses (no privilege): just said.
    let refused =
        RunEvent::CancelFailed { message: "Access denied; you need the PROCESS privilege".into(), unreachable: false };
    app.handle_db_event(DbEvent::run(app.tab.run.id, refused));
    assert!(!app.tab.run.cancel_failed && !app.connection.state.is_lost() && app.tab.run.executing);
    app.handle_key(key(KeyCode::Esc));
    let failed = RunEvent::CancelFailed {
        message: "pool timed out while waiting for an open connection".into(),
        unreachable: true,
    };
    app.handle_db_event(DbEvent::run(app.tab.run.id, failed));
    // The server can't be reached: its supervisor reports it lost (the
    // failed cancel's message isn't read for that).
    assert!(app.tab.run.cancel_failed && !app.connection.state.is_lost() && app.tab.run.executing);
    let lost = crate::db::Health {
        next_check: None,
        ..crate::db::Health::of(crate::db::HealthState::Lost("unreachable".into()))
    };
    let id = app.connection.slots.active.unwrap();
    app.handle_db_event(DbEvent::conn(id, ConnEvent::Health(lost)));
    assert!(app.connection.state.is_lost());
    assert!(said(&app).starts_with("Couldn't cancel: Esc again stops waiting"), "{}", said(&app));
    // Esc again: no longer waiting; the next run checks the server first.
    app.handle_key(key(KeyCode::Esc));
    assert!(!app.tab.run.executing && app.tab.run.task.is_none() && !app.tab.run.cancel_failed);
    assert!(app.tab.run_error.as_ref().is_some_and(|e| e.contains("stopped waiting")));
    assert!(app.connection.state.is_lost());
    // The next run opens a new session and, the old one having held
    // nothing (no setting, no transaction), is sent on it.
    run_sql(&mut app, "select 7").await;
    assert_eq!(app.tab.grid.results.as_ref().unwrap().rows, vec![vec![Some("7".to_string())]]);
    assert!(!app.connection.state.is_lost());
    // A query that ends after a failed cancel leaves nothing armed.
    app.tab.run.executing = true;
    app.tab.run.task = Some(tokio::spawn(std::future::pending()));
    app.handle_key(key(KeyCode::Esc));
    let failed = RunEvent::CancelFailed { message: "pool timed out".into(), unreachable: true };
    app.handle_db_event(DbEvent::run(app.tab.run.id, failed));
    app.tab.run.task = None;
    app.tab.run.executing = false;
    run_sql(&mut app, "select 8").await;
    assert!(!app.tab.run.cancel_failed, "the next Esc asks the server again");
}

/// A lost connection is its supervisor's to check again (`db::supervisor`);
/// the app shows the countdown meanwhile, and says it's back when it
/// reports so.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn a_lost_connection_is_said_back_when_its_supervisor_reports_it() {
    use crate::db::{Health, HealthState};
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    let id = app.connection.slots.active.unwrap();
    let report = Health::of;
    app.handle_db_event(DbEvent::conn(id, ConnEvent::Health(report(HealthState::Lost("no answer in 5 s".into())))));
    assert!(app.connection.state.is_lost());
    assert!(app.settings.keepalive == 0 && app.wants_ticks(), "ticks for the countdown");
    app.handle_db_event(DbEvent::conn(id, ConnEvent::Health(report(HealthState::Live))));
    assert!(!app.connection.state.is_lost() && !app.wants_ticks());
    assert_eq!(said(&app), "The connection is back");
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn a_connection_can_be_checked_and_reconnected_from_the_results_pane() {
    use crate::app::commands::{Can, Command};

    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    // (Its tables loading answers too: a lost one would be back by them.)
    finish_catalog(&mut app).await;
    app.focus = Focus::Results;
    assert!(matches!(app.can(Command::Action(crate::config::keys::Action::CheckConnection)), Can::Yes));

    app.handle_key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::ALT));
    assert!(app.connection.checking);
    while app.connection.checking {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }

    assert!(!app.connection.state.is_lost());
    assert_eq!(said(&app), "The server is responding");

    app.connection.state.lose();
    assert!(matches!(app.can(Command::Action(crate::config::keys::Action::CheckConnection)), Can::Yes));
    app.handle_key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::ALT));
    assert!(app.connection.checking);
    while app.connection.checking {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }
    assert!(!app.connection.state.is_lost());
    assert_eq!(said(&app), "The connection is back");

    // The palette runs the same command from any pane.
    app.connection.state.lose();
    app.focus = Focus::Editor;
    app.run_command_for_tests(Command::Action(crate::config::keys::Action::CheckConnection));
    assert!(app.connection.checking);
    while app.connection.checking {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }
    assert!(!app.connection.state.is_lost());
}

/// A SQLite connection's timeout stops a query that runs too long.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn sqlite_queries_time_out() {
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    app.connection.form.timeout = "1".into();
    app.tab.editor.set_text("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n) SELECT count(*) FROM n");
    app.handle_key(key(KeyCode::F(5)));
    assert!(app.tab.run.executing);
    tokio::time::sleep(Duration::from_millis(1100)).await;
    app.tick_running();
    tokio::time::timeout(Duration::from_secs(5), finish(&mut app)).await.expect("the query was stopped");
    assert!(app.notes.status.starts_with("Timed out after 1 s"), "{}", app.notes.status);
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn server_syntax_check_after_typing_pause() {
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    app.tab.editor.set_text("select 1;\nselect * fro t");
    check_syntax_now(&mut app).await;
    let hint = app.tab.syntax_hint.clone().expect("server reports the error");
    assert!(hint.source == HintSource::Server && hint.message.contains("syntax error"), "{hint:?}");
    let text = app.tab.editor.text();
    assert_eq!(&text[hint.offset.unwrap()..hint.offset.unwrap() + hint.len.unwrap()], "fro");

    // Unknown tables are reported, unless the script creates objects first.
    app.tab.editor.set_text("select * from nope");
    check_syntax_now(&mut app).await;
    assert!(app.tab.syntax_hint.as_ref().is_some_and(|h| h.message.contains("no such table")));
    app.tab.editor.set_text("create table nope (id int); select * from nope");
    check_syntax_now(&mut app).await;
    assert_eq!(app.tab.syntax_hint, None);

    // Inside a transaction the server isn't asked; the local parser is used.
    run_sql(&mut app, "begin").await;
    app.tab.editor.set_text("select * fro t");
    check_syntax_now(&mut app).await;
    assert!(app.tab.syntax_hint.as_ref().is_some_and(|h| h.source == HintSource::Parser));
}

#[test]
fn connection_urls_fill_the_form() {
    let mut f = ConnectForm::new();
    f.apply_url("postgresql://ann:p%40ss%3Aw@db.example.com:6543/sales?sslmode=require").unwrap();
    assert_eq!(
        (f.engine, f.host.as_str(), f.port.as_str(), f.user.as_str(), f.password.as_str(), f.database.as_str()),
        (Engine::Postgres, "db.example.com", "6543", "ann", "p@ss:w", "sales")
    );
    assert_eq!(f.ssl_mode, SslMode::Require);

    f.apply_url("mysql://root@[::1]/app").unwrap();
    assert_eq!((f.engine, f.host.as_str(), f.port.as_str(), f.password.as_str()), (Engine::MySql, "::1", "3306", ""));

    f.apply_url("sqlite:///var/data/app.db").unwrap();
    assert_eq!((f.engine, f.host.as_str()), (Engine::Sqlite, "/var/data/app.db"));
    f.apply_url("sqlite:local.db?mode=ro").unwrap();
    assert_eq!(f.host, "local.db");

    assert!(f.apply_url("redis://x").unwrap_err().contains("Unsupported"));
}

// Its URLs are PostgreSQL's and MySQL's.
#[cfg(all(feature = "postgres", feature = "mysql"))]
#[test]
fn tls_files_come_from_a_url_and_go_to_the_connection_and_the_saved_profile() {
    let mut f = ConnectForm::new();
    f.apply_url("postgresql://ann@db/sales?sslmode=verify-full&sslrootcert=~/ca.pem&sslcert=/c.pem&sslkey=/k.pem")
        .unwrap();
    let tls =
        crate::db::TlsFiles { ca: Some("~/ca.pem".into()), cert: Some("/c.pem".into()), key: Some("/k.pem".into()) };
    assert_eq!(f.params().unwrap().tls, tls);
    let profile = f.to_profile();
    assert_eq!(profile.tls, tls);
    assert_eq!(crate::config::draft::ConnectionDraft::from_profile(&profile, String::new()).tls(), tls);
    // MySQL's names, and none set: none saved.
    f.apply_url("mysql://root@db/app?ssl-mode=verify_ca&ssl-ca=/ca.pem").unwrap();
    assert_eq!(f.tls().ca.as_deref(), Some("/ca.pem"));
    assert!(crate::db::TlsFiles::typed(" ", "", "").is_empty());
    assert!(crate::db::TlsFiles::expanded("~/ca.pem").is_absolute());
    // A CA file under `require` verifies the server with it.
    let mut f = ConnectForm::new();
    f.apply_url("postgresql://ann@db/sales?sslmode=require&sslrootcert=/ca.pem").unwrap();
    assert_eq!(f.params().unwrap().tls_mode(), SslMode::VerifyCa);
    f.tls_ca.clear();
    assert_eq!(f.params().unwrap().tls_mode(), SslMode::Require);
    // And under `prefer` (the default), as the mysql client takes --ssl-ca.
    let mut f = ConnectForm::new();
    f.apply_url("mysql://u@db/x?ssl-ca=/ca.pem").unwrap();
    assert_eq!((f.ssl_mode, f.params().unwrap().tls_mode()), (SslMode::Prefer, SslMode::VerifyCa));
    f.ssl_mode = SslMode::Disable;
    assert_eq!(f.params().unwrap().tls_mode(), SslMode::Disable, "disable stays");
    // A client certificate under `prefer`: TLS required, no plain fallback.
    let mut f = ConnectForm::new();
    f.tls_cert = "/c.pem".into();
    assert_eq!((f.ssl_mode, f.params().unwrap().tls_mode()), (SslMode::Prefer, SslMode::Require));
    // libpq's `sslrootcert=system`: the system's CAs, verified fully.
    let mut f = ConnectForm::new();
    f.apply_url("postgresql://u@db/x?sslmode=require&sslrootcert=system").unwrap();
    assert_eq!((f.tls_ca.as_str(), f.params().unwrap().tls_mode()), ("", SslMode::VerifyFull));
    // Whichever comes first in the URL.
    let mut f = ConnectForm::new();
    f.apply_url("postgresql://u@db/x?sslrootcert=system&sslmode=require").unwrap();
    assert_eq!(f.params().unwrap().tls_mode(), SslMode::VerifyFull);
}

#[test]
fn tls_files_are_offered_where_tls_is_required_or_one_is_set() {
    // A server's form: a file's has no TLS (with DuckDB alone, none's built).
    let Some(&server) = Engine::BUILT.iter().find(|e| !e.is_file_based()) else { return };
    let mut f = ConnectForm::new();
    f.engine = server;
    let offered = |f: &ConnectForm| f.visible_fields().contains(&ConnectField::TlsCa);
    f.ssl_mode = SslMode::Prefer;
    assert!(!offered(&f));
    f.ssl_mode = SslMode::VerifyFull;
    assert!(offered(&f));
    f.ssl_mode = SslMode::Disable;
    f.tls_key = "/k.pem".into();
    assert!(offered(&f), "one set stays in sight");
    // Emptied while it has the focus: still there, till the focus moves.
    f.focus = ConnectField::TlsKey;
    f.tls_key.clear();
    assert!(f.visible_fields().contains(&ConnectField::TlsKey));
    f.focus = ConnectField::Host;
    assert!(!offered(&f));
}

#[test]
fn pasting_a_url_into_the_connect_form() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Connect;
    app.handle_paste("  mysql://me:secret@db:3307/shop  ");
    assert_eq!((app.connection.form.host.as_str(), app.connection.form.port.as_str()), ("db", "3307"));
    assert!(app.connection.form.info.is_some());
    // Ordinary text still goes into the focused field.
    app.connection.form.focus = ConnectField::Name;
    app.handle_paste("primary");
    assert!(app.connection.form.name.ends_with("primary"));
}

#[test]
fn sql_literals_escape_per_engine() {
    use crate::db::sql_literal;
    assert_eq!(sql_literal("it's", Engine::Postgres), "'it''s'");
    assert_eq!(sql_literal(r"a\b", Engine::Postgres), r"'a\b'");
    assert_eq!(sql_literal(r"a\b'", Engine::MySql), r"'a\\b'''");
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn a_missing_sqlite_file_is_created_only_when_asked_again() {
    let (mut app, dir) = test_app();
    let path = dir.path().join("typo.db");
    app.connection.form = ConnectForm::from_profile(&file_profile("t", &path), String::new());
    app.screen = Screen::Connect;
    app.handle_key(key(KeyCode::Enter));
    assert!(!app.connection.form.connecting && !path.exists());
    let info = app.connection.form.info.clone().unwrap_or_default();
    assert!(info.contains("doesn't exist") && info.contains("Enter again"), "{info}");

    // Another path asks again.
    let other = dir.path().join("other.db");
    app.connection.form.host = other.to_string_lossy().into_owned();
    app.handle_key(key(KeyCode::Enter));
    assert!(!app.connection.form.connecting && !other.exists());

    // Enter again for the same path: created and connected.
    app.handle_key(key(KeyCode::Enter));
    assert!(app.connection.form.connecting);
    while app.connection.form.connecting {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }
    assert!(other.exists() && app.connection.database.is_some());
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn each_tab_keeps_its_own_connection() {
    let (mut app, dir) = test_app();
    let project = project_id(&app);
    let (a, b) = (file_profile("alpha", &dir.path().join("a.db")), file_profile("beta", &dir.path().join("b.db")));
    app.store.upsert(&project, None, a.clone()).unwrap();
    app.store.upsert(&project, None, b.clone()).unwrap();
    connect_profile(&mut app, &a).await;
    run_sql(&mut app, "create table in_alpha (x int)").await;
    finish_catalog(&mut app).await;

    // Ctrl+T shares the connection; Ctrl+O, then `t`, opens another in a
    // new tab.
    app.handle_key(ctrl('t'));
    assert_eq!(app.tabs[1].conn, app.tabs[0].conn);
    open_in_new_tab(&mut app);
    assert!(matches!(app.screen, Screen::Connections));
    assert_eq!((app.tabs.len(), app.active_tab), (3, 2));
    assert!(app.connection.database.is_none());
    connect_profile(&mut app, &b).await;
    run_sql(&mut app, "create table in_beta (y int)").await;
    finish_catalog(&mut app).await;
    assert_eq!(table_names(&app), ["in_beta"]);
    assert_eq!(app.connection.form.name, "beta");

    app.press_leader("1");
    assert_eq!((app.connection.form.name.as_str(), table_names(&app)), ("alpha", vec!["in_alpha".to_string()]));
    run_sql(&mut app, "select count(*) from in_alpha").await;
    assert!(!app.notes.status_is_error, "{}", app.notes.status);

    // Ctrl+K d disconnects only this tab; the others keep theirs.
    app.press_leader("3");
    app.press_leader("d");
    // Asked first (Ctrl+K d is easily pressed for the navigator's `d`).
    assert!(matches!(app.popups.confirm.as_ref().unwrap().action, ConfirmAction::Disconnect));
    app.handle_key(key(KeyCode::Char('y')));
    assert!(matches!(app.screen, Screen::Connections));
    assert!(app.tabs[2].conn.is_none() && app.tabs[0].conn.is_some());
    // Esc goes back to the tabs, dropping the empty unconnected one.
    app.tab.editor.set_text("");
    app.handle_key(key(KeyCode::Esc));
    assert!(matches!(app.screen, Screen::Query));
    assert_eq!(app.tabs.len(), 2);
    assert_eq!(app.connection.form.name, "alpha");
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn a_read_finishes_in_its_tab_while_one_on_another_connection_is_shown() {
    let (mut app, dir) = test_app();
    let project = project_id(&app);
    let (a, b) = (file_profile("alpha", &dir.path().join("a.db")), file_profile("beta", &dir.path().join("b.db")));
    app.store.upsert(&project, None, a.clone()).unwrap();
    app.store.upsert(&project, None, b.clone()).unwrap();
    connect_profile(&mut app, &a).await;
    run_sql(&mut app, "create table here (x int); insert into here values (1)").await;
    finish_catalog(&mut app).await;
    open_in_new_tab(&mut app);
    connect_profile(&mut app, &b).await;
    app.press_leader("1");
    assert_eq!(app.connection.form.name, "alpha");

    app.tab.editor.set_text("select x from here");
    app.handle_key(key(KeyCode::F(5)));
    app.press_leader("2");
    assert_eq!((app.active_tab, app.connection.form.name.as_str()), (1, "beta"));
    finish(&mut app).await;
    // Still on beta's tab, with beta's connection; alpha's tab has its rows.
    assert_eq!((app.active_tab, app.connection.form.name.as_str()), (1, "beta"));
    assert!(app.tab.grid.results.is_none());
    assert!(app.notes.status.starts_with("Query 1: 1 row in"), "{}", app.notes.status);
    app.press_leader("1");
    assert_eq!(app.connection.form.name, "alpha");
    assert_eq!(app.tab.grid.results.as_ref().unwrap().rows, vec![vec![Some("1".to_string())]]);
    // Both connections still work.
    run_sql(&mut app, "select count(*) from here").await;
    assert_eq!(app.tab.grid.results.as_ref().unwrap().rows, vec![vec![Some("1".to_string())]]);
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn comparing_from_the_menu_with_several_picks_from_the_list() {
    use crate::app::commands::Command;
    let (mut app, dir) = test_app();
    let project = project_id(&app);
    let names = ["one", "two", "three"];
    for (i, name) in names.into_iter().enumerate() {
        let profile = file_profile(name, &dir.path().join(format!("{name}.db")));
        app.store.upsert(&project, None, profile.clone()).unwrap();
        if i > 0 {
            open_in_new_tab(&mut app);
        }
        connect_profile(&mut app, &profile).await;
    }
    app.run_command(Command::CompareSchema(None));
    let palette = app.popups.palette.as_ref().expect("a list to pick from");
    assert!(palette.searching());
    let texts: Vec<String> = app.palette_items().iter().map(|c| c.text(&app)).collect();
    for name in ["one", "two"] {
        assert!(texts.iter().any(|t| *t == format!("Compare the schema with {name}")), "{texts:?}");
    }
    // Comparing rows is one key, Ctrl+K C: the same pick, of rows.
    app.popups.palette = None;
    app.press_leader("C");
    let texts: Vec<String> = app.palette_items().iter().map(|c| c.text(&app)).collect();
    assert!(!texts.is_empty() && texts.iter().all(|t| t.starts_with("Compare the query's rows with ")), "{texts:?}");
    // The schema has no key of its own (found by searching): comparing
    // rows is the one with a key.
    let comparing: Vec<_> =
        app.keymap.leader_keys().into_iter().filter(|(_, a)| format!("{a:?}").starts_with("Compare")).collect();
    assert_eq!(comparing, [(vec!['C'], crate::config::keys::Action::CompareRows)]);
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn compare_schemas_and_rows_with_another_tabs_connection() {
    let (mut app, dir) = test_app();
    let project = project_id(&app);
    let (a, b) = (file_profile("staging", &dir.path().join("a.db")), file_profile("prod", &dir.path().join("b.db")));
    app.store.upsert(&project, None, a.clone()).unwrap();
    app.store.upsert(&project, None, b.clone()).unwrap();
    connect_profile(&mut app, &a).await;
    // Nothing to compare with yet.
    app.compare_schema(None);
    assert!(app.notes.status.contains("Open another connection"), "{}", app.notes.status);

    run_sql(&mut app, "create table users (id integer primary key, email text, plan text); create index users_email on users (email); insert into users values (1, 'a', 'free'), (2, 'b', 'pro'), (3, 'c', 'pro')").await;
    finish_catalog(&mut app).await;
    open_in_new_tab(&mut app);
    connect_profile(&mut app, &b).await;
    run_sql(&mut app, "create table users (id integer primary key, email text); insert into users values (1, 'a'), (2, 'bb'), (4, 'd')").await;
    finish_catalog(&mut app).await;
    app.press_leader("1");
    assert_eq!(app.connection.form.name, "staging");

    // The palette offers the other connection by name.
    let texts: Vec<String> = app.palette_items().iter().map(|c| c.text(&app)).collect();
    assert!(texts.iter().any(|t| t == "Compare the schema with prod"), "{texts:?}");

    app.compare_schema(None);
    until_event(&mut app, |k| matches!(k, DbEventKind::SchemaCompared { .. })).await;
    let view = app.popups.cell_view.as_ref().expect("the comparison");
    assert!(view.text.contains("column plan TEXT: only here"), "{}", view.text);
    assert!(view.text.contains("index users_email (email): only here"), "{}", view.text);
    assert!(view.text.contains("ALTER TABLE main.users ADD COLUMN plan TEXT;"), "{}", view.text);

    // `e` opens the SQL in a new tab on prod.
    app.handle_key(key(KeyCode::Char('e')));
    assert_eq!((app.tabs.len(), app.active_tab, app.connection.form.name.as_str()), (3, 2, "prod"));
    assert!(app.tab.editor.text().starts_with("-- Makes prod match staging"), "{}", app.tab.editor.text());

    app.press_leader("1");
    app.tab.editor.set_text("select id, email from users order by id");
    app.compare_rows(None);
    until_event(&mut app, |k| matches!(k, DbEventKind::RowsCompared { .. })).await;
    assert!(app.notes.status.contains("1 only here, 1 only there, 1 changed, 1 the same"), "{}", app.notes.status);
    let rows: Vec<String> = app.tab.grid.results.as_ref().unwrap().rows.iter().map(|r| r[0].clone().unwrap()).collect();
    assert_eq!(rows, ["≠ here", "≠ there", "− here", "+ there"]);
    // A comparison isn't a table: no editing.
    app.focus = Focus::Results;
    app.handle_key(key(KeyCode::Char('c')));
    assert!(app.cell_edit.is_none());

    // Writes aren't compared (they'd run twice).
    app.tab.editor.set_text("delete from users");
    app.compare_rows(None);
    assert!(app.notes.status.contains("Only reads"), "{}", app.notes.status);
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn session_is_restored_on_startup() {
    let (mut app, dir) = test_app();
    app.data_dir = Some(dir.path().to_path_buf());
    let project = project_id(&app);
    app.store.set_last_project(&project).unwrap();
    let (a, b) = (file_profile("alpha", &dir.path().join("a.db")), file_profile("beta", &dir.path().join("b.db")));
    app.store.upsert(&project, None, a.clone()).unwrap();
    app.store.upsert(&project, None, b.clone()).unwrap();
    app.load_tabs(&project);
    connect_profile(&mut app, &a).await;
    run_sql(&mut app, "create table t1 (x int); create table t2 (y int)").await;
    finish_catalog(&mut app).await;
    app.tab.editor.set_text("select 1;\nselect 2");
    app.tab.editor.restore_cursor((1, 3), 0);
    // Expand t2 in the navigator.
    let panel = app.connection.schema.as_mut().unwrap();
    let t2 = panel.tables.iter().position(|t| t.info.name == "t2").unwrap();
    panel.tables[t2].expanded = true;
    open_in_new_tab(&mut app);
    connect_profile(&mut app, &b).await;
    app.tab.editor.set_text("select 'beta'");
    app.press_leader("1");
    app.focus = Focus::Schema;
    app.save_draft();

    // A new app (a restart) with the same config.
    let (store, _) = ConnectionStore::load_from(dir.path().join("c.toml"));
    let mut app = App::new(store, None, Some(dir.path().to_path_buf()));
    app.restore_session();
    assert!(matches!(app.screen, Screen::Query));
    assert_eq!(app.tabs.len(), 2);
    assert_eq!(app.active_tab, 0);
    assert_eq!((app.tab.editor.cursor_row, app.tab.editor.cursor_col), (1, 3));
    assert_eq!(app.focus, Focus::Schema);
    // The reopening card waits a moment before showing (a fast reopen never does).
    assert!(app.splash.as_ref().is_some_and(|s| !s.shown) && app.splash_due().is_some());
    app.show_splash();
    assert!(app.splash.as_ref().is_some_and(|s| s.shown));
    while !app.reconnecting().is_empty() || app.connection.schema.as_ref().is_none_or(|s| s.loading) {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }
    assert!(app.splash.is_none(), "gone once everything is reopened");
    assert_eq!(app.connection.form.name, "alpha");
    let panel = app.connection.schema.as_ref().unwrap();
    assert!(panel.tables.iter().any(|t| t.info.name == "t2" && t.expanded));
    app.press_leader("2");
    assert_eq!((app.connection.form.name.as_str(), app.tab.editor.text().as_str()), ("beta", "select 'beta'"));

    // A database file that's gone isn't recreated as an empty one.
    std::fs::remove_file(dir.path().join("b.db")).unwrap();
    let (store, _) = ConnectionStore::load_from(dir.path().join("c.toml"));
    let mut app = App::new(store, None, Some(dir.path().to_path_buf()));
    app.restore_session();
    while !app.reconnecting().is_empty() {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }
    assert!(!dir.path().join("b.db").exists());
    assert!(app.notes.status.contains("doesn't exist"), "{}", app.notes.status);
    // The card stays, saying which failed and why, until a key: it isn't
    // gone before it can be read.
    let splash = app.splash.as_ref().expect("kept while one failed");
    assert!(splash.shown);
    assert!(
        splash.done.iter().any(|(name, e)| name == "beta" && e.as_deref().is_some_and(|e| e.contains("doesn't exist")))
    );
    app.handle_key(key(KeyCode::Esc));
    assert!(app.splash.is_none());
    // Once the key cleared the status bar, its tab still says it, in words.
    app.press_leader("2");
    assert!(app.connection.database.is_none());
    let (name, why) = app.tab_connection_failure().expect("said on its tab");
    assert_eq!(name, "beta");
    assert!(why.contains("doesn't exist"), "{why}");
    app.press_leader("1");
    assert!(app.tab_connection_failure().is_none(), "the other tab is connected");
    app.press_leader("2");
    // Once it's back, a run in its tab opens it again and goes ahead: no
    // need to pick the connection again, or to restart.
    std::fs::write(dir.path().join("b.db"), "").unwrap();
    app.handle_key(key(KeyCode::F(5)));
    assert!(said(&app).starts_with("Reconnecting to beta"), "{}", said(&app));
    while app.tab.grid.results.is_none() {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }
    assert!(app.tab_connection_failure().is_none(), "reopened: no longer said as failed");
    assert_eq!(app.connection.form.name, "beta");
    assert_eq!(app.tab.grid.results.as_ref().unwrap().rows, vec![vec![Some("beta".to_string())]]);
    // Disconnected on purpose: a run says so, and doesn't open it again.
    app.disconnect();
    app.screen = Screen::Query;
    app.handle_key(key(KeyCode::F(5)));
    assert!(app.reconnecting().is_empty() && app.connection.database.is_none());
    assert!(said(&app).contains("isn't connected"), "{}", said(&app));

    // With restore_session = false it stays on the projects screen.
    let (store, _) = ConnectionStore::load_from(dir.path().join("c.toml"));
    let mut app = App::new(store, None, Some(dir.path().to_path_buf()));
    app.settings.restore_session = false;
    app.restore_session();
    assert!(matches!(app.screen, Screen::Projects));
}

#[tokio::test]
async fn queries_are_cancelled_at_the_connection_timeout() {
    for engine in Engine::BUILT {
        let Some(sleep) = crate::db::tests::test_sql(engine).sleep else { continue };
        let Some((mut app, _dir)) = live_app(engine, "podelis_timeout").await else { continue };
        app.connection.form.timeout = "1".into();
        app.tab.editor.set_text(&sleep.replace("{s}", "10"));
        app.handle_key(key(KeyCode::F(5)));
        let started = Instant::now();
        while app.tab.run.executing {
            tokio::select! {
                event = app.poll_db_event() => app.handle_db_event(event.unwrap()),
                () = tokio::time::sleep(std::time::Duration::from_millis(200)) => app.tick_running(),
            }
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(5), "{engine:?}");
        // Stopped with an error, or early with a result (MySQL's SLEEP).
        assert!(app.notes.status.starts_with("Timed out after 1 s"), "{engine:?}: {}", app.notes.status);
    }
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn connection_info_keepalive_and_diagnostics() {
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    app.show_connection_info();
    while app.popups.cell_view.is_none() {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }
    let info = &app.popups.cell_view.as_ref().unwrap().text;
    assert!(info.contains("Journal mode") && info.contains("Latency"), "{info}");
    app.popups.cell_view = None;

    // Keep-alive: switched on, the connection's supervisor checks it (at
    // once, then each heartbeat), and its latency comes with the report.
    app.settings.keepalive = 1;
    app.connection.latency = None;
    assert!(app.wants_ticks(), "the heartbeat to pass on");
    app.tick_running();
    while app.connection.latency.is_none() {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }

    let report = app.diagnostics();
    assert!(report.contains(env!("CARGO_PKG_VERSION")) && report.contains(file_engine().label()), "{report}");
    assert!(!report.contains(":memory:"), "no file names or hosts: {report}");
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn heartbeat_can_be_switched_on_and_reports_a_lost_connection() {
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    assert_eq!(app.settings.keepalive, 0, "off by default");
    app.run_action(crate::config::keys::Action::Heartbeat);
    assert_eq!(app.settings.keepalive, 30);
    // Passed on with the next tick: checked right away.
    app.tick_running();
    while app.connection.latency.is_none() {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }
    assert!(!app.connection.state.is_lost());
    // A check asked for that fails: lost, and said with a hint.
    app.pinged(Err(("connection refused".into(), crate::app::Ping::Failed)));
    assert!(app.connection.state.is_lost() && app.notes.status.contains("hint:"), "{}", app.notes.status);
    run_sql(&mut app, "select 1").await;
    assert!(!app.connection.state.is_lost());
    // A check that comes back after another connection is shown is said
    // by its reports, not taken for the one shown now.
    let checked = app.connection.slots.active.unwrap();
    app.connection.checking = true;
    app.switch_conn(None);
    assert!(!app.connection.checking, "none on the one shown now");
    app.handle_db_event(DbEvent::conn(
        checked,
        ConnEvent::Pinged(Err(("old connection failed".into(), crate::app::Ping::Failed))),
    ));
    assert!(!app.connection.state.is_lost(), "a late check cannot poison the new connection state");
    assert!(!app.connection.slot_mut(checked).unwrap().checking);
    app.run_action(crate::config::keys::Action::Heartbeat);
    assert_eq!(app.settings.keepalive, 0);
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn the_projects_pane_switches_adds_renames_and_deletes_over_the_work() {
    let (mut app, dir) = test_app();
    app.data_dir = Some(dir.path().to_path_buf());
    let first = project_id(&app);
    let second = app.store.add_project("second").unwrap();
    let a = file_profile("alpha", &dir.path().join("a.db"));
    app.store.upsert(&first, None, a.clone()).unwrap();
    app.load_tabs(&first);
    connect_profile(&mut app, &a).await;
    app.tab.editor.set_text("select 'kept'");

    // Ctrl+K p shows the projects, the current one selected.
    show_projects(&mut app);
    assert!(matches!(app.screen, Screen::Projects));
    assert_eq!(app.store.projects[app.manager.project_selected].id, first);
    // The current one: its connections; Esc goes back to the work.
    app.handle_key(key(KeyCode::Enter));
    assert!(matches!(app.screen, Screen::Connections));
    app.handle_key(key(KeyCode::Esc));
    assert!(matches!(app.screen, Screen::Query) && app.connection.database.is_some());

    // Rename the other one, then switch to it.
    show_projects(&mut app);
    app.manager.project_selected = app.store.projects.iter().position(|p| p.id == second).unwrap();
    app.handle_key(key(KeyCode::Char('r')));
    for _ in 0.."second".len() {
        app.handle_key(key(KeyCode::Backspace));
    }
    type_text(&mut app, "reports");
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.store.project(&second).unwrap().name, "reports");
    // The open project can't be deleted from here.
    app.manager.project_selected = app.store.projects.iter().position(|p| p.id == first).unwrap();
    app.handle_key(key(KeyCode::Char('d')));
    assert!(app.manager.project_message.as_ref().is_some_and(|(m, _)| m.contains("switch to another")));
    app.manager.project_selected = app.store.projects.iter().position(|p| p.id == second).unwrap();
    app.handle_key(key(KeyCode::Enter));
    assert!(matches!(app.screen, Screen::Connections));
    assert_eq!(app.current_project.as_ref(), Some(&second));
    assert!(app.connection.database.is_none());

    // Back to the first: its tab comes back and reconnects.
    app.screen = Screen::Query;
    show_projects(&mut app);
    app.manager.project_selected = app.store.projects.iter().position(|p| p.id == first).unwrap();
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.current_project.as_ref(), Some(&first));
    assert!(matches!(app.screen, Screen::Query));
    assert_eq!(app.tab.editor.text(), "select 'kept'");
    while app.connection.database.is_none() {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }
    assert_eq!(app.connection.form.name, "alpha");

    // Delete the other project; then a new one opens straight away.
    show_projects(&mut app);
    app.manager.project_selected = app.store.projects.iter().position(|p| p.id == second).unwrap();
    app.handle_key(key(KeyCode::Char('d')));
    app.handle_key(key(KeyCode::Char('y')));
    assert!(app.store.project(&second).is_none());
    app.handle_key(key(KeyCode::Char('n')));
    type_text(&mut app, "fresh");
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.project().map(|p| p.name.as_str()), Some("fresh"));
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn the_connections_pane_connects_edits_and_goes_back() {
    let (mut app, dir) = test_app();
    let project = project_id(&app);
    let (a, b) = (file_profile("alpha", &dir.path().join("a.db")), file_profile("beta", &dir.path().join("b.db")));
    for path in [&a.host, &b.host] {
        std::fs::write(path, b"").unwrap();
    }
    app.store.upsert(&project, None, a.clone()).unwrap();
    app.store.upsert(&project, None, b.clone()).unwrap();
    connect_profile(&mut app, &a).await;
    app.tab.editor.set_text("select 'alpha'");

    // Ctrl+K p, then Tab into the open project's connections; Shift+Tab
    // back to the projects (← → don't move between the panes).
    show_projects(&mut app);
    app.handle_key(key(KeyCode::Right));
    assert!(matches!(app.screen, Screen::Projects));
    app.handle_key(key(KeyCode::Tab));
    assert!(matches!(app.screen, Screen::Connections));
    app.handle_key(key(KeyCode::BackTab));
    assert!(matches!(app.screen, Screen::Projects));
    app.handle_key(key(KeyCode::Tab));
    assert!(matches!(app.screen, Screen::Connections));

    // `t` on a connection connects it right away, in a new tab (Enter
    // would make it this tab's).
    app.manager.connection_selected = 1;
    app.handle_key(key(KeyCode::Char('t')));
    while app.connection.database.is_none() || app.connection.form.connecting || app.manager.loading_profile {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }
    assert!(matches!(app.screen, Screen::Query));
    assert_eq!((app.tabs.len(), app.connection.form.name.as_str()), (2, "beta"));
    assert_eq!(app.tab_text(0), "select 'alpha'");

    // Tab edits the settings in place, without a new tab: the tab keeps its
    // connection, and gets its form back when the editing ends.
    show_projects(&mut app);
    app.handle_key(key(KeyCode::Tab));
    app.manager.connection_selected = 0;
    app.handle_key(key(KeyCode::Tab));
    while app.manager.loading_profile {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }
    assert!(matches!(app.screen, Screen::Connect));
    assert_eq!(app.connection.form.original_name.as_deref(), Some("alpha"));
    assert_eq!((app.tabs.len(), app.active_tab), (2, 1));
    // The tabs saved meanwhile still name this tab's connection.
    assert_eq!(app.tab_connection_name(1).as_deref(), Some("beta"));
    app.handle_key(key(KeyCode::Esc));
    assert!(matches!(app.screen, Screen::Connections));
    assert_eq!(app.connection.form.name, "beta");
    app.handle_key(key(KeyCode::Esc));
    assert!(matches!(app.screen, Screen::Query));
    assert_eq!((app.tabs.len(), app.active_tab), (2, 1));
    assert!(app.connection.database.is_some());

    // Connecting from the edited form opens a new tab for it.
    show_projects(&mut app);
    app.handle_key(key(KeyCode::Tab));
    app.manager.connection_selected = 0;
    app.handle_key(key(KeyCode::Tab));
    while app.manager.loading_profile {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }
    app.handle_key(key(KeyCode::Enter));
    while app.connection.form.connecting {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }
    assert_eq!((app.tabs.len(), app.active_tab), (3, 2));
    assert_eq!(app.connection.form.name, "alpha");
    app.press_leader("2");
    assert_eq!(app.connection.form.name, "beta");

    // Looking at the projects and going back changes nothing.
    show_projects(&mut app);
    app.handle_key(key(KeyCode::Esc));
    assert!(matches!(app.screen, Screen::Query));
    assert_eq!((app.tabs.len(), app.connection.form.name.as_str()), (3, "beta"));
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn leaving_the_panes_drops_a_password_still_being_read() {
    let (mut app, dir) = test_app();
    let project = project_id(&app);
    let a = file_profile("alpha", &dir.path().join("a.db"));
    app.store.upsert(&project, None, a).unwrap();
    app.handle_key(key(KeyCode::Enter));
    assert!(app.manager.loading_profile);
    // Clicking the project's name in the top bar.
    app.open_manager(Screen::Projects);
    assert!(!app.manager.loading_profile && matches!(app.screen, Screen::Projects));
    // The password arrives late: it no longer opens the form or connects.
    let event = app.poll_db_event().await.unwrap();
    app.handle_db_event(event);
    assert!(matches!(app.screen, Screen::Projects));
    assert!(!app.connection.form.connecting);
}

#[test]
fn looking_at_the_projects_keeps_an_empty_tab() {
    let (mut app, _dir) = test_app();
    app.screen = Screen::Query;
    app.new_tab(None, "", None);
    assert_eq!(app.tabs.len(), 2);
    show_projects(&mut app);
    app.handle_key(key(KeyCode::Esc));
    assert!(matches!(app.screen, Screen::Query));
    assert_eq!(app.tabs.len(), 2);
    // So does picking a connection and not taking one: the tab was there.
    app.press_leader("o");
    app.handle_key(key(KeyCode::Esc));
    assert_eq!(app.tabs.len(), 2);
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn a_new_connection_is_kept_once_it_works() {
    let (mut app, dir) = test_app();
    let file = dir.path().join("shop.db");
    let connect = async |app: &mut App, name: &str| {
        app.connection.form = ConnectForm::new();
        app.connection.form.engine = file_engine();
        app.connection.form.host = file.to_string_lossy().into_owned();
        app.connection.form.name = name.into();
        let db = Database::connect(app.connection.form.params().unwrap()).await.unwrap();
        let generation = app.generation;
        app.handle_db_event(DbEvent::connection(generation, DbEventKind::Connected(db)));
    };
    // Unnamed: named after the file, and saved in the project.
    connect(&mut app, "").await;
    let saved = |app: &App| app.profiles().iter().map(|p| p.name.clone()).collect::<Vec<_>>();
    assert_eq!(saved(&app), vec!["shop.db"]);
    assert!(app.notes.status.contains("Saved as 'shop.db'"), "{}", app.notes.status);
    // Another unnamed one to the same place is that saved one, not a copy.
    connect(&mut app, "").await;
    assert_eq!(saved(&app), vec!["shop.db"]);
    assert!(app.notes.status.contains("Already saved as 'shop.db'"), "{}", app.notes.status);
    assert_eq!(app.connection.form.original_name.as_deref(), Some("shop.db"));
    // Named, it's saved under that name even if it goes to the same place.
    connect(&mut app, "shop copy").await;
    assert_eq!(saved(&app), vec!["shop.db", "shop copy"]);
    // A saved connection opened again isn't saved twice.
    let profile = app.profiles()[0].clone();
    app.connection.form = ConnectForm::from_profile(&profile, String::new());
    let db = Database::connect(app.connection.form.params().unwrap()).await.unwrap();
    let generation = app.generation;
    app.handle_db_event(DbEvent::connection(generation, DbEventKind::Connected(db)));
    assert_eq!(saved(&app).len(), 2);
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn open_connections_are_listed_gone_to_and_closed() {
    let (mut app, dir) = test_app();
    let project = project_id(&app);
    let (a, b) = (file_profile("alpha", &dir.path().join("a.db")), file_profile("beta", &dir.path().join("b.db")));
    app.store.upsert(&project, None, a.clone()).unwrap();
    app.store.upsert(&project, None, b.clone()).unwrap();
    connect_profile(&mut app, &a).await;
    app.tabs[0].name = "orders".into();
    app.handle_key(ctrl('t'));
    app.tabs[1].name = "refunds".into();
    open_in_new_tab(&mut app);
    connect_profile(&mut app, &b).await;
    app.tabs[2].name = "users".into();
    // More rows than are fetched at first: its result is open (holding a
    // session) until the tab is hidden; closing the connection then
    // doesn't wait on it.
    run_sql(&mut app, "with recursive n(i) as (select 1 union all select i + 1 from n where i < 5000) select i from n")
        .await;
    assert!(app.tab.run.stream.is_some(), "a result with more to fetch");

    // Ctrl+K j: each connection with its tabs, the shown one's first.
    app.handle_key(ctrl('k'));
    app.handle_key(key(KeyCode::Char('j')));
    let items = app.palette_items();
    assert!(app.popups.palette.as_ref().is_some_and(crate::app::query_screen::palette::Palette::conns_only));
    assert_eq!(items.len(), 2);
    let entries: Vec<String> = items.iter().map(|c| app.palette_command_text(*c)).collect();
    assert!(
        entries[0].starts_with("beta") && entries[0].contains("users") && entries[0].ends_with("(this one)"),
        "{entries:?}"
    );
    assert!(entries[1].starts_with("alpha") && entries[1].contains("orders, refunds"), "{entries:?}");

    // Enter on the shown tab's own: the list stays and says what can be
    // done.
    app.handle_key(key(KeyCode::Enter));
    assert!(app.popups.palette.is_some(), "still open");
    assert!(said(&app).contains("Ctrl+D closes it"), "{}", said(&app));
    // Found by a tab's name; Enter goes to its first tab.
    type_text(&mut app, "refunds");
    app.handle_key(key(KeyCode::Enter));
    assert_eq!((app.active_tab, app.connection.form.name.as_str()), (0, "alpha"));

    // Ctrl+D closes the other one, asking first; its tab is disconnected.
    app.handle_key(ctrl('k'));
    app.handle_key(key(KeyCode::Char('j')));
    app.handle_key(key(KeyCode::Down));
    app.handle_key(ctrl('d'));
    let confirm = app.popups.confirm.as_ref().expect("asked first");
    assert!(matches!(confirm.action, ConfirmAction::CloseConnection(_)), "{}", confirm.message);
    assert!(confirm.message.contains("beta") && confirm.message.contains("users"), "{}", confirm.message);
    app.handle_key(key(KeyCode::Char('y')));
    assert!(app.tabs[2].conn.is_none() && app.tabs[0].conn.is_some() && app.tabs[1].conn == app.tabs[0].conn);
    assert_eq!(said(&app), "Closed beta");
    assert!(app.tab_run(2).is_some_and(|r| r.stream.is_none()), "a hidden tab holds no stream");
    assert_eq!(app.parked_connections().len(), 0);

    // The shown one too: its tabs stay, unconnected, on the query screen.
    run_sql(&mut app, "create table t (x int)").await;
    app.handle_key(ctrl('k'));
    app.handle_key(key(KeyCode::Char('j')));
    app.handle_key(ctrl('d'));
    app.handle_key(key(KeyCode::Char('y')));
    assert!(matches!(app.screen, Screen::Query) && app.tabs.iter().all(|t| t.conn.is_none()));
    assert!(app.connection.database.is_none());
    // Nothing open: the list says so instead of opening empty.
    app.handle_key(ctrl('k'));
    app.handle_key(key(KeyCode::Char('j')));
    assert!(app.popups.palette.is_none());
}

/// Ctrl+X in the connections list closes them all, asking first.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn every_open_connection_is_closed_at_once() {
    let (mut app, dir) = test_app();
    let project = project_id(&app);
    let (a, b) = (file_profile("alpha", &dir.path().join("a.db")), file_profile("beta", &dir.path().join("b.db")));
    app.store.upsert(&project, None, a.clone()).unwrap();
    app.store.upsert(&project, None, b.clone()).unwrap();
    connect_profile(&mut app, &a).await;
    open_in_new_tab(&mut app);
    connect_profile(&mut app, &b).await;
    app.handle_key(ctrl('k'));
    app.handle_key(key(KeyCode::Char('j')));
    app.handle_key(ctrl('x'));
    let confirm = app.popups.confirm.as_ref().expect("asked first");
    assert!(confirm.message.contains("all 2"), "{}", confirm.message);
    app.handle_key(key(KeyCode::Char('y')));
    assert!(app.tabs.iter().all(|t| t.conn.is_none()) && app.parked_connections().is_empty());
    assert_eq!(said(&app), "Closed 2 connections");
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn closing_a_connection_says_its_transaction_goes() {
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    run_sql(&mut app, "create table t (x int)").await;
    run_sql(&mut app, "begin; insert into t values (1)").await;
    app.handle_key(ctrl('k'));
    app.handle_key(key(KeyCode::Char('j')));
    let entry = app.palette_command_text(app.palette_items()[0]);
    assert!(entry.contains("transaction open"), "{entry}");
    app.handle_key(ctrl('d'));
    let confirm = app.popups.confirm.as_ref().unwrap();
    assert!(confirm.danger && confirm.message.contains("rolled back"), "{}", confirm.message);
}

/// `Ctrl+K s l`: the server's load, as its own views say it (a
/// diagnostics window).
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn the_servers_load_is_shown() {
    let (mut app, _dir) = Box::pin(connected_app(ConnectionMode::Normal)).await;
    app.run_action(Action::ServerLoad);
    while app.popups.cell_view.is_none() {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }
    let view = app.popups.cell_view.as_ref().unwrap();
    assert!(view.title.starts_with("SERVER LOAD"), "{}", view.title);
    assert!(view.text.contains("Size (bytes)") && view.text.contains("Journal mode"), "{}", view.text);
    assert!(!view.text.contains("not readable"), "{}", view.text);
    // SQLite keeps no sums of statements' runs: no section for them.
    assert!(!view.text.contains("Longest-running"), "{}", view.text);
}

/// The server load's longest-running statements: their sums, then their
/// text on a line; none kept yet; why they can't be read.
#[test]
fn the_longest_running_statements_are_said() {
    use crate::app::query_screen::slow_statements;
    let statement = podelis_core::db::SlowStatement {
        query: "SELECT *\n  FROM t WHERE id = $1".into(),
        calls: 4,
        total_ms: 12_300.0,
        mean_ms: 3_075.0,
        rows: 40,
    };
    let mut text = String::new();
    slow_statements(&mut text, Ok(Some(vec![statement])));
    assert_eq!(
        text,
        "\nLongest-running statements, all their runs together\n  12.30 s in all, runs: 4, 3.08 s a run, rows: 40\n    \
         SELECT * FROM t WHERE id = $1\n"
    );
    let mut text = String::new();
    slow_statements(&mut text, Ok(Some(Vec::new())));
    assert!(text.ends_with("  None kept yet\n"), "{text}");
    let mut text = String::new();
    slow_statements(&mut text, Err(anyhow::anyhow!("performance_schema is off")));
    assert!(text.ends_with("  Not readable: performance_schema is off\n"), "{text}");
    let mut text = String::new();
    slow_statements(&mut text, Ok(None));
    assert!(text.is_empty());
}

/// While a query runs, the server's word on its session: gone, or waiting
/// for a statement a while, is said, and Esc then stops waiting at once
/// (the next run reconnects); not stopped by itself, as a pooler may run
/// it on another session. Busy leaves it; an error reading the sessions
/// isn't a lost link (a dropped link left a
/// SELECT waiting with nothing said).
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn the_running_querys_session_is_watched_on_the_server() {
    use crate::app::SessionSeen;
    use crate::db::OwnSession;
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    let start = |app: &mut App| {
        app.tab.run.executing = true;
        app.tab.run.since = Some(Instant::now());
        app.tab.run.extra.on_session = true;
        app.tab.run.cancel_failed = false;
        app.tab.run.db = app.connection.database.clone();
        app.tab.run.task = Some(tokio::spawn(std::future::pending::<()>()));
        app.connection.state.answered();
    };
    start(&mut app);
    app.session_seen(SessionSeen::Said(Some(OwnSession::Busy)));
    app.session_seen(SessionSeen::Said(Some(OwnSession::Idle(3))));
    app.session_seen(SessionSeen::Failed("access denied".into()));
    assert!(app.tab.run.executing && !app.connection.state.is_lost() && !app.tab.run.cancel_failed);
    assert!(!app.tab.run.extra.on_session, "not asked again after an error");

    for seen in [
        SessionSeen::Said(Some(OwnSession::Idle(45))),
        SessionSeen::Said(Some(OwnSession::Gone)),
        SessionSeen::NoAnswer,
    ] {
        start(&mut app);
        let what = format!("{seen:?}");
        app.session_seen(seen);
        assert!(app.tab.run.executing && app.connection.state.is_lost() && app.tab.run.cancel_failed, "{what}");
        // No cancel was asked: the run's line says the session looks lost,
        // not that the server didn't take a cancel.
        assert!(app.tab.run.session_lost, "{what}");
        let last = app.notes.log.last().map(|m| m.text.clone()).unwrap_or_default();
        assert!(last.contains("Esc stops waiting"), "{what}: {last}");
        // Esc: stops waiting, the session given up on.
        let task = app.tab.run.task.as_ref().unwrap().abort_handle();
        app.handle_key(key(KeyCode::Esc));
        assert!(!app.tab.run.executing, "{what}");
        tokio::task::yield_now().await;
        assert!(task.is_finished(), "{what}: the wait is stopped");
    }
}

/// A server that let the login in, then stops answering (a network half
/// up, a lock on its catalog): the navigator says the tables didn't load,
/// and how to try again, rather than staying blank or "Loading…" for good.
#[tokio::test]
async fn tables_that_dont_load_in_time_are_said() {
    for engine in [Engine::MySql, Engine::Postgres].into_iter().filter(|e| Engine::BUILT.contains(e)) {
        let Some((db, params)) = crate::db::tests::own_live_db(engine, "podelis_stall").await else { continue };
        db.close().await;
        let proxy = StallProxy::start((params.host.clone(), params.port)).await;
        let (mut app, _dir) = test_app();
        let form = &mut app.connection.form;
        (form.engine, form.host, form.port) = (engine, "127.0.0.1".into(), proxy.port.to_string());
        (form.user, form.password, form.database) =
            (params.user.clone(), params.password.clone(), params.database.clone());
        form.ssl_mode = crate::db::SslMode::Disable;
        let db = Database::connect(app.connection.form.params().unwrap()).await.unwrap();
        let generation = app.generation;
        app.handle_db_event(DbEvent::connection(generation, DbEventKind::Connected(db)));
        finish_catalog(&mut app).await;
        assert!(app.connection.schema.as_ref().unwrap().error.is_none(), "{engine:?} loads through the proxy");

        proxy.stall.store(true, std::sync::atomic::Ordering::SeqCst);
        app.load_catalog();
        let started = std::time::Instant::now();
        finish_catalog(&mut app).await;
        let panel = app.connection.schema.as_ref().unwrap();
        let error = panel.error.as_deref().unwrap_or_default();
        assert!(error.contains("didn't load in 2 s"), "{engine:?}: {error}");
        assert!(started.elapsed() < std::time::Duration::from_secs(6), "{engine:?}: not waited for without end");
        proxy.stall.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

/// A connection being opened again has its slot from the start, and the
/// tabs that used it point at it: what arrives is for that slot and that
/// attempt. One from an earlier attempt (a retry since), or for a slot
/// that's gone, opens nothing.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn a_reopened_connection_is_for_its_slot_and_attempt() {
    let (mut app, dir) = test_app();
    let project = project_id(&app);
    let a = file_profile("alpha", &dir.path().join("a.db"));
    app.store.upsert(&project, None, a.clone()).unwrap();
    std::fs::write(dir.path().join("a.db"), "").unwrap();
    app.connection.slots.tab_connections = vec![Some("alpha".into())];
    app.retry_tab_connection(a.clone(), crate::config::keys::Action::Run);
    let id = app.tabs[0].conn.expect("its slot, at once");
    assert_eq!(app.connection.slots.active, Some(id), "shown: the tab's connection is the one opening");
    assert!(matches!(app.connection.state, crate::app::ConnState::Opening { .. }));
    assert_eq!(app.reconnecting(), ["alpha"]);
    let crate::app::ConnState::Opening { attempt } = app.connection.state else { unreachable!() };
    // An earlier attempt's answer: not this one's.
    let form = crate::app::ConnectForm::from_profile(&a, String::new());
    let db = Database::connect(form.params().unwrap()).await.unwrap();
    app.apply_restored(&project, id, attempt - 1, form, Ok(db));
    assert!(app.connection.database.is_none() && app.connection.state.is_opening());
    // This one's.
    while app.connection.state.is_opening() {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }
    assert!(app.connection.database.is_some() && app.connected());
    finish_catalog(&mut app).await;
    assert_eq!(app.connection.state, crate::app::ConnState::Ready { verified: true }, "its tables answered");
}

/// A connection that didn't reopen, then opened by hand in one of its
/// tabs: its other tabs use that one too, not the failed one, so closing
/// a tab doesn't land on one saying it couldn't reconnect while the
/// connection works.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn a_connection_opened_by_hand_is_its_failed_tabs_too() {
    let (mut app, dir) = test_app();
    let project = project_id(&app);
    let a = file_profile("alpha", &dir.path().join("a.db"));
    app.store.upsert(&project, None, a.clone()).unwrap();
    std::fs::write(dir.path().join("a.db"), "").unwrap();
    app.new_tab(None, "", None);
    app.switch_tab(0);
    app.connection.slots.tab_connections = vec![Some("alpha".into()), Some("alpha".into())];
    app.retry_tab_connection(a.clone(), crate::config::keys::Action::Run);
    let failed = app.tabs[0].conn.unwrap();
    assert_eq!(app.tabs[1].conn, Some(failed), "both tabs on the one being reopened");
    let crate::app::ConnState::Opening { attempt } = app.connection.state else { panic!() };
    let form = crate::app::ConnectForm::from_profile(&a, String::new());
    app.apply_restored(&project, failed, attempt, form, Err("connection refused".into()));
    assert!(app.tab_connection_failure().is_some());
    // Opened by hand (Ctrl+O) in the first tab.
    connect_profile(&mut app, &a).await;
    let opened = app.tabs[0].conn.unwrap();
    assert_ne!(opened, failed);
    assert_eq!(app.tabs[1].conn, Some(opened), "the other tab uses it too");
    assert!(app.connection.state_of(failed).is_none(), "the failed one is gone");
    app.close_tab();
    assert!(app.tab_connection_failure().is_none() && app.connected(), "{:?}", app.connection.state);
}

/// With the heartbeat on, the other tabs' connections are checked too (each
/// by its supervisor), and what's found is theirs: shown in the tab list,
/// and in the status bar once the tab is shown.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn a_hidden_tabs_connection_is_checked_too() {
    use crate::db::{Health, HealthState};
    let (mut app, dir) = test_app();
    let project = project_id(&app);
    let (a, b) = (file_profile("alpha", &dir.path().join("a.db")), file_profile("beta", &dir.path().join("b.db")));
    app.store.upsert(&project, None, a.clone()).unwrap();
    app.store.upsert(&project, None, b.clone()).unwrap();
    connect_profile(&mut app, &a).await;
    open_in_new_tab(&mut app);
    connect_profile(&mut app, &b).await;
    app.press_leader("1");
    finish_catalog(&mut app).await;
    let hidden = app.tabs[1].conn.unwrap();
    app.settings.keepalive = 30;
    assert!(app.wants_ticks());
    app.tick_running();
    // Its supervisor checked it, though hidden: its report is its own.
    while app.connection.slot_mut(hidden).unwrap().latency.is_none() {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }
    assert_eq!(app.connection.state_of(hidden), Some(&crate::app::ConnState::Ready { verified: true }));
    // Lost while hidden: its tab says so in the list, and the bar once shown.
    app.connection.slot_mut(hidden).unwrap().state.lose_for_tests();
    assert!(app.connection_entry(hidden).contains("connection lost"), "{}", app.connection_entry(hidden));
    // A hidden tab's session reopened: its open transaction is gone, and
    // that's said at once, not when its tab is shown.
    app.connection.slot_mut(hidden).unwrap().txn = TxnState::Open;
    let reconnected = Health { reconnects: 1, ..Health::of(HealthState::Reconnected) };
    app.handle_db_event(DbEvent::conn(hidden, ConnEvent::Health(reconnected)));
    let slot = app.connection.slot_mut(hidden).unwrap();
    assert_eq!(slot.txn, TxnState::Idle);
    assert_eq!(slot.state, crate::app::ConnState::Ready { verified: true }, "back");
    assert!(app.notes.status.contains("the open transaction was lost"), "{}", app.notes.status);
    app.connection.slot_mut(hidden).unwrap().state.lose_for_tests();
    app.press_leader("2");
    assert!(app.connection.state.is_lost());
}

/// `D` in the navigator lists the server's databases, this tab's picked;
/// the one picked opens as the tab's connection, with that database, and
/// its tables are listed. The connection before stays the other tabs'.
#[cfg(feature = "mysql")]
#[tokio::test]
async fn live_another_database_opens_for_the_tab_mysql() {
    Box::pin(another_database_opens_for_the_tab(Engine::MySql)).await;
}

#[cfg(feature = "postgres")]
#[tokio::test]
async fn live_another_database_opens_for_the_tab_postgres() {
    Box::pin(another_database_opens_for_the_tab(Engine::Postgres)).await;
}

async fn another_database_opens_for_the_tab(engine: Engine) {
    let Some((server, mut params)) = crate::db::tests::own_live_db(engine, "podelis_pick_a").await else { return };
    // The two databases (MySQL's own_live_db made the first), each with a
    // table of its own.
    for (name, table) in [("podelis_pick_a", "only_in_a"), ("podelis_pick_b", "only_in_b")] {
        if engine == Engine::Postgres {
            // No IF NOT EXISTS: another run may make it meanwhile.
            if let Err(e) = server.run(&format!("CREATE DATABASE {name}"), 1).await {
                assert!(format!("{e:#}").contains("already exists"), "{e:#}");
            }
        } else {
            server.run(&format!("CREATE DATABASE IF NOT EXISTS {name}"), 1).await.unwrap();
        }
        params.database = name.to_string();
        let db = crate::db::Database::connect(params.clone()).await.unwrap();
        db.run(&format!("CREATE TABLE IF NOT EXISTS {table} (x int)"), 1).await.unwrap();
        db.close().await;
    }
    server.close().await;
    params.database = "podelis_pick_a".into();
    let db = crate::db::Database::connect(params.clone()).await.unwrap();
    let (mut app, _dir) = live_app_on(db, params).await;
    finish_catalog(&mut app).await;
    assert!(table_names(&app).contains(&"only_in_a".to_string()), "{:?}", table_names(&app));
    let before = app.tabs[0].conn;
    app.focus = Focus::Schema;
    app.handle_key(key(KeyCode::Char('D')));
    until_event(&mut app, |k| matches!(k, DbEventKind::DatabasesListed(_))).await;
    let palette = app.popups.palette.as_ref().expect("the databases, listed");
    assert!(matches!(palette.mode, crate::app::query_screen::palette::PaletteMode::Databases(_)));
    let entries: Vec<String> = app.palette_items().into_iter().map(|c| c.text(&app)).collect();
    let here = &entries[app.popups.palette.as_ref().unwrap().selected];
    assert!(here.starts_with("podelis_pick_a") && here.contains("this one"), "{engine:?}: {entries:?}");
    type_text(&mut app, "podelis_pick_b");
    app.handle_key(key(KeyCode::Enter));
    until_event(&mut app, |k| matches!(k, DbEventKind::DatabaseOpened(..))).await;
    finish_catalog(&mut app).await;
    assert!(app.popups.palette.is_none());
    assert_eq!(app.connection.form.database, "podelis_pick_b");
    assert_ne!(app.tabs[0].conn, before, "a connection of its own");
    assert_eq!(table_names(&app), ["only_in_b"], "{engine:?}");
}

/// A tab with no connection open (one that didn't reopen, say) reads its
/// SQL as its connection's engine would, not the blank form's default:
/// MySQL's `SET @id = …` isn't flagged as wrong.
#[cfg(all(feature = "mysql", feature = "sqlite"))]
#[tokio::test]
async fn a_tab_without_its_connection_reads_sql_as_its_engine() {
    let (mut app, dir) = test_app();
    let project = project_id(&app);
    let mut work = crate::config::store::file_profile("work", &dir.path().join("w.db"));
    work.engine = Engine::MySql;
    work.host = "127.0.0.1".into();
    app.store.upsert(&project, None, work).unwrap();
    app.connection.form.engine = Engine::Postgres;
    assert_eq!(app.engine(), Engine::MySql, "the project's one engine");
    app.tab.editor.set_text("SET @id = 123456;\nSELECT @id");
    check_syntax_now(&mut app).await;
    assert_eq!(app.tab.syntax_hint, None);
}

/// Renaming the open project is in Ctrl+K's list: it asks for the name on
/// the projects screen, the project picked, and Enter renames it.
#[test]
fn the_open_project_is_renamed_from_the_command_list() {
    let (mut app, _dir) = test_app();
    let before = app.project().unwrap().name.clone();
    app.run_command_for_tests(crate::app::commands::Command::RenameProject);
    assert_eq!(app.screen, Screen::Projects);
    let prompt = app.manager.project_prompt.as_ref().expect("asks for the name");
    assert_eq!(prompt.text.text(), before);
    app.handle_key(ctrl('u'));
    type_text(&mut app, "renamed");
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.project().unwrap().name, "renamed");
}

/// Ctrl+O, then Enter on a connection: this tab's from now on (the one it
/// had stays for its other tabs); one open already in another tab is
/// joined, not opened again. Not while this tab has a transaction open:
/// `t` opens it in a new tab then.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn enter_on_a_connection_makes_it_this_tabs() {
    let (mut app, dir) = test_app();
    let project = project_id(&app);
    std::fs::write(dir.path().join("b.db"), "").unwrap();
    let (a, b) = (file_profile("alpha", &dir.path().join("a.db")), file_profile("beta", &dir.path().join("b.db")));
    app.store.upsert(&project, None, a.clone()).unwrap();
    app.store.upsert(&project, None, b.clone()).unwrap();
    connect_profile(&mut app, &a).await;
    app.handle_key(ctrl('t'));
    let alpha = app.tabs[0].conn;
    // The second tab moves to beta (once it's open); the first keeps alpha.
    app.press_leader("o");
    app.manager.connection_selected = 1;
    app.handle_key(key(KeyCode::Enter));
    until_event(&mut app, |k| matches!(k, DbEventKind::DatabaseOpened(..))).await;
    assert_eq!(app.tabs.len(), 2, "no new tab");
    assert_eq!(app.connection.form.name, "beta");
    assert_eq!(app.tabs[0].conn, alpha);
    let beta = app.tabs[1].conn;
    assert_ne!(beta, alpha);
    // Back to alpha in this tab: the open one is joined.
    app.press_leader("o");
    app.manager.connection_selected = 0;
    app.handle_key(key(KeyCode::Enter));
    assert!(matches!(app.screen, Screen::Query));
    assert_eq!(app.tabs[1].conn, alpha, "joined, not opened again");
    // With a transaction open here, Enter doesn't take the tab away from it.
    app.connection.txn = TxnState::Open;
    app.press_leader("o");
    app.manager.connection_selected = 1;
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.tabs[1].conn, alpha);
    let said = app.manager.connection_message.as_ref().map(|(m, _)| m.as_str()).unwrap_or_default();
    assert!(said.contains("t opens"), "{said}");
}

/// Enter on a connection open in another tab joins it only while it's open
/// to what the saved one reaches now (edited since to another file: a new
/// one is opened), and not while that tab has a transaction open on it
/// (this tab's SQL would run in it).
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn enter_doesnt_join_an_open_transaction_or_an_old_target() {
    let (mut app, dir) = test_app();
    let project = project_id(&app);
    std::fs::write(dir.path().join("b.db"), "").unwrap();
    let (a, b) = (file_profile("alpha", &dir.path().join("a.db")), file_profile("beta", &dir.path().join("b.db")));
    app.store.upsert(&project, None, a.clone()).unwrap();
    app.store.upsert(&project, None, b.clone()).unwrap();
    connect_profile(&mut app, &a).await;
    let alpha = app.tabs[0].conn;
    app.handle_key(ctrl('t'));
    app.press_leader("o");
    app.manager.connection_selected = 1;
    app.handle_key(key(KeyCode::Enter));
    until_event(&mut app, |k| matches!(k, DbEventKind::DatabaseOpened(..))).await;
    let beta = app.tabs[1].conn;
    assert_ne!(beta, alpha);
    // The first tab's transaction is open on alpha: not joined.
    app.connection.slot_mut(alpha.unwrap()).unwrap().txn = TxnState::Open;
    app.press_leader("o");
    app.manager.connection_selected = 0;
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.tabs[1].conn, beta, "still beta");
    let said = format!("{} {}", said(&app), app.manager.connection_message.as_ref().map_or("", |(m, _)| m));
    assert!(said.contains("transaction open in another tab"), "{said}");
    app.connection.slot_mut(alpha.unwrap()).unwrap().txn = TxnState::Idle;
    // Alpha edited to another file since it was opened: a new connection,
    // not the old one's.
    let moved = file_profile("alpha", &dir.path().join("a2.db"));
    std::fs::write(dir.path().join("a2.db"), "").unwrap();
    app.store.upsert(&project, Some("alpha"), moved).unwrap();
    app.press_leader("o");
    app.manager.connection_selected = 0;
    app.handle_key(key(KeyCode::Enter));
    until_event(&mut app, |k| matches!(k, DbEventKind::DatabaseOpened(..))).await;
    assert_ne!(app.tabs[1].conn, alpha, "not the old target's");
    assert!(app.connection.form.host.ends_with("a2.db"), "{}", app.connection.form.host);
}

/// Enter on another connection, from a connected tab: the tab keeps its
/// connection while the new one opens, and swaps once it's open (the old
/// one closed, no other tab using it); one that doesn't open leaves the tab
/// as it was, and says why.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn a_tab_keeps_its_connection_until_the_one_picked_opens() {
    let (mut app, dir) = test_app();
    let project = project_id(&app);
    let (a, b) = (file_profile("alpha", &dir.path().join("a.db")), file_profile("beta", &dir.path().join("b.db")));
    // A file that won't open (a folder), and one that isn't there.
    let gone = file_profile("gone", dir.path());
    let missing = file_profile("missing", &dir.path().join("c.db"));
    std::fs::write(dir.path().join("b.db"), "").unwrap();
    for profile in [&a, &b, &gone, &missing] {
        app.store.upsert(&project, None, profile.clone()).unwrap();
    }
    connect_profile(&mut app, &a).await;
    let alpha = app.tabs[0].conn;
    let pick = |app: &mut App, name: &str| {
        app.press_leader("o");
        app.manager.connection_selected = app.profiles().iter().position(|p| p.name == name).unwrap();
        app.handle_key(key(KeyCode::Enter));
    };
    // One that doesn't open: the tab is as it was, and says why.
    pick(&mut app, "gone");
    assert!(matches!(app.screen, Screen::Query) && app.tabs[0].conn == alpha, "kept while it opens");
    until_event(&mut app, |k| matches!(k, DbEventKind::DatabaseFailed { .. })).await;
    assert_eq!(app.tabs[0].conn, alpha, "still its own");
    assert!(app.connected() && said_error(&app) && said(&app).starts_with("Couldn't open gone"), "{}", said(&app));
    // A file that isn't there isn't made behind the tab's back: said, with
    // what makes it.
    pick(&mut app, "missing");
    assert_eq!(app.tabs[0].conn, alpha);
    let said = app.manager.connection_message.clone().unwrap_or_default().0;
    assert!(said.contains("file isn't there") && said.contains("t opens it in a new tab"), "{said}");
    assert!(!dir.path().join("c.db").exists());
    app.handle_key(key(KeyCode::Esc));
    // One that opens: swapped to, the old one closed.
    pick(&mut app, "beta");
    assert_eq!(app.tabs[0].conn, alpha, "kept while it opens");
    until_event(&mut app, |k| matches!(k, DbEventKind::DatabaseOpened(..))).await;
    assert_ne!(app.tabs[0].conn, alpha);
    assert_eq!(app.connection.form.name, "beta");
    assert!(app.connection.state_of(alpha.unwrap()).is_none(), "the old one closed: no tab uses it");
}

/// Another database can't take a tab's connection under a query or an open
/// transaction (closing it would roll that back), nor arrive in a tab other
/// than the one it was asked in.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn another_database_waits_for_the_tab_to_be_free() {
    use crate::app::query_screen::palette::PaletteMode;
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    let before = app.tabs[0].conn;
    app.connection.txn = TxnState::Open;
    app.popups.palette = Some(crate::app::query_screen::palette::Palette::listing(
        PaletteMode::Databases(vec!["one".into(), "two".into()]),
        0,
    ));
    app.run_command_for_tests(crate::app::commands::Command::OpenDatabase(1));
    assert!(said(&app).contains("Not while"), "{}", said(&app));
    assert_eq!(app.tabs[0].conn, before);
    // A failed transaction (PostgreSQL's) too: it's the tab's to roll back.
    app.connection.txn = TxnState::Aborted;
    app.set_status(String::new(), false);
    app.popups.palette = Some(crate::app::query_screen::palette::Palette::listing(
        PaletteMode::Databases(vec!["one".into(), "two".into()]),
        0,
    ));
    app.run_command_for_tests(crate::app::commands::Command::OpenDatabase(1));
    assert!(said(&app).contains("Not while"), "{}", said(&app));
    assert!(app.latest_swap.is_none(), "nothing opened");
    // One arriving for another tab is closed, not put here.
    app.connection.txn = TxnState::Idle;
    let other = app.connection.database.clone().unwrap();
    let mut form = app.connection.form.duplicate();
    form.database = "two".into();
    let generation = app.generation;
    let mut elsewhere = app.tabs[0].id;
    let mut swap = app.new_swap();
    swap.tab = elsewhere.next();
    app.latest_swap = Some(swap);
    app.handle_db_event(DbEvent::connection(generation, DbEventKind::DatabaseOpened(other, Box::new(form), swap)));
    assert_eq!(app.tabs[0].conn, before);
}

/// What a hidden tab's catalog load finds after its tables (its
/// routines, the tables a rollback can't undo) is kept for it: shown
/// again, it isn't loaded again, and its writes in the sandbox aren't
/// refused for good as "not known yet".
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn a_hidden_tabs_late_catalog_answers_are_kept() {
    let (mut app, dir) = test_app();
    let project = project_id(&app);
    std::fs::write(dir.path().join("b.db"), "").unwrap();
    let (a, b) = (file_profile("alpha", &dir.path().join("a.db")), file_profile("beta", &dir.path().join("b.db")));
    app.store.upsert(&project, None, a.clone()).unwrap();
    app.store.upsert(&project, None, b.clone()).unwrap();
    connect_profile(&mut app, &a).await;
    let alpha = app.tabs[0].conn.unwrap();
    app.handle_key(ctrl('t'));
    app.press_leader("o");
    app.manager.connection_selected = 1;
    app.handle_key(key(KeyCode::Enter));
    until_event(&mut app, |k| matches!(k, DbEventKind::DatabaseOpened(..))).await;
    let slot = app.connection.slot_mut(alpha).unwrap();
    slot.unrollable = None;
    let load = slot.schema.as_ref().unwrap().load;
    let table = crate::app::session::Unrollable { schema: "main".into(), table: "audit".into() };
    app.handle_db_event(DbEvent::conn(alpha, ConnEvent::Unrollable { load, tables: Ok(vec![table]) }));
    app.press_leader("1");
    assert_eq!(app.tabs[app.active_tab].conn, Some(alpha));
    assert!(app.connection.unrollable.as_ref().is_some_and(|t| t.len() == 1), "kept while hidden");
}

/// Two connections asked for in turn for one tab (A, then B): B lands,
/// even if A opens first; A's answer, or its failure, is dropped.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn the_latest_connection_asked_for_lands() {
    let (mut app, dir) = test_app();
    let project = project_id(&app);
    let (a, b) = (file_profile("alpha", &dir.path().join("a.db")), file_profile("beta", &dir.path().join("b.db")));
    for name in ["a.db", "b.db"] {
        std::fs::write(dir.path().join(name), "").unwrap();
    }
    app.store.upsert(&project, None, a.clone()).unwrap();
    app.store.upsert(&project, None, b.clone()).unwrap();
    let start = file_profile("start", &dir.path().join("s.db"));
    connect_profile(&mut app, &start).await;
    async fn opened(profile: &ConnectionProfile) -> (Database, ConnectForm) {
        let form = ConnectForm::from_profile(profile, String::new());
        (Database::connect(form.params().unwrap()).await.unwrap(), form)
    }
    let (first, second) = (app.new_swap(), app.new_swap());
    let generation = app.generation;
    let (db_a, form_a) = opened(&a).await;
    app.handle_db_event(DbEvent::connection(generation, DbEventKind::DatabaseOpened(db_a, Box::new(form_a), first)));
    assert_eq!(app.connection.form.name, "start", "A, asked for first, doesn't land");
    let failed = DbEventKind::DatabaseFailed { name: "alpha".into(), error: "late".into(), swap: first };
    app.handle_db_event(DbEvent::connection(generation, failed));
    assert!(!said(&app).contains("late"), "{}", said(&app));
    let (db_b, form_b) = opened(&b).await;
    app.handle_db_event(DbEvent::connection(generation, DbEventKind::DatabaseOpened(db_b, Box::new(form_b), second)));
    assert_eq!(app.connection.form.name, "beta");
    // One on its way, then the tab given another way (joined, opened, its
    // tasks dropped): the one on its way doesn't land.
    app.set_status("Opening alpha…".into(), false);
    let late = app.new_swap();
    app.invalidate_tasks();
    let (db_a, form_a) = opened(&a).await;
    let generation = app.generation;
    app.handle_db_event(DbEvent::connection(generation, DbEventKind::DatabaseOpened(db_a, Box::new(form_a), late)));
    assert_eq!(app.connection.form.name, "beta", "not overridden by the one still on its way");
    assert!(!app.notes.status.contains("Opening alpha"), "its 'Opening' taken back: {}", app.notes.status);
    assert!(app.connect_started.is_none(), "its time isn't left for the next to count");
}

/// A paused connection is said paused once, as it pauses: later reports
/// while it stays paused add nothing to the log.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn a_pause_is_said_once() {
    use crate::db::{Health, HealthState};
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    let id = app.connection.slots.active.unwrap();
    let paused = |latency| Health {
        latency: Some(std::time::Duration::from_millis(latency)),
        ..Health::of(HealthState::Paused("after 5 tries".into()))
    };
    for latency in [1, 2, 3] {
        app.handle_db_event(DbEvent::conn(id, ConnEvent::Health(paused(latency))));
    }
    let said = app.notes.log.iter().filter(|m| m.text.contains("paused")).count();
    assert_eq!(said, 1, "{:?}", app.notes.log.iter().map(|m| &m.text).collect::<Vec<_>>());
}

/// A connection opened on another database of a saved one keeps its name
/// but isn't it: labelled with its database, never joined for it.
#[test]
fn another_database_is_not_its_saved_connection() {
    let mut form = ConnectForm::new();
    form.name = "prod".into();
    form.database = "archive".into();
    assert!(form.is_saved("prod") && form.label() == "prod");
    form.other_database = true;
    assert!(!form.is_saved("prod"));
    assert_eq!(form.label(), "prod/archive");
}

/// What a connection's supervisor reports is that connection's, shown or
/// in a hidden tab: lost, then back when it answers; and a failed query's
/// message isn't read for it.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn a_connections_reports_are_its_own() {
    use crate::db::{Health, HealthState};
    let report = |state| ConnEvent::Health(Health::of(state));
    let (mut app, dir) = test_app();
    let project = project_id(&app);
    let (a, b) = (file_profile("alpha", &dir.path().join("a.db")), file_profile("beta", &dir.path().join("b.db")));
    app.store.upsert(&project, None, a.clone()).unwrap();
    app.store.upsert(&project, None, b.clone()).unwrap();
    connect_profile(&mut app, &a).await;
    let alpha = app.connection.slots.active.unwrap();
    open_in_new_tab(&mut app);
    connect_profile(&mut app, &b).await;
    // A failed query that says "doesn't answer": not taken for a loss.
    app.on_query_failed("the server doesn't answer: no answer in 5 s", None, None);
    assert!(!app.connection.state.is_lost());
    // Alpha, in the hidden tab, is reported lost: its slot, not beta's.
    app.handle_db_event(DbEvent::conn(alpha, report(HealthState::Lost("no answer in 5 s".into()))));
    assert!(!app.connection.state.is_lost(), "beta, shown, is fine");
    assert!(app.connection.state_of(alpha).is_some_and(crate::app::ConnState::is_lost));
    app.handle_db_event(DbEvent::conn(alpha, report(HealthState::Live)));
    assert!(app.connection.state_of(alpha).is_some_and(|s| !s.is_lost()), "back");
}

/// A reconnect says what the old session had that the new one hasn't
/// (nothing's run again): by name, not "session settings were reset".
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn a_reconnect_says_what_was_lost_with_the_session() {
    use crate::db::{Health, HealthState};
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    let id = app.connection.slots.active.unwrap();
    let health = Health {
        lost: vec!["database shop".into(), "@id".into(), "temporary tables".into()],
        reconnects: 1,
        ..Health::of(HealthState::Reconnected)
    };
    app.handle_db_event(DbEvent::conn(id, ConnEvent::Health(health)));
    assert_eq!(
        said(&app),
        "The connection had dropped: reconnected · gone with the old session (set again if you need it): database \
         shop, @id, temporary tables"
    );
    // The same reconnect again (a report with other news): not said twice.
    app.notes.status.clear();
    let again = Health {
        reconnects: 1,
        latency: Some(std::time::Duration::from_millis(3)),
        ..Health::of(HealthState::Reconnected)
    };
    app.handle_db_event(DbEvent::conn(id, ConnEvent::Health(again)));
    assert_eq!(said(&app), "");
}

/// The app tells a connection's supervisor whether a transaction is open
/// on it (so its checks never reopen one with a transaction), as the
/// transaction opens and ends.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn a_connections_supervisor_knows_when_a_transaction_is_open() {
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    let db = app.connection.database.clone().unwrap();
    assert!(!db.in_transaction());
    run_sql(&mut app, "create table t (x int); begin; insert into t values (1)").await;
    assert_eq!(app.connection.txn, TxnState::Open);
    assert!(db.in_transaction(), "told as it opened");
    run_sql(&mut app, "rollback").await;
    assert!(!db.in_transaction(), "and as it ended");
}

/// Paused after its tries: said, the status bar saying what tries again;
/// then back once it answers.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn a_paused_connection_is_said_then_back() {
    use crate::db::{Health, HealthState};
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    let id = app.connection.slots.active.unwrap();
    let report = |state| DbEvent::conn(id, ConnEvent::Health(Health::of(state)));
    app.handle_db_event(report(HealthState::Lost("no answer in 5 s".into())));
    app.handle_db_event(report(HealthState::Paused("no answer in 5 s".into())));
    assert!(app.connection.state.is_lost());
    assert!(said(&app).starts_with("paused after 5 tries"), "{}", said(&app));
    assert!(said_error(&app));
    app.handle_db_event(report(HealthState::Live));
    assert!(!app.connection.state.is_lost());
    assert_eq!(said(&app), "The connection is back");
}

/// Whether a failed run's error is the link's is what the error said when
/// it came: an SQL error stays one when the connection's found lost later.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn an_sql_error_stays_one_when_the_connection_is_lost_later() {
    use crate::db::{Health, HealthState};
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    run_sql(&mut app, "select * from no_such_table").await;
    assert!(app.tab.run_error.is_some() && app.tab.run_error_cause == ErrorCause::Sql);
    let id = app.connection.slots.active.unwrap();
    app.handle_db_event(DbEvent::conn(id, ConnEvent::Health(Health::of(HealthState::Lost("no answer".into())))));
    assert!(app.connection.state.is_lost());
    assert_eq!(app.tab.run_error_cause, ErrorCause::Sql, "still the SQL's");
}

/// `R` that brings a lost connection back says so once, whichever comes
/// first: its report, or its answer.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn back_is_said_once_after_r() {
    use crate::db::{Health, HealthState};
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    let id = app.connection.slots.active.unwrap();
    let backs = |app: &App| app.notes.log.iter().filter(|m| m.text == "The connection is back").count();
    // The report first, then the answer.
    app.handle_db_event(DbEvent::conn(id, ConnEvent::Health(Health::of(HealthState::Lost("no answer".into())))));
    app.connection.checking = true;
    app.connection.checked_lost = true;
    app.handle_db_event(DbEvent::conn(id, ConnEvent::Health(Health::of(HealthState::Live))));
    app.handle_db_event(DbEvent::conn(id, ConnEvent::Pinged(Ok((Duration::from_millis(2), false)))));
    assert_eq!(backs(&app), 1);
    // The answer first, then the report.
    app.handle_db_event(DbEvent::conn(id, ConnEvent::Health(Health::of(HealthState::Lost("no answer".into())))));
    app.connection.checking = true;
    app.connection.checked_lost = true;
    app.handle_db_event(DbEvent::conn(id, ConnEvent::Pinged(Ok((Duration::from_millis(2), false)))));
    app.handle_db_event(DbEvent::conn(id, ConnEvent::Health(Health::of(HealthState::Live))));
    assert_eq!(backs(&app), 2, "once more, for the second time it came back");
}

/// A reconnect is a reconnect whatever the report it comes with: one that
/// answered since can come as a single report (live, the count up), and
/// the transaction it lost is said all the same.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn a_reconnect_merged_into_a_later_report_is_said() {
    use crate::db::{Health, HealthState};
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    let id = app.connection.slots.active.unwrap();
    app.connection.txn = TxnState::Open;
    let merged = Health { reconnects: 1, ..Health::of(HealthState::Live) };
    app.handle_db_event(DbEvent::conn(id, ConnEvent::Health(merged)));
    assert_eq!(app.connection.txn, TxnState::Idle);
    assert!(said(&app).contains("the open transaction was lost"), "{}", said(&app));
    // The same count again: not said twice.
    app.notes.status.clear();
    let again = Health { reconnects: 1, ..Health::of(HealthState::Live) };
    app.handle_db_event(DbEvent::conn(id, ConnEvent::Health(again)));
    assert_eq!(said(&app), "");
}

/// A reconnect made by a run is said by the run, with its result: the
/// reports coming meanwhile say nothing (however many come), and leave the
/// transaction for the run to say; the run then says it once.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn a_runs_own_reconnect_is_said_with_its_result() {
    use crate::db::{Health, HealthState};
    let (mut app, _dir) = connected_file_app(ConnectionMode::Normal).await;
    let id = app.connection.slots.active.unwrap();
    app.connection.txn = TxnState::Open;
    app.tab.run.executing = true;
    app.notes.status = "running".into();
    let health = Health { reconnects: 1, lost: vec!["sql_mode".into()], ..Health::of(HealthState::Reconnected) };
    app.handle_db_event(DbEvent::conn(id, ConnEvent::Health(health)));
    assert_eq!(app.notes.status, "running", "the run's line kept");
    assert_eq!(app.connection.txn, TxnState::Open, "the run says the transaction");
    let live =
        Health { reconnects: 1, latency: Some(std::time::Duration::from_millis(2)), ..Health::of(HealthState::Live) };
    app.handle_db_event(DbEvent::conn(id, ConnEvent::Health(live)));
    let reconnects = |app: &App| app.notes.log.iter().filter(|m| m.text.contains("reconnected")).count();
    assert_eq!(reconnects(&app), 0, "not said meanwhile");
    assert_eq!(app.connection.reconnects_said, 0, "the run says it");
    assert_eq!(app.connection.reconnects_logged, 1, "in the connection log once");
    // The run fails (not sent on the new session, which the connection
    // really opened, the old one's transaction gone): it says it, once.
    let db = app.connection.database.clone().unwrap();
    db.run("BEGIN", 1).await.unwrap();
    db.abandon_session();
    assert!(crate::db::is_reconnected(&db.run("select 1", 1).await.unwrap_err()));
    app.tab.run.db = Some(db);
    // As the real path sends it: a reconnect's error says no transaction.
    app.on_query_failed("the connection had dropped, so this wasn't sent", None, Some(TxnState::Idle));
    assert_eq!(app.connection.txn, TxnState::Idle);
    assert!(said(&app).contains("the open transaction was lost"), "{}", said(&app));
    let later = Health { reconnects: 1, ..Health::of(HealthState::Live) };
    app.handle_db_event(DbEvent::conn(id, ConnEvent::Health(later)));
    assert_eq!(app.connection.reconnects_said, 1);
}

/// `R` while a result's rows hold the session: said busy after a while,
/// not taken for a lost connection, and it can be asked again.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn r_while_the_session_is_held_says_busy() {
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    run_sql(
        &mut app,
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 200000) SELECT i FROM n",
    )
    .await;
    assert!(app.tab.run.stream.is_some(), "rows left to read: the session's held");
    app.focus = Focus::Results;
    app.handle_key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::ALT));
    assert!(app.connection.checking);
    while app.connection.checking {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }
    assert!(said(&app).contains("busy"), "{}", said(&app));
    assert!(!app.connection.state.is_lost());
}

/// Alt+R checks the connection, a key of its own: not a Ctrl+K capital,
/// too easily taken for `r` (rollback).
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn alt_r_checks_the_connection() {
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    app.handle_key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::ALT));
    assert!(app.connection.checking, "asked");
    while app.connection.checking {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }
    assert_eq!(said(&app), "The server is responding");
}

/// A report from a connection the slot no longer has (reopened in place
/// since) is dropped: it can't mark the new one lost, or count its
/// reconnects against the new one's.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn an_old_connections_late_report_is_dropped() {
    use crate::db::{Health, HealthState};
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    let id = app.connection.slots.active.unwrap();
    let now = app.connection.follower;
    assert_ne!(now, 0, "followed");
    let lost = Health::of(HealthState::Lost("no answer in 5 s".into()));
    app.handle_db_event(DbEvent::conn(id, ConnEvent::Followed { follower: now - 1, health: lost.clone() }));
    assert!(!app.connection.state.is_lost(), "the old one's");
    app.handle_db_event(DbEvent::conn(id, ConnEvent::Followed { follower: now, health: lost }));
    assert!(app.connection.state.is_lost(), "its own");
}

/// A reconnect reported while a run went on is the run's to say; if the
/// run stops without its answer (its task dropped), it's said all the
/// same, with the transaction it lost.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn a_reconnect_a_dropped_run_didnt_say_is_said() {
    use crate::db::{Health, HealthState};
    let (mut app, _dir) = connected_file_app(ConnectionMode::Normal).await;
    let id = app.connection.slots.active.unwrap();
    app.connection.txn = TxnState::Open;
    app.tab.run.executing = true;
    let reconnected = Health { reconnects: 1, ..Health::of(HealthState::Reconnected) };
    app.handle_db_event(DbEvent::conn(id, ConnEvent::Health(reconnected)));
    assert_eq!(app.connection.reconnects_said, 0, "the run's to say");
    // Dropped without its answer.
    app.tab.run.executing = false;
    assert!(app.wants_ticks());
    app.tick_running();
    assert_eq!(app.connection.reconnects_said, 1);
    assert_eq!(app.connection.txn, TxnState::Idle);
    assert!(said(&app).contains("the open transaction was lost"), "{}", said(&app));
    assert!(!app.reconnect_unsaid(), "said once");
}

/// A run that succeeds on a new session (its reconnect not said before)
/// says the transaction it lost with its result, as an error: what it did
/// ran outside it, and a ROLLBACK undoes nothing of it.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn a_result_after_a_lost_transaction_says_so() {
    let (mut app, _dir) = connected_file_app(ConnectionMode::Normal).await;
    let db = app.connection.database.clone().unwrap();
    app.connection.txn = TxnState::Open;
    db.abandon_session();
    db.check_now().await.unwrap();
    db.reconnect_told(1);
    app.tab.run.db = Some(db.clone());
    let outcome = db.run("SELECT 1", 1).await.unwrap();
    app.on_query_done(outcome, None, None);
    assert!(app.notes.status.starts_with("the open transaction was lost"), "{}", app.notes.status);
    assert!(app.notes.status_is_error);
}

/// `R` answered: a run that failed for the link (no answer) has its error
/// gone from the results, the check saying how to run it again; one the
/// SQL failed keeps its own.
#[test]
fn a_check_that_answers_clears_the_links_error() {
    let (mut app, _dir) = test_app();
    app.tab.run_error = Some("the server doesn't answer".into());
    app.tab.run_error_cause = ErrorCause::Link;
    app.pinged(Ok((std::time::Duration::from_millis(3), false)));
    assert!(app.tab.run_error.is_none() && app.tab.run_error_cause == ErrorCause::Sql);
    assert!(said(&app).contains("The server is responding") && said(&app).contains("runs it again"), "{}", said(&app));
    app.tab.run_error = Some("relation \"x\" does not exist".into());
    app.pinged(Ok((std::time::Duration::from_millis(3), false)));
    assert!(app.tab.run_error.is_some(), "the SQL's stays");
    assert!(!said(&app).contains("runs it again"), "{}", said(&app));
    // A kept result's, and another tab's on the connection, go too.
    app.tab.editor.set_text("select 1");
    app.open_run_for_tests(0..8);
    app.tab.grid.results = Some(crate::db::QueryOutcome::default());
    app.open_run_for_tests(0..8);
    app.tab.run_error = Some("the server doesn't answer".into());
    app.tab.run_error_cause = ErrorCause::Link;
    // The failed one kept while the one before is looked at.
    let failed = app.tab.run_at;
    app.show_run(failed - 1);
    app.new_tab(None, "", None);
    app.tab.run_error = Some("the server doesn't answer".into());
    app.tab.run_error_cause = ErrorCause::Link;
    app.switch_tab(0);
    // Tabs without a connection share nothing: the other's stays.
    app.pinged(Ok((std::time::Duration::from_millis(3), false)));
    app.switch_tab(1);
    assert!(app.tab.run_error.is_some(), "not on this tab's connection");
    app.switch_tab(0);
    for meta in &mut app.tabs {
        meta.conn = Some(crate::app::ConnId::from_test_id(1));
    }
    app.pinged(Ok((std::time::Duration::from_millis(3), false)));
    app.switch_tab(1);
    assert!(app.tab.run_error.is_none(), "the other tab's");
    app.switch_tab(0);
    app.show_run(failed);
    assert!(app.tab.run_error.is_none(), "the kept result's");
    // Stopped waiting: the query may still run there, whatever the check
    // says now.
    app.tab.run_error = Some("stopped waiting".into());
    app.tab.run_error_cause = ErrorCause::StoppedWaiting;
    app.pinged(Ok((std::time::Duration::from_millis(3), false)));
    assert!(app.tab.run_error.is_some(), "the warning stays");
    // …answered, though: no longer red, and the check says the server's back.
    assert!(app.tab.run_error_answered);
    assert!(said(&app).contains("F5"), "says how to run it again: {}", said(&app));
    // Once: another check finds it answered already.
    app.pinged(Ok((std::time::Duration::from_millis(3), false)));
    assert!(!said(&app).contains("F5"), "said once: {}", said(&app));
    // A new failure is red again.
    app.tab.run_error = Some("stopped waiting".into());
    app.stop_waiting();
    assert!(!app.tab.run_error_answered);
}

/// Alt+R checks (and reconnects) the connection from any pane.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn alt_r_checks_the_connection_from_the_editor() {
    let (mut app, _dir) = connected_app(ConnectionMode::Normal).await;
    app.focus = Focus::Editor;
    app.tab.editor.set_text("select 1");
    app.handle_key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::ALT));
    assert!(app.connection.checking, "{}", said(&app));
    assert_eq!(app.tab.editor.text(), "select 1", "nothing typed");
}

/// History says which connection ran each query: the library shows it,
/// finds by it, and opens the query on that connection while it's open.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn a_past_run_opens_on_its_connection() {
    use crate::app::windows::library::LibraryItem;
    let (mut app, dir) = test_app();
    let project = project_id(&app);
    let (a, b) = (file_profile("alpha", &dir.path().join("a.db")), file_profile("beta", &dir.path().join("b.db")));
    app.store.upsert(&project, None, a.clone()).unwrap();
    app.store.upsert(&project, None, b.clone()).unwrap();
    connect_profile(&mut app, &a).await;
    run_sql(&mut app, "select 'from alpha'").await;
    open_in_new_tab(&mut app);
    connect_profile(&mut app, &b).await;
    let beta = app.tabs[app.active_tab].conn;
    // Found by its connection's name, and said on its row.
    // Nothing saved: on the history.
    app.press_leader("l");
    type_text(&mut app, "alpha");
    let items = app.library_items();
    assert!(
        matches!(items.as_slice(), [LibraryItem::History(sql, _, Some(conn))] if sql == "select 'from alpha'" && conn == "alpha"),
        "{items:?}"
    );
    // Opened from beta's empty tab: in a tab on alpha. The empty tab is
    // beta's only one, so it stays (closing it would close beta).
    assert!(app.tab.editor.is_empty());
    let (beta_tab, tabs) = (app.active_tab, app.tabs.len());
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.tab.editor.text(), "select 'from alpha'");
    assert_eq!(app.connection.form.name, "alpha");
    assert_ne!(app.tabs[app.active_tab].conn, beta);
    assert_eq!(app.tabs.len(), tabs + 1, "beta's only tab stays");
    assert_eq!(app.conns_named("beta").len(), 1, "beta is still open");
    // Another empty tab on beta: that one gives way.
    app.switch_tab(beta_tab);
    app.handle_key(ctrl('t'));
    assert_eq!(app.tabs[app.active_tab].conn, beta);
    let tabs = app.tabs.len();
    app.press_leader("l");
    if app.popups.library_view.as_ref().unwrap().tab != crate::app::windows::library::LibraryTab::History {
        app.handle_key(key(KeyCode::Char(']')));
    }
    type_text(&mut app, "from alpha");
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.tabs.len(), tabs, "the empty tab didn't stay behind");
    assert_eq!(app.conns_named("beta").len(), 1, "beta is still open");
    // A tab with results, its text cleared, isn't empty: it stays.
    app.switch_tab(beta_tab);
    run_sql(&mut app, "select 'on beta'").await;
    app.tab.editor.set_text("");
    let tabs = app.tabs.len();
    app.press_leader("l");
    if app.popups.library_view.as_ref().unwrap().tab != crate::app::windows::library::LibraryTab::History {
        app.handle_key(key(KeyCode::Char(']')));
    }
    type_text(&mut app, "from alpha");
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.tabs.len(), tabs + 1, "the tab with results stays");
    // A run on a connection that isn't open: opened here, and said.
    app.push_history_for_tests_on("select 'elsewhere'", "gamma");
    app.press_leader("l");
    if app.popups.library_view.as_ref().unwrap().tab != crate::app::windows::library::LibraryTab::History {
        app.handle_key(key(KeyCode::Char(']')));
    }
    type_text(&mut app, "elsewhere");
    app.handle_key(key(KeyCode::Enter));
    assert!(app.tab.editor.text().contains("select 'elsewhere'"));
    assert!(said(&app).contains("gamma"), "{}", said(&app));
}
