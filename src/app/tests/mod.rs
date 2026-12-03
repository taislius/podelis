use super::*;
use std::time::Instant;

use crate::config::keys::Action;
#[cfg(feature = "sqlite")]
use crate::config::store::file_profile;
#[cfg(feature = "sqlite")]
use crate::db::tests::file_engine;
use crate::db::{ConnectionMode, SslMode, TxnState};

mod agents;
// Its scenarios bring a database of their own: SQLite's, in memory.
#[cfg(feature = "sqlite")]
mod behaviours;
mod connections;
mod editor;
mod navigator;
mod plans;
mod results;
mod running;
mod safety;
// What real servers say, recorded for the scenarios (`behaviours`).
mod server_words;
mod settings;
mod tabs;

pub(super) fn outcome(columns: &[&str], rows: &[&[Option<&str>]]) -> QueryOutcome {
    QueryOutcome {
        columns: columns.iter().map(std::string::ToString::to_string).collect(),
        column_types: columns.iter().map(|_| String::new()).collect(),
        rows: rows.iter().map(|r| r.iter().map(|c| c.map(str::to_string)).collect()).collect(),
        total_rows: rows.len() as u64,
        rows_affected: None,
        statements: 1,
        elapsed: Duration::from_millis(5),
        ..QueryOutcome::default()
    }
}

/// An app with project "p" open.
pub(super) fn test_app() -> (App, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, warning) = ConnectionStore::load_from(dir.path().join("c.toml"));
    let id = store.add_project("p").unwrap();
    let mut app = App::new(store, warning, None);
    app.open_project(&id);
    // No floor of free disk: an export test mustn't depend on this
    // machine's (the tests on the limits set their own).
    app.exports.limits_for_tests = Some(crate::transfer::limits::ExportLimits::from_gb(0, 1, 0));
    (app, dir)
}

pub(super) fn project_id(app: &App) -> crate::config::store::ProjectId {
    app.current_project.clone().unwrap()
}

pub(super) fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

pub(super) fn type_text(app: &mut App, text: &str) {
    for c in text.chars() {
        app.handle_key(key(KeyCode::Char(c)));
    }
}

/// An app connected to an in-memory file database (SQLite), on the query screen.
#[cfg(feature = "sqlite")]
pub(super) async fn connected_app(mode: ConnectionMode) -> (App, tempfile::TempDir) {
    let (mut app, dir) = test_app();
    app.connection.form.engine = file_engine();
    app.connection.form.host = ":memory:".into();
    app.connection.form.mode = mode;
    let db = Database::connect(app.connection.form.params().unwrap()).await.unwrap();
    let generation = app.generation;
    app.handle_db_event(DbEvent::connection(generation, DbEventKind::Connected(db)));
    assert!(matches!(app.screen, Screen::Query));
    (app, dir)
}

/// An app connected to a SQLite file (a new session after giving one up
/// is the same database, unlike `:memory:`'s), on the query screen.
#[cfg(feature = "sqlite")]
pub(super) async fn connected_file_app(mode: ConnectionMode) -> (App, tempfile::TempDir) {
    let (mut app, dir) = test_app();
    app.connection.form.engine = file_engine();
    app.connection.form.host = dir.path().join("app.db").to_string_lossy().into_owned();
    app.connection.form.mode = mode;
    let db = Database::connect(app.connection.form.params().unwrap()).await.unwrap();
    let generation = app.generation;
    app.handle_db_event(DbEvent::connection(generation, DbEventKind::Connected(db)));
    assert!(matches!(app.screen, Screen::Query));
    (app, dir)
}

/// An app connected to the live MySQL test server (`PODELIS_TEST_MYSQL_*`),
/// if one is set, on the query screen.
#[cfg(feature = "mysql")]
pub(super) async fn live_mysql_app(mode: ConnectionMode) -> Option<(App, tempfile::TempDir)> {
    let port = std::env::var("PODELIS_TEST_MYSQL_PORT").ok()?;
    let (mut app, dir) = test_app();
    let form = &mut app.connection.form;
    form.engine = Engine::MySql;
    form.host = std::env::var("PODELIS_TEST_MYSQL_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    form.port = port;
    form.user = std::env::var("PODELIS_TEST_MYSQL_USER").unwrap_or_else(|_| "root".into());
    form.password = std::env::var("PODELIS_TEST_MYSQL_PASSWORD").unwrap_or_default();
    form.ssl_mode = crate::db::SslMode::Disable;
    form.mode = mode;
    let db = Database::connect(app.connection.form.params().unwrap()).await.unwrap();
    let generation = app.generation;
    app.handle_db_event(DbEvent::connection(generation, DbEventKind::Connected(db)));
    assert!(matches!(app.screen, Screen::Query));
    Some((app, dir))
}

/// Runs `sql` through the normal key path and waits for the result.
pub(super) async fn run_sql(app: &mut App, sql: &str) {
    app.focus = Focus::Editor;
    app.tab.editor.set_text(sql);
    app.handle_key(key(KeyCode::F(5)));
    finish(app).await;
}

/// Handles events (catalog loads etc.) until the page asked of the open
/// stream is in.
pub(super) async fn fetched(app: &mut App) {
    while app.tab.run.fetching_more {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }
}

/// Handles events (catalog loads etc.) until every tab's running query is
/// done.
pub(super) async fn finish(app: &mut App) {
    while !app.running_tabs().is_empty() {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }
}

/// Makes the pending syntax check due now and runs it to completion.
pub(super) async fn check_syntax_now(app: &mut App) {
    app.editing.lint_due = Some(Instant::now());
    // The check runs in the background (with or without the server).
    app.tick();
    loop {
        let event = app.poll_db_event().await.unwrap();
        let done = matches!(event.as_connection_kind(), Some(DbEventKind::SyntaxChecked { .. }));
        app.handle_db_event(event);
        if done {
            break;
        }
    }
}

/// Edits a cell of `select … from people` and returns the app.
#[cfg(feature = "sqlite")]
pub(super) async fn edit_cell(mode: ConnectionMode, select: &str, col: usize) -> (App, tempfile::TempDir) {
    // Set up in normal mode, then switch to the mode under test.
    let (mut app, dir) = connected_app(ConnectionMode::Normal).await;
    run_sql(&mut app, "create table people (id integer primary key, name text not null, note text)").await;
    run_sql(&mut app, "insert into people values (1, 'Ann', 'x'), (2, 'Ben', null)").await;
    while app.connection.schema.as_ref().is_none_or(|s| s.loading) {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }
    app.connection.mode = mode;
    run_sql(&mut app, select).await;
    app.focus = Focus::Results;
    app.handle_key(key(KeyCode::Down));
    app.tab.grid.selected_col = col;
    app.handle_key(key(KeyCode::Char('c')));
    (app, dir)
}

pub(super) fn alt(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::ALT)
}

/// The last message: in the editor's or the results' footer, else the
/// status bar.
pub(super) fn said(app: &App) -> &str {
    let results = app.notes.results_note.as_ref().map(|(m, _)| m.as_str());
    app.notes.editor_note.as_deref().or(results).unwrap_or(&app.notes.status)
}

/// Whether that message is an error.
pub(super) fn said_error(app: &App) -> bool {
    match (&app.notes.editor_note, &app.notes.results_note) {
        (Some(_), _) => app.notes.editor_note_is_error,
        (None, Some((_, is_error))) => *is_error,
        (None, None) => app.notes.status_is_error,
    }
}

pub(super) fn ctrl(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
}

/// Ctrl+K p: the projects and connections.
pub(super) fn show_projects(app: &mut App) {
    app.handle_key(ctrl('k'));
    app.handle_key(key(KeyCode::Char('p')));
}

/// Connects the active tab to a saved SQLite connection, as picking it does.
pub(super) async fn connect_profile(app: &mut App, profile: &ConnectionProfile) {
    app.connection.form = ConnectForm::from_profile(profile, String::new());
    let db = Database::connect(app.connection.form.params().unwrap()).await.unwrap();
    let generation = app.generation;
    app.handle_db_event(DbEvent::connection(generation, DbEventKind::Connected(db)));
    finish_catalog(app).await;
}

/// Ctrl+O, then what `t` on a connection does first: a new tab for it
/// (`connect_profile` then opens it there).
pub(super) fn open_in_new_tab(app: &mut App) {
    app.handle_key(ctrl('o'));
    app.free_tab_for_form();
}

pub(super) async fn finish_catalog(app: &mut App) {
    while app.connection.schema.as_ref().is_none_or(|s| s.loading) || app.tab.run.executing {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }
}

pub(super) fn table_names(app: &App) -> Vec<String> {
    app.connection.schema.as_ref().map(|s| s.tables.iter().map(|t| t.info.name.clone()).collect()).unwrap_or_default()
}

/// Waits for the next event of a kind and handles everything until then.
pub(super) async fn until_event(app: &mut App, done: fn(&DbEventKind) -> bool) {
    loop {
        let event = app.poll_db_event().await.unwrap();
        let last = event.as_connection_kind().is_some_and(done);
        app.handle_db_event(event);
        if last {
            return;
        }
    }
}

/// An app connected to a database of the test's own, `name`, on `engine`
/// (`db::tests::own_live_db`): `None` where it has no test server set.
pub(super) async fn live_app(engine: Engine, name: &str) -> Option<(App, tempfile::TempDir)> {
    let (db, params) = crate::db::tests::own_live_db(engine, name).await?;
    Some(live_app_on(db, params).await)
}

/// An app connected to `db`, its form filled from `params`.
pub(super) async fn live_app_on(db: crate::db::Database, params: crate::db::ConnectParams) -> (App, tempfile::TempDir) {
    let engine = params.engine;
    let (mut app, dir) = test_app();
    let form = &mut app.connection.form;
    form.engine = engine;
    form.host = params.host;
    form.port = if params.port == 0 { String::new() } else { params.port.to_string() };
    form.user = params.user;
    form.password = params.password;
    form.database = params.database;
    let generation = app.generation;
    app.handle_db_event(DbEvent::connection(generation, DbEventKind::Connected(db)));
    // Where some tables can't be rolled back (MySQL), which ones they are
    // is read after the catalog: until then the sandbox refuses writes.
    if engine.dialect().and_then(crate::db::SqlDialect::tables_without_rollback).is_some() {
        tokio::time::timeout(Duration::from_secs(30), async {
            while app.connection.unrollable.is_none() {
                let event = app.poll_db_event().await.unwrap();
                app.handle_db_event(event);
            }
        })
        .await
        .expect("the tables a rollback can't undo, read");
    }
    (app, dir)
}

/// Waits for a connection's password to come from the keychain.
pub(super) async fn read_password(app: &mut App) {
    while app.manager.loading_profile {
        let event = app.poll_db_event().await.unwrap();
        app.handle_db_event(event);
    }
}

/// An app on the saved SQLite connection `shop` of project `p`, its data
/// (and gateway) in `dir`, with `config` as config.toml.
#[cfg(feature = "sqlite")]
pub(super) async fn asking_app(dir: &std::path::Path, config: &str) -> App {
    crate::gateway::tests::saved_shop(dir).await;
    std::fs::write(dir.join("config.toml"), config).unwrap();
    let (store, _) = ConnectionStore::load_from(dir.join("connections.toml"));
    let mut app = App::new(store, None, Some(dir.to_path_buf()));
    // As the app starts: its settings (the models) from the file.
    app.settings.models = crate::config::settings::Settings::load(dir).0.models;
    let id = app.store.project_by_name("p").unwrap().id.clone();
    app.open_project(&id);
    app.connection.form.engine = file_engine();
    app.connection.form.host = dir.join("shop.db").to_string_lossy().into_owned();
    app.connection.form.name = "shop".into();
    let db = Database::connect(app.connection.form.params().unwrap()).await.unwrap();
    let generation = app.generation;
    app.handle_db_event(DbEvent::connection(generation, DbEventKind::Connected(db)));
    app.connection.form.name = "shop".into();
    app
}

/// As if the question that came by itself had been on screen a while
/// (keys in its first moment don't answer it).
pub(super) fn settle(app: &mut App) {
    app.agents.asked = Instant::now().checked_sub(Duration::from_secs(2));
}

/// Handles events until the question is answered.
pub(super) async fn until_answered(app: &mut App) {
    while app.ask.asking.is_some() {
        let event = tokio::time::timeout(Duration::from_secs(10), app.poll_db_event()).await.unwrap().unwrap();
        app.handle_db_event(event);
    }
}

/// Handles events until the memory window has its facts again.
pub(super) async fn until_memory_loaded(app: &mut App, facts: usize) {
    for _ in 0..50 {
        if app.popups.memory_view.as_ref().is_some_and(|v| !v.loading && v.lines.len() == facts) {
            return;
        }
        let event = tokio::time::timeout(Duration::from_secs(10), app.poll_db_event()).await.unwrap().unwrap();
        app.handle_db_event(event);
    }
    panic!("the memory window didn't show {facts} facts");
}

/// A TCP proxy in front of a test server that can stall: what it passes
/// on stops (both ways) while `stall` is set, the connections kept open.
/// A server that let the login in but then doesn't answer: a network half
/// up, a lock held.
pub(super) struct StallProxy {
    pub port: u16,
    pub stall: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl StallProxy {
    pub(super) async fn start(upstream: (String, u16)) -> Self {
        use std::sync::atomic::Ordering;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let stall = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stalled = std::sync::Arc::clone(&stall);
        tokio::spawn(async move {
            while let Ok((client, _)) = listener.accept().await {
                let Ok(server) = tokio::net::TcpStream::connect((upstream.0.as_str(), upstream.1)).await else {
                    continue;
                };
                let (client_read, client_write) = client.into_split();
                let (server_read, server_write) = server.into_split();
                for (mut from, mut to) in [
                    (
                        Box::new(client_read) as Box<dyn tokio::io::AsyncRead + Unpin + Send>,
                        Box::new(server_write) as Box<dyn tokio::io::AsyncWrite + Unpin + Send>,
                    ),
                    (Box::new(server_read), Box::new(client_write)),
                ] {
                    let stalled = std::sync::Arc::clone(&stalled);
                    tokio::spawn(async move {
                        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
                        let mut buf = vec![0; 16 * 1024];
                        loop {
                            let Ok(n) = from.read(&mut buf).await else { return };
                            if n == 0 {
                                return;
                            }
                            // Held, not passed on, while stalled.
                            while stalled.load(Ordering::SeqCst) {
                                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                            }
                            if to.write_all(&buf[..n]).await.is_err() {
                                return;
                            }
                        }
                    });
                }
            }
        });
        StallProxy { port, stall }
    }
}
