//! The tests every engine shares, and their helpers. Built for this
//! crate's tests and, with `test-support`, for the app's: there the live
//! tests below (each engine's tests call them) go unused.
#![expect(clippy::unwrap_used, reason = "test code: a panic is the failed assertion")]
#![cfg_attr(
    not(test),
    expect(dead_code, reason = "the engines' own tests run the live tests; the app's use only the helpers")
)]

use super::*;

/// Two tables joined by a foreign key, `child.parent_id` → `parent.id`
/// (`tests/fixtures/linked_tables.sql`), made afresh on `db`.
pub async fn linked_tables(db: &Database, parent: &str, child: &str) {
    run_fixture(db, include_str!("../../tests/fixtures/linked_tables.sql"), parent, child).await;
}

/// What [`linked_tables`] made, dropped (`drop_linked_tables.sql`).
pub async fn drop_linked_tables(db: &Database, parent: &str, child: &str) {
    run_fixture(db, include_str!("../../tests/fixtures/drop_linked_tables.sql"), parent, child).await;
}

/// A fixture's statements, one by one, with its `{parent}` and `{child}`.
async fn run_fixture(db: &Database, sql: &str, parent: &str, child: &str) {
    let sql = sql.replace("{parent}", parent).replace("{child}", child);
    for statement in crate::language::split_statements(&sql, db.engine()) {
        db.run(statement, 1).await.unwrap_or_else(|e| panic!("{statement}: {e:#}"));
    }
}

/// Live-database tests run where an engine's test server is set, by its
/// own variables (each engine's `db_tests::live_params`): e.g.
/// `PODELIS_TEST_MYSQL_PORT`, with `_HOST`, `_USER`, `_PASSWORD` and `_DB`
/// (defaults: 127.0.0.1, the engine's usual user, empty, empty).
pub(in crate::db) fn server_params(engine: Engine, prefix: &str, user: &str) -> Option<ConnectParams> {
    let var = |name: &str| std::env::var(format!("{prefix}_{name}")).ok();
    Some(ConnectParams {
        engine,
        port: var("PORT")?.parse().ok()?,
        host: var("HOST").unwrap_or_else(|| "127.0.0.1".into()),
        user: var("USER").unwrap_or_else(|| user.into()),
        password: var("PASSWORD").unwrap_or_default(),
        database: var("DB").unwrap_or_default(),
        ssl_mode: SslMode::Prefer,
        tls: crate::db::TlsFiles::default(),
        read_only: false,
        ssh: None,
        password_command: Vec::new(),
        for_agents: false,
    })
}

/// The engine's test server, if one is set (none for a file database, nor
/// for an engine this build leaves out).
/// The shared tests are SQL's: an engine without SQL tests itself, in its
/// folder's `db_tests.rs`.
pub(in crate::db) fn live_params(engine: Engine) -> Option<ConnectParams> {
    engine.dialect()?;
    on_driver!(engine, engine::db_tests::live_params(), other => None)
}

pub async fn live_db(engine: Engine) -> Option<Database> {
    let params = live_params(engine)?;
    Some(Database::connect(params).await.expect("connect"))
}

/// A database of the test's own, `name`, on `engine`, and how to reach it
/// again: on its test server (none set: `None`), or a new file. For the
/// tests every engine shares, so each runs on each engine there is; none
/// for an engine this build leaves out.
pub async fn own_live_db(engine: Engine, name: &str) -> Option<(Database, ConnectParams)> {
    // SQL's tests (an engine without SQL tests itself).
    engine.dialect()?;
    on_driver!(engine, engine::db_tests::own_live_db(name).await, other => None)
}

/// A new SQLite file named after the test (each test its own name), in
/// one folder that later runs reuse.
pub(in crate::db) fn scratch_file(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join("podelis-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&path);
    path
}

/// What the tests every engine shares need said in the engine's own SQL
/// (each engine's `db_tests::TEST_SQL`).
pub struct TestSql {
    /// A query that waits `{s}` seconds; `None` where a query can't wait.
    pub sleep: Option<&'static str>,
    /// Statements giving the numbers 1 to 2500, one per row (the last one
    /// a query on its own).
    pub count_to_2500: &'static str,
    /// What the plan of `SELECT id FROM t WHERE id = 1` shows (any of).
    pub plan_shows: &'static [&'static str],
    /// What an EXPLAIN ANALYZE's plan shows, where it has one: that the
    /// statement ran.
    pub analyzed_shows: &'static str,
    /// Updates the planner's numbers for table `{table}`.
    pub analyze: &'static str,
    /// Makes table `bin_t` with a binary column `b`; a value with a NUL,
    /// 0xFF, a quote and a backslash, as a literal; and as it's shown.
    pub binary: [&'static str; 3],
    /// Makes table `noted` (`id`, `total`, `plain`) with the comments "One
    /// row per checkout" on it and "VAT included" on `total`; `None` where
    /// there are no comments (then it's made without).
    pub comments: Option<&'static [&'static str]>,
    /// Makes sequence `agent_seq`; a read that moves it; and a query that
    /// says whether it moved (`false`: not yet). `None` without sequences.
    pub sequence: Option<[&'static str; 3]>,
    /// A read that switches the session's read-only setting off.
    pub read_only_off: Option<&'static str>,
    /// Makes table `agent_m`, whose changes a rollback can't undo.
    pub without_rollback: Option<&'static str>,
}

pub fn test_sql(engine: Engine) -> &'static TestSql {
    on_driver!(engine, &engine::db_tests::TEST_SQL)
}

pub(in crate::db) fn cells(o: &QueryOutcome) -> Vec<Vec<Option<&str>>> {
    o.rows.iter().map(|r| r.iter().map(|c| c.as_deref()).collect()).collect()
}

pub(in crate::db) async fn live_common(db: &Database) {
    // Leading comment, multiple statements, session state persisting.
    let o = db
        .run(
            "-- setup\nCREATE TEMPORARY TABLE t (id INT, name VARCHAR(20)); \
              INSERT INTO t VALUES (1, 'a;b'), (2, NULL);",
            DEFAULT_ROW_LIMIT,
        )
        .await
        .unwrap();
    assert_eq!(o.statements, 2);
    assert_eq!(o.rows_affected, Some(2));
    let o = db.run("/* temp table survives */ SELECT id, name FROM t ORDER BY id", DEFAULT_ROW_LIMIT).await.unwrap();
    assert_eq!(o.columns, ["id", "name"]);
    assert_eq!(cells(&o), vec![vec![Some("1"), Some("a;b")], vec![Some("2"), None]]);

    // Literals built for edits survive the trip through each server.
    let tricky = r"it's a \ test";
    let o = db.run(&format!("SELECT {}", sql_literal(tricky, db.engine())), DEFAULT_ROW_LIMIT).await.unwrap();
    assert_eq!(cells(&o), vec![vec![Some(tricky)]]);

    // EXPLAIN output formats as a plan on every engine.
    let o = db
        .run(
            &db.engine()
                .dialect()
                .expect("an SQL engine's test")
                .explain("SELECT id FROM t WHERE id = 1", db.version()),
            DEFAULT_ROW_LIMIT,
        )
        .await
        .unwrap();
    let plan = db.engine().dialect().expect("an SQL engine's test").format_plan(&o.columns, &o.rows).unwrap().text;
    assert!(test_sql(db.engine()).plan_shows.iter().any(|s| plan.contains(s)), "{plan}");

    // Zero-row result still has column headers.
    let o = db.run("SELECT id, name FROM t WHERE id > 100", DEFAULT_ROW_LIMIT).await.unwrap();
    assert_eq!(o.columns, ["id", "name"]);
    assert_eq!(o.rows, Vec::<Vec<Option<String>>>::new());

    // A script ending in an empty SELECT still gets its headers.
    let o = db.run("UPDATE t SET id = id; SELECT name FROM t WHERE id < 0", DEFAULT_ROW_LIMIT).await.unwrap();
    assert_eq!(o.columns, ["name"]);
    assert_eq!(o.rows, Vec::<Vec<Option<String>>>::new());

    // The last row-producing statement is shown.
    let o = db.run("SELECT 1 AS a; UPDATE t SET id = id + 10", DEFAULT_ROW_LIMIT).await.unwrap();
    assert_eq!(o.columns, ["a"]);
    assert_eq!(o.statements, 2);

    // Row cap: everything is counted, only the row limit kept.
    let big = test_sql(db.engine()).count_to_2500;
    let o = db.run(big, DEFAULT_ROW_LIMIT).await.unwrap();
    assert_eq!((o.rows.len(), o.total_rows), (DEFAULT_ROW_LIMIT, 2500));
    // Streaming: first page now, the rest on demand.
    let single = big.rsplit("; ").next().unwrap();
    let (o, stream) = db.run_streaming(single, 1000).await.unwrap();
    assert_eq!((o.rows.len(), o.columns.len()), (1000, 1));
    let stream = stream.expect("more rows to come");
    let p = stream.next_page(1000).await.unwrap();
    assert_eq!((p.rows.len(), p.done), (1000, false));
    let p = stream.next_page(1000).await.unwrap();
    assert_eq!((p.rows.len(), p.done), (500, true));
    drop(stream);
    // Dropping a stream part-way cancels it; the session frees up quickly.
    let (_, stream) = db.run_streaming(single, 10).await.unwrap();
    drop(stream);
    let after = tokio::time::timeout(Duration::from_secs(10), db.run("SELECT 5", DEFAULT_ROW_LIMIT))
        .await
        .expect("session freed after dropping the stream")
        .unwrap();
    assert_eq!(cells(&after), vec![vec![Some("5")]]);
    live_common_rest(db).await;
}

/// The part of [`live_common`] after streaming.
pub(in crate::db) async fn live_common_rest(db: &Database) {
    // Empty results keep their columns and have no stream.
    let (o, stream) = db.run_streaming("SELECT name FROM t WHERE id < 0", 1000).await.unwrap();
    assert_eq!((o.columns, o.rows.len(), stream.is_none()), (vec!["name".to_string()], 0, true));

    // The session is still usable afterwards.
    assert_eq!(cells(&db.run("SELECT 42", DEFAULT_ROW_LIMIT).await.unwrap()), vec![vec![Some("42")]]);

    assert!(db.run("SELEC nonsense", DEFAULT_ROW_LIMIT).await.is_err());
    assert_eq!(cells(&db.run("SELECT 1", DEFAULT_ROW_LIMIT).await.unwrap()), vec![vec![Some("1")]]);
}

/// `slow` cancelled part way; `stopped` checks what its run returned (each
/// engine stops a query its own way).
pub(in crate::db) async fn live_cancel(db: &Database, slow: &str, stopped: impl FnOnce(Result<QueryOutcome>)) {
    let runner = db.clone();
    let slow = slow.to_string();
    let handle = tokio::spawn(async move { runner.run(&slow, DEFAULT_ROW_LIMIT).await });
    tokio::time::sleep(Duration::from_millis(500)).await;
    db.cancel().await.unwrap();
    let result = tokio::time::timeout(Duration::from_secs(5), handle).await.expect("cancel took too long");
    stopped(result.unwrap());
    assert_eq!(cells(&db.run("SELECT 7", DEFAULT_ROW_LIMIT).await.unwrap()), vec![vec![Some("7")]]);
}

/// The engine whose database is a file, needing no server: for tests that
/// need a database that's always there. Only built with SQLite, so a test
/// that needs it without saying so (`#[cfg(feature = "sqlite")]`) doesn't
/// compile in a build without (CI's engines job), rather than failing when
/// it happens to run.
#[cfg(feature = "sqlite")]
pub fn file_engine() -> Engine {
    Engine::Sqlite
}

/// A file database at `path`.
#[cfg(feature = "sqlite")]
pub fn file_params(path: &std::path::Path, read_only: bool) -> ConnectParams {
    ConnectParams {
        engine: file_engine(),
        host: path.to_string_lossy().into_owned(),
        port: 0,
        user: String::new(),
        password: String::new(),
        database: String::new(),
        ssl_mode: SslMode::Disable,
        tls: crate::db::TlsFiles::default(),
        read_only,
        ssh: None,
        password_command: Vec::new(),
        for_agents: false,
    }
}

/// Opt-in: `PODELIS_TEST_SSH_DEST` names an ssh destination that can
/// reach the test databases (by the same host/port as the direct tests):
/// each SQL engine's whose server is set.
#[tokio::test]
async fn live_ssh_tunnel() {
    let Ok(dest) = std::env::var("PODELIS_TEST_SSH_DEST") else { return };
    for engine in Engine::BUILT.into_iter().filter(|e| e.dialect().is_some()) {
        let Some(mut params) = live_params(engine) else { continue };
        params.ssh = Some(dest.clone());
        let db = Database::connect(params.clone()).await.unwrap_or_else(|e| panic!("{engine:?}: {e:#}"));
        assert_eq!(cells(&db.run("SELECT 1", DEFAULT_ROW_LIMIT).await.unwrap()), vec![vec![Some("1")]]);
        db.close().await;

        params.ssh = Some("podelis-no-such-host.invalid".into());
        let err = format!("{:#}", Database::connect(params).await.err().expect("bad host fails"));
        assert!(err.contains("ssh tunnel failed"), "{engine:?}: {err}");
    }
}

/// Checks that a statement is judged by the server without running it.
pub(in crate::db) async fn live_check(db: &Database) {
    assert_eq!(db.check_statement("SELECT 1").await.unwrap(), CheckOutcome::Ok);
    let CheckOutcome::Problem { syntax, position, missing_feature, .. } =
        db.check_statement("SELECT * FRO t").await.unwrap()
    else {
        panic!("syntax error not reported");
    };
    assert!(syntax);
    // By its code: maybe a feature the server lacks (not on SQLite, whose
    // version is the one built in).
    assert_eq!(missing_feature, db.engine() != crate::db::Engine::Sqlite);
    assert!(position.is_some(), "position for syntax errors");
    let CheckOutcome::Problem { syntax, missing_feature, .. } =
        db.check_statement("SELECT * FROM podelis_no_such_table").await.unwrap()
    else {
        panic!("unknown table not reported");
    };
    assert!(!syntax && !missing_feature);
    // Preparing doesn't execute.
    db.run("CREATE TABLE IF NOT EXISTS podelis_chk (id INT PRIMARY KEY, note TEXT)", DEFAULT_ROW_LIMIT).await.unwrap();
    let catalog = db.catalog(false).await.unwrap();
    let (_, cols) = catalog.iter().find(|(t, _)| t.name == "podelis_chk").expect("in catalog");
    let keys: Vec<_> = cols.iter().map(|c| (c.name.as_str(), c.primary_key)).collect();
    assert_eq!(keys, [("id", true), ("note", false)]);
    assert_eq!(db.check_statement("DELETE FROM podelis_chk").await.unwrap(), CheckOutcome::Ok);
    db.run("INSERT INTO podelis_chk (id) VALUES (1)", DEFAULT_ROW_LIMIT).await.unwrap();
    assert_eq!(db.check_statement("DELETE FROM podelis_chk").await.unwrap(), CheckOutcome::Ok);
    let o = db.run("SELECT count(*) FROM podelis_chk", DEFAULT_ROW_LIMIT).await.unwrap();
    assert_eq!(cells(&o), vec![vec![Some("1")]]);
    db.run("DROP TABLE podelis_chk", DEFAULT_ROW_LIMIT).await.unwrap();
}

#[test]
fn ssl_mode_cycles() {
    assert_eq!(SslMode::Prefer.cycle(true), SslMode::Require);
    assert_eq!(SslMode::Disable.cycle(false), SslMode::VerifyFull);
    assert_eq!(SslMode::VerifyFull.cycle(true), SslMode::Disable);
}

/// Indexes, foreign keys and definitions, after `setup` created the tables;
/// `key_index`: the primary key has an index of its own (not SQLite's
/// INTEGER PRIMARY KEY, the rowid itself).
pub(in crate::db) async fn live_details(db: &Database, schema: &str, setup: &str, key_index: bool) {
    db.run(setup, DEFAULT_ROW_LIMIT).await.unwrap();
    let child = db.table_details(schema, "det_child").await.unwrap();
    let mut indexes: Vec<(bool, bool, &str)> =
        child.indexes.iter().map(|i| (i.primary, i.unique, i.columns.as_str())).collect();
    indexes.sort_unstable();
    if key_index {
        assert!(indexes.contains(&(true, true, "id")), "{indexes:?}");
    }
    assert!(indexes.contains(&(false, true, "email")), "{indexes:?}");
    assert!(indexes.contains(&(false, false, "parent_id")), "{indexes:?}");
    let fks: Vec<(&str, &str)> = child.foreign_keys.iter().map(|f| (f.column.as_str(), f.target.as_str())).collect();
    assert_eq!(fks, [("parent_id", "det_parent.id")]);
    let view = db.table_details(schema, "det_v").await.unwrap();
    let def = view.definition.unwrap().to_lowercase();
    assert!(def.contains("det_parent"), "{def}");
}

// A table-level FOREIGN KEY: MySQL before 9.0 parses a column's inline
// REFERENCES and ignores it.
pub(in crate::db) const DETAILS_TABLES: &str = "CREATE TABLE det_parent (id INTEGER PRIMARY KEY);
     CREATE TABLE det_child (id INTEGER PRIMARY KEY, parent_id INTEGER, email VARCHAR(100) UNIQUE,
                             FOREIGN KEY (parent_id) REFERENCES det_parent (id));
     CREATE INDEX det_child_parent ON det_child (parent_id);
     CREATE VIEW det_v AS SELECT id FROM det_parent;";

/// What the review flow relies on: `BEGIN;` before the writes in one run
/// leaves the transaction open, and ROLLBACK undoes them.
pub(in crate::db) async fn live_begin_in_script(db: &Database, table: &str) {
    db.run(&format!("DROP TABLE IF EXISTS {table}; CREATE TABLE {table} (x INT); INSERT INTO {table} VALUES (1)"), 10)
        .await
        .unwrap();
    let o = db.run(&format!("BEGIN;\nUPDATE {table} SET x = 2 WHERE x = 1"), 10).await.unwrap();
    assert_eq!(o.rows_affected, Some(1));
    // Where the engine can tell (PostgreSQL, MySQL), it's open.
    if let Some(state) = db.transaction_state().await {
        assert_eq!(state, TxnState::Open);
    }
    db.run("ROLLBACK", 10).await.unwrap();
    let o = db.run(&format!("SELECT x FROM {table}"), 10).await.unwrap();
    assert_eq!(cells(&o), vec![vec![Some("1")]]);
    db.run(&format!("DROP TABLE {table}"), 10).await.unwrap();
}

/// Killing the session's server process: a read reconnects and runs again,
/// a write reports the reconnect instead of retrying.
pub(in crate::db) async fn live_reconnect(db: &Database, other: &Database, pid_sql: &str, kill: &str) {
    let pid = |o: &QueryOutcome| o.rows[0][0].clone().unwrap();
    let before = pid(&db.run(pid_sql, 10).await.unwrap());
    other.run(&kill.replace("{pid}", &before), 10).await.unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    // Not even a read is run again: said, and run by hand.
    let o = rerun(db, pid_sql, 10).await;
    assert_ne!(pid(&o), before);
    // Its supervisor said so itself.
    let health = db.health().borrow().clone();
    // (Reconnected, then live again: the run by hand answered.)
    assert_eq!((health.state, health.reconnects), (HealthState::Live, 1));

    let now = pid(&o);
    other.run(&kill.replace("{pid}", &now), 10).await.unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    let e = db.run("CREATE TEMPORARY TABLE podelis_rc (x INT)", 10).await.unwrap_err();
    assert!(crate::db::is_reconnected(&e), "{e:#}");
    // Not the link's: it's fine now, and the statement's to run again.
    assert!(!crate::db::is_link_failure(&e), "{e:#}");
    assert!(db.run(pid_sql, 10).await.is_ok());
    assert_eq!(db.health().borrow().state, HealthState::Live, "it answered since");
    db.close().await;
    assert_eq!(db.health().borrow().state, HealthState::Closed);
}

/// `sql` after a reconnect: sent on the new session if the old one held
/// nothing; else not (said so), then run by hand on it.
pub(in crate::db) async fn rerun(db: &Database, sql: &str, limit: usize) -> QueryOutcome {
    match db.run(sql, limit).await {
        // The old session held nothing: sent on the new one at once.
        Ok(outcome) => {
            let health = db.health().borrow().clone();
            assert!(health.reconnects > 0 && health.lost.is_empty(), "{health:?}");
            outcome
        }
        // The link broke while it ran (whether it ran isn't known); or the
        // old session held something, now gone: not sent, for the user to
        // know.
        Err(err) => {
            assert!(crate::db::is_reconnected(&err), "{err:#}");
            let not_sent = crate::db::error_message(&err).contains("wasn't sent");
            assert!(!not_sent || !db.health().borrow().lost.is_empty(), "refused only for what's lost: {err:#}");
            db.run(sql, limit).await.expect("run again by hand, on the new session")
        }
    }
}

/// A stream queued behind other work whose caller is gone before its turn
/// sends nothing: the next run, once that work is done, is answered at
/// once, not after `slow` (a query whose first row takes seconds).
pub(in crate::db) async fn a_queued_stream_whose_caller_is_gone_sends_nothing(db: &Database, slow: &str) {
    let held = db.clone();
    let holding = tokio::spawn(async move {
        held.with_session(|_| Box::pin(async { tokio::time::sleep(Duration::from_millis(300)).await })).await
    });
    tokio::time::sleep(Duration::from_millis(50)).await;
    let streaming = db.clone();
    let slow = slow.to_string();
    // Its job queued (not `run_streaming`'s check first, which waits too).
    let queued = tokio::spawn(async move { streaming.run_streaming_once(&slow, 10).await.map(drop) });
    tokio::time::sleep(Duration::from_millis(50)).await;
    queued.abort();
    holding.await.unwrap().unwrap();
    let o = tokio::time::timeout(Duration::from_secs(1), db.run("SELECT 7", 1))
        .await
        .expect("not behind the stream: it wasn't sent")
        .unwrap();
    assert_eq!(cells(&o), vec![vec![Some("7")]]);
}

/// What `freezing_proxy`'s link does, switched by the test.
#[derive(Clone, Default)]
struct Link {
    /// The connections it has stop forwarding (what's sent is dropped,
    /// nothing closes): a link that died without a word (a VPN, a laptop's
    /// sleep, a NAT's timeout).
    freeze: Arc<AtomicBool>,
    /// New connections are closed at once: the server's gone too.
    down: Arc<AtomicBool>,
    /// New connections are taken, and never answered: a server that
    /// hangs.
    hang: Arc<AtomicBool>,
}

impl Link {
    fn set(flag: &AtomicBool, on: bool) {
        flag.store(on, Ordering::SeqCst);
    }
}

/// A TCP proxy to `target` on a port of its own, doing what `link` says
/// (new connections work unless it's down or hanging).
async fn freezing_proxy(target: (String, u16), link: Link) -> u16 {
    let Link { freeze, down, hang } = link;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((client, _)) = listener.accept().await {
            if down.load(Ordering::SeqCst) {
                drop(client);
                continue;
            }
            if hang.load(Ordering::SeqCst) {
                tokio::spawn(async move {
                    let _held = client;
                    std::future::pending::<()>().await;
                });
                continue;
            }
            let Ok(server) = tokio::net::TcpStream::connect((target.0.as_str(), target.1)).await else { continue };
            // Born frozen-free: frozen only by a freeze after it opened.
            let born_frozen = freeze.load(Ordering::SeqCst);
            let freeze = Arc::clone(&freeze);
            tokio::spawn(async move {
                let (cr, cw) = client.into_split();
                let (sr, sw) = server.into_split();
                let back = Arc::clone(&freeze);
                tokio::join!(forward(cr, sw, freeze, born_frozen), forward(sr, cw, back, born_frozen));
            });
        }
    });
    port
}

/// One way of `freezing_proxy`'s connection.
async fn forward(
    mut from: tokio::net::tcp::OwnedReadHalf,
    mut to: tokio::net::tcp::OwnedWriteHalf,
    freeze: Arc<AtomicBool>,
    born_frozen: bool,
) {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let mut buf = vec![0u8; 65536];
    loop {
        let n = match from.read(&mut buf).await {
            Ok(0) | Err(_) => return,
            Ok(n) => n,
        };
        if (born_frozen || !freeze.load(Ordering::SeqCst)) && to.write_all(&buf[..n]).await.is_err() {
            return;
        }
    }
}

/// A link that dies without a word while a result's rows are still open
/// (the next SELECT waited for good, until a
/// restart). The check before a run waits for the session (the rows'
/// cancel holds it, itself on a dead connection of the pool) and finds
/// it doesn't answer; the server still answers on a new connection; and
/// the run opens a new session and answers, saying it reconnected.
pub(in crate::db) async fn live_dead_link(engine: Engine, big: &str) {
    let Some(mut params) = live_params(engine) else { return };
    let freeze = Arc::new(AtomicBool::new(false));
    let link = Link { freeze: Arc::clone(&freeze), ..Link::default() };
    params.port = freezing_proxy((params.host.clone(), params.port), link).await;
    params.host = "127.0.0.1".into();
    let db = Database::connect(params).await.expect("connect");
    db.run("SELECT 1", 10).await.unwrap();
    // A connection of the pool's, idle in it from here on (as after `d`).
    db.activity().await.unwrap();
    let (_, rows) = db.run_streaming(big, 100).await.unwrap();
    assert!(rows.is_some(), "rows left to stream");
    tokio::time::sleep(Duration::from_millis(500)).await;
    freeze.store(true, Ordering::SeqCst);
    drop(rows);
    let check = tokio::time::timeout(Duration::from_secs(60), db.answers_within(Duration::from_secs(5))).await;
    let err = check.expect("the check ends").expect_err("a dead session doesn't answer");
    assert!(crate::db::is_unreachable(&err) || format!("{err:#}").contains("doesn't answer"), "{err:#}");
    // Its supervisor reported it lost, without anyone reading that message.
    assert!(matches!(db.health().borrow().state, HealthState::Lost(_)), "{:?}", db.health().borrow());
    // The server answers about it on a new connection: waiting for a
    // statement (PostgreSQL, whose cancel got through), still sending the
    // rows nobody reads (MySQL, whose cancel went through the frozen one),
    // or, under load, already ended by the server.
    let seen = tokio::time::timeout(Duration::from_secs(15), db.own_session()).await.expect("an answer");
    let seen = seen.unwrap();
    assert!(matches!(seen, Some(OwnSession::Idle(_) | OwnSession::Busy | OwnSession::Gone)), "{seen:?}");
    let outcome =
        tokio::time::timeout(Duration::from_secs(60), rerun(&db, "SELECT 42", 10)).await.expect("not for good");
    assert_eq!(outcome.rows[0][0].as_deref(), Some("42"));
    let health = db.health().borrow().clone();
    assert_eq!((health.state, health.reconnects), (HealthState::Live, 1), "back, on a new session");
}

/// Waits for the connection's supervisor to report what `want` says.
async fn reported(health: &mut watch::Receiver<Health>, within: Duration, want: fn(&HealthState) -> bool) {
    let until = async {
        loop {
            if want(&health.borrow_and_update().state) {
                return;
            }
            health.changed().await.expect("reports go on while the connection is open");
        }
    };
    let in_time = tokio::time::timeout(within, until).await.is_ok();
    assert!(in_time, "not reported in {within:?}: {:?}", health.borrow());
}

/// A connection's supervisor keeps it on its own: with the heartbeat on,
/// a link that died is found lost and the session reopened, without a run
/// or the app asking; a server that's gone too is checked at growing
/// waits, then paused (not tried for hours), until a check asked for finds
/// it back and the checks go on.
pub(in crate::db) async fn live_supervisor_keeps_the_connection(engine: Engine) {
    let Some(params) = live_params(engine) else { return };
    // A link that dies, the server still there: back by itself.
    let link = Link::default();
    let db = through_proxy(&params, &link).await;
    let mut health = db.health();
    db.run("SELECT 1", 10).await.unwrap();
    db.set_heartbeat(Some(Duration::from_millis(200)));
    Link::set(&link.freeze, true);
    reported(&mut health, Duration::from_secs(10), |s| matches!(s, HealthState::Lost(_))).await;
    assert!(health.borrow().next_check.is_some(), "when it's checked next, for the countdown");
    reported(&mut health, Duration::from_secs(15), |s| *s == HealthState::Reconnected).await;
    // Reopened by a check, told to nobody yet: the next run isn't sent
    // (it says so), then runs.
    assert_eq!(rerun(&db, "SELECT 7", 10).await.rows[0][0].as_deref(), Some("7"));

    // The server gone too: checked, then paused.
    let link = Link::default();
    let db = through_proxy(&params, &link).await;
    let mut health = db.health();
    db.run("SELECT 1", 10).await.unwrap();
    db.set_heartbeat(Some(Duration::from_millis(200)));
    Link::set(&link.freeze, true);
    Link::set(&link.down, true);
    reported(&mut health, Duration::from_secs(10), |s| matches!(s, HealthState::Lost(_))).await;
    reported(&mut health, Duration::from_secs(20), |s| matches!(s, HealthState::Paused(_))).await;
    assert_eq!(health.borrow().next_check, None, "no more checks until asked");
    // A check asked for, the server still gone: the pause ends, and the
    // checks go on by themselves.
    assert!(db.check_now().await.is_err(), "still gone");
    let resumed = health.borrow_and_update().clone();
    assert!(matches!(resumed.state, HealthState::Lost(_)) && resumed.next_check.is_some(), "{resumed:?}");
    // Back: found by those checks, and reconnected.
    Link::set(&link.down, false);
    reported(&mut health, Duration::from_secs(20), |s| *s == HealthState::Reconnected).await;
    assert_eq!(rerun(&db, "SELECT 8", 10).await.rows[0][0].as_deref(), Some("8"));
}

/// A connection to `params`' server through a `freezing_proxy` on `link`.
async fn through_proxy(params: &ConnectParams, link: &Link) -> Database {
    let mut params = params.clone();
    params.port = freezing_proxy((params.host.clone(), params.port), link.clone()).await;
    params.host = "127.0.0.1".into();
    Database::connect(params).await.expect("connect")
}

/// A `COPY` stopped while its link hangs: its abort isn't answered, so
/// the session's given up on (said lost), and the next run opens a new
/// one rather than sending SQL on the old.
#[cfg(feature = "postgres")]
pub(in crate::db) async fn live_an_unanswered_copy_abort_gives_the_session_up() {
    let Some(params) = live_params(Engine::Postgres) else { return };
    let link = Link::default();
    let db = through_proxy(&params, &link).await;
    db.run("CREATE TEMP TABLE podelis_copied (x int)", 1).await.unwrap();
    let copying = db.clone();
    let import = tokio::spawn(async move {
        let rows = std::iter::repeat_with(|| Ok(b"1\n".to_vec()));
        copying.copy_in("COPY podelis_copied FROM STDIN", 1, rows).await
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    Link::set(&link.freeze, true);
    import.abort();
    let _ = import.await;
    let mut health = db.health();
    reported(&mut health, Duration::from_secs(10), |s| matches!(s, HealthState::Lost(_))).await;
    // The temporary table went with the old session: a new one has none.
    let rerun = tokio::time::timeout(Duration::from_secs(20), rerun(&db, "SELECT 7", 1)).await.expect("a new session");
    assert_eq!(cells(&rerun), vec![vec![Some("7")]]);
}

/// With a transaction open, a check only asks whether the session answers;
/// a session the server ended (killed by `kill`, `{pid}` its id from
/// `pid_sql`) has lost the transaction already, so it's reopened (`R` gets
/// it back, the reconnect says so), not taken for an answer.
pub(in crate::db) async fn live_a_check_reopens_a_killed_session_in_a_transaction(
    engine: Engine,
    pid_sql: &str,
    kill: &str,
) {
    let Some(db) = live_db(engine).await else { return };
    let Some(other) = live_db(engine).await else { return };
    let pid = db.run(pid_sql, 1).await.unwrap().rows[0][0].clone().unwrap();
    db.note_transaction(true);
    other.run(&kill.replace("{pid}", &pid), 1).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    let (_, reconnected) = db.check_now().await.expect("reopened: the transaction was gone already");
    assert!(reconnected);
    assert_eq!(db.health().borrow().reconnects, 1, "{:?}", db.health().borrow());
}

/// The check before a run, on a session the server ended (a restart, a
/// kill): broken at once, not "no answer in 5 s"; the run goes on, opens a
/// new session, and says it reconnected.
pub(in crate::db) async fn live_a_run_after_a_killed_session_reconnects(engine: Engine, pid_sql: &str, kill: &str) {
    let Some(db) = live_db(engine).await else { return };
    let Some(other) = live_db(engine).await else { return };
    let pid = db.run(pid_sql, 1).await.unwrap().rows[0][0].clone().unwrap();
    other.run(&kill.replace("{pid}", &pid), 1).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    let started = std::time::Instant::now();
    db.answers_within(Duration::from_secs(5)).await.expect("broken is no reason to stop the run");
    assert!(started.elapsed() < Duration::from_secs(3), "at once: {:?}", started.elapsed());
    let outcome = rerun(&db, "SELECT 5", 10).await;
    assert_eq!(outcome.rows[0][0].as_deref(), Some("5"));
}

/// A stream whose link breaks while its rows are read reopens the session
/// itself, in its own turn: said (a reconnect), and the next run runs as it
/// is, on the new session (nothing in between got the broken one).
pub(in crate::db) async fn live_a_broken_stream_reopens_its_session(
    engine: Engine,
    big: &str,
    pid_sql: &str,
    kill: &str,
) {
    let Some(db) = live_db(engine).await else { return };
    let Some(other) = live_db(engine).await else { return };
    let pid = db.run(pid_sql, 1).await.unwrap().rows[0][0].clone().unwrap();
    let (_, rows) = db.run_streaming(big, 10).await.unwrap();
    let rows = rows.expect("more to read");
    other.run(&kill.replace("{pid}", &pid), 1).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    // The rows already buffered may come; read until it breaks.
    let mut broke = false;
    for _ in 0..1000 {
        match rows.next_page(1000).await {
            Ok(page) if page.done => break,
            Ok(_) => {}
            Err(_) => {
                broke = true;
                break;
            }
        }
    }
    if !broke {
        return; // all of it was on its way already
    }
    let mut health = db.health();
    reported(&mut health, Duration::from_secs(10), |s| *s == HealthState::Reconnected).await;
    assert_eq!(db.run("SELECT 3", 1).await.expect("on the new session, as it is").rows[0][0].as_deref(), Some("3"));
}

/// A lost connection with a transaction open is never reopened by the
/// checks (that would lose the transaction without a word): they only ask
/// whether it answers. Once the transaction's done with, it's reopened.
pub(in crate::db) async fn live_a_lost_transaction_isnt_reopened_behind_its_back(engine: Engine) {
    let Some(params) = live_params(engine) else { return };
    let link = Link::default();
    let db = through_proxy(&params, &link).await;
    let mut health = db.health();
    db.run("SELECT 1", 10).await.unwrap();
    db.note_transaction(true);
    db.set_heartbeat(Some(Duration::from_millis(200)));
    Link::set(&link.freeze, true);
    reported(&mut health, Duration::from_secs(10), HealthState::is_lost).await;
    // Checked again and again (paused, even): never reopened.
    tokio::time::sleep(Duration::from_secs(3)).await;
    let seen = health.borrow().clone();
    assert!(seen.state.is_lost() && seen.reconnects == 0, "{seen:?}");
    // The transaction's done with (rolled back by the user, say): the
    // next check reopens it.
    db.note_transaction(false);
    let (_, reconnected) = db.check_now().await.expect("a new session");
    assert!(reconnected);
    assert_eq!(db.health().borrow().reconnects, 1);
}

/// A check whose time runs out while it reopens a session given up on
/// (the server hangs) leaves it to be reopened by the next run, not closed
/// for good.
pub(in crate::db) async fn live_a_check_cut_short_while_reopening(engine: Engine) {
    let Some(params) = live_params(engine) else { return };
    let link = Link::default();
    let db = through_proxy(&params, &link).await;
    db.run("SELECT 1", 10).await.unwrap();
    db.abandon_session();
    Link::set(&link.hang, true);
    assert!(db.check_now().await.is_err(), "the reopen hangs past the check's time");
    Link::set(&link.hang, false);
    // Reopened by the next run, not "disconnected" (which isn't sent).
    let o = rerun(&db, "SELECT 9", 10).await;
    assert_eq!(o.rows[0][0].as_deref(), Some("9"));
}

/// What the server says of the session's own state, which a run that
/// seems to hang is checked by: busy while it runs, waiting when it's
/// done, gone once the server ends it (a
/// dropped link left a run waiting for good).
pub(in crate::db) async fn live_own_session(engine: Engine, slow: &str, kill: &str) {
    let Some(db) = live_db(engine).await else { return };
    let other = live_db(engine).await.unwrap();
    let runner = db.clone();
    let slow_sql = slow.to_string();
    let handle = tokio::spawn(async move { runner.run(&slow_sql, 10).await });
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(db.own_session().await.unwrap(), Some(OwnSession::Busy));
    handle.await.unwrap().unwrap();
    tokio::time::sleep(Duration::from_millis(1100)).await;
    assert!(matches!(db.own_session().await.unwrap(), Some(OwnSession::Idle(s)) if s >= 1));
    let pid = db.session_id().to_string();
    other.run(&kill.replace("{pid}", &pid), 10).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(db.own_session().await.unwrap(), Some(OwnSession::Gone));
}

/// The activity view sees another session's running query, and can cancel
/// it; EXPLAIN ANALYZE shows actual numbers.
pub(in crate::db) async fn live_activity(engine: Engine, slow: &str, cancelled_is_an_error: bool) {
    let Some(db) = live_db(engine).await else { return };
    let other = live_db(engine).await.unwrap();
    let runner = other.clone();
    let slow_sql = slow.to_string();
    let handle = tokio::spawn(async move { runner.run(&slow_sql, 10).await });
    tokio::time::sleep(Duration::from_millis(600)).await;
    let sessions = db.activity().await.unwrap();
    // Only this test's query (others may be sleeping in parallel).
    let busy = sessions.iter().find(|a| a.query.contains("podelis_activity_test")).expect("sees the slow query");
    assert!(!busy.own);
    db.stop_session(busy.id, false).await.unwrap();
    let result = tokio::time::timeout(Duration::from_secs(5), handle).await.expect("cancelled quickly").unwrap();
    if cancelled_is_an_error {
        assert!(result.is_err());
    }
    // MySQL before 8.0.18 has none.
    let Some(explain) = engine.dialect().expect("an SQL engine's test").explain_analyze("SELECT 1", db.version())
    else {
        return;
    };
    let o = db.run(&explain, 10).await.unwrap();
    let plan = engine.dialect().expect("an SQL engine's test").format_plan(&o.columns, &o.rows).unwrap().text;
    // MariaDB's ANALYZE: the actual rows in a column of their own.
    assert!(plan.contains("actual time") || plan.contains("r_rows"), "{plan}");
}

/// Binary values show in each engine's hex notation, and that text goes
/// back into SQL as a literal equal to the stored value (for editing cells
/// and `INSERT` exports).
#[tokio::test]
async fn binary_values_show_in_hex_and_go_back_as_literals() {
    for engine in Engine::BUILT {
        let Some((db, _)) = own_live_db(engine, "podelis_bin").await else { continue };
        let [create, insert, shown] = test_sql(engine).binary;
        db.run(&format!("{create}; INSERT INTO bin_t VALUES ({insert}), ({insert})"), 1).await.unwrap();
        let o = db.run("SELECT b FROM bin_t", DEFAULT_ROW_LIMIT).await.unwrap();
        assert_eq!(o.rows[0][0].as_deref(), Some(shown), "{engine:?}");
        let literal = value_literal(shown, &o.column_types[0], engine);
        let o = db.run(&format!("SELECT count(*) FROM bin_t WHERE b = {literal}"), 1).await.unwrap();
        assert_eq!(o.rows[0][0].as_deref(), Some("2"), "{engine:?}: {literal}");
        db.run("DROP TABLE bin_t", 1).await.unwrap();
    }
}

/// Every foreign key of the database, on each engine: what related tables
/// are made from.
#[tokio::test]
async fn links_on_each_engine() {
    for engine in Engine::BUILT {
        let Some((db, _)) = own_live_db(engine, "podelis_links").await else { continue };
        linked_tables(&db, "link_parent", "link_child").await;
        let links = db.links().await.unwrap();
        let link = links.iter().find(|l| l.table == "link_child").unwrap_or_else(|| panic!("{engine:?}: {links:?}"));
        assert_eq!(
            (link.column.as_str(), link.target_table.as_str(), link.target_column.as_deref()),
            ("parent_id", "link_parent", Some("id")),
            "{engine:?}"
        );
        drop_linked_tables(&db, "link_parent", "link_child").await;
    }
}

/// Comments on tables and columns, which the gateway shows models, on
/// each engine that has them (each says how: `TestSql::comments`).
#[tokio::test]
async fn comments_on_each_engine() {
    for engine in Engine::BUILT {
        let Some((db, _)) = own_live_db(engine, "podelis_comments").await else { continue };
        db.run("DROP VIEW IF EXISTS noted_view", 1).await.unwrap();
        db.run("DROP TABLE IF EXISTS noted", 1).await.unwrap();
        let commented = test_sql(engine).comments;
        for sql in commented.unwrap_or(&["CREATE TABLE noted (id INT PRIMARY KEY, total NUMERIC, plain INT)"]) {
            db.run(sql, 1).await.unwrap();
        }
        db.run("CREATE VIEW noted_view AS SELECT id FROM noted", 1).await.unwrap();
        let comments = db.comments().await.unwrap();
        let mine: Vec<(Option<&str>, &str)> = comments
            .iter()
            .filter(|c| c.table.starts_with("noted"))
            .map(|c| (c.column.as_deref(), c.text.as_str()))
            .collect();
        let expected: &[(Option<&str>, &str)] =
            if commented.is_some() { &[(None, "One row per checkout"), (Some("total"), "VAT included")] } else { &[] };
        assert_eq!(mine, expected, "{engine:?}");
        db.run("DROP VIEW noted_view", 1).await.unwrap();
        db.run("DROP TABLE noted", 1).await.unwrap();
    }
}

/// What the gateway reads to show a model a database (the catalog, the
/// foreign keys, the comments) holds no row, on each engine: a table with
/// a value no schema would have, its statistics updated, then all three
/// read. (MongoDB, which samples documents for its fields: its own test.)
#[tokio::test]
async fn the_catalog_holds_no_row_on_each_engine() {
    const SECRET: &str = "ROW-VALUE-NEVER-IN-CATALOG";
    for engine in Engine::BUILT {
        let Some((db, _)) = own_live_db(engine, "podelis_no_rows").await else { continue };
        db.run("DROP TABLE IF EXISTS leak_check", 1).await.unwrap();
        db.run("CREATE TABLE leak_check (id INT PRIMARY KEY, note VARCHAR(40))", 1).await.unwrap();
        db.run(&format!("INSERT INTO leak_check VALUES (1, '{SECRET}'), (2, '{SECRET}')"), 1).await.unwrap();
        // Statistics too: some engines keep a column's common values there.
        db.run(&test_sql(engine).analyze.replace("{table}", "leak_check"), 1).await.unwrap();
        let catalog = format!("{:?}", db.catalog(false).await.unwrap());
        let links = format!("{:?}", db.links().await.unwrap());
        let comments = format!("{:?}", db.comments().await.unwrap());
        // Dropped before any check: a failure leaves no values behind.
        db.run("DROP TABLE leak_check", 1).await.unwrap();
        assert!(catalog.contains("leak_check") && catalog.contains("note"), "{engine:?}: the table is listed");
        for (what, text) in [("catalog", &catalog), ("links", &links), ("comments", &comments)] {
            assert!(!text.contains(SECRET), "{engine:?}: its {what} holds a row: {text}");
        }
    }
}

/// What a heavy-query guard asks about: the tables a read would read in
/// full, with about how many rows (the plan's estimate, else the catalog's;
/// with neither, as SQLite, it can't tell, and says none).
#[tokio::test]
async fn full_scans_on_live_servers() {
    for engine in Engine::BUILT {
        let Some((db, _)) = own_live_db(engine, "podelis_scans").await else { continue };
        db.run("DROP TABLE IF EXISTS scan_big", 1).await.unwrap();
        db.run("CREATE TABLE scan_big (id INT PRIMARY KEY, note VARCHAR(20))", 1).await.unwrap();
        let rows: Vec<String> = (1..=2000).map(|i| format!("({i}, 'n{i}')")).collect();
        db.run(&format!("INSERT INTO scan_big VALUES {}", rows.join(", ")), 1).await.unwrap();
        db.run(&test_sql(engine).analyze.replace("{table}", "scan_big"), 1).await.unwrap();
        // A value within the column's range: a planner that keeps each
        // column's least and greatest (DuckDB's) skips a table that can't
        // have it.
        let scans = db.full_scans("SELECT * FROM scan_big WHERE note = 'n1x'").await.unwrap();
        let tables = db.tables(false).await.unwrap();
        if tables.iter().find(|t| t.name == "scan_big").is_some_and(|t| t.rows.is_none()) {
            assert!(scans.is_empty(), "{engine:?}: {scans:?}");
            continue;
        }
        let (table, rows) = scans.first().unwrap_or_else(|| panic!("{engine:?}: no full scan found"));
        assert!(["scan_big", "public.scan_big", "main.scan_big"].contains(&table.as_str()), "{engine:?}: {table}");
        assert!(*rows > 1000.0, "{engine:?}: {rows}");
        // By its key: no full scan; writes aren't planned.
        assert!(db.full_scans("SELECT * FROM scan_big WHERE id = 5").await.unwrap().is_empty(), "{engine:?}");
        assert!(db.full_scans("DELETE FROM scan_big WHERE note = 'x'").await.unwrap().is_empty(), "{engine:?}");
        assert!(db.full_scans("SELECT * FROM scan_big LIMIT 5").await.unwrap().is_empty(), "{engine:?}: limited");
        db.run("DROP TABLE scan_big", 1).await.unwrap();
    }
}

/// A plan while the session is busy: on a connection of its own, until the
/// session's settings change (or for SQLite, never).
#[tokio::test]
async fn live_plans_aside_while_the_session_is_busy() {
    for engine in Engine::BUILT {
        let Some((db, _)) = own_live_db(engine, "podelis_aside").await else { continue };
        let explain = engine.dialect().expect("an SQL engine's test").explain("SELECT 1", db.version());
        // Where a query can't wait, there's nothing to plan around.
        let Some(sleep) = test_sql(engine).sleep.map(|s| s.replace("{s}", "1")) else {
            assert!(db.run_aside(&explain, DEFAULT_ROW_LIMIT).await.unwrap().is_none(), "{engine:?}");
            continue;
        };
        // The session busy with a slow query meanwhile.
        let busy = {
            let db = db.clone();
            tokio::spawn(async move { db.run(&sleep, DEFAULT_ROW_LIMIT).await })
        };
        tokio::time::sleep(Duration::from_millis(100)).await;
        let started = Instant::now();
        let plan = db.run_aside(&explain, DEFAULT_ROW_LIMIT).await.unwrap().expect("made aside");
        assert!(started.elapsed() < Duration::from_millis(900), "didn't wait for the session");
        assert!(!plan.rows.is_empty(), "{engine:?}: {plan:?}");
        busy.await.unwrap().unwrap();
        db.mark_session_changed();
        assert!(db.run_aside(&explain, DEFAULT_ROW_LIMIT).await.unwrap().is_none());
    }
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn a_session_given_up_on_is_opened_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.db");
    let db = Database::connect(file_params(&path, false)).await.unwrap();
    db.run("create temp table only_here (x int)", 10).await.unwrap();
    db.answers_within(std::time::Duration::from_secs(1)).await.unwrap();
    // Given up on mid-call: the next run isn't sent, and says why; then
    // it has a session of its own (the temporary table, the old session's,
    // is gone with it).
    db.abandon_session();
    let err = db.run("create table w (x int)", 10).await.unwrap_err();
    assert!(crate::db::is_reconnected(&err), "{err:#}");
    assert!(crate::db::error_message(&err).contains("wasn't sent"), "{err:#}");
    assert!(db.run("select * from w", 10).await.is_err(), "not created");
    let err = db.run("select * from only_here", 10).await.unwrap_err();
    assert!(crate::db::error_message(&err).contains("no such table"), "{err:#}");
    // One that held nothing: the run goes on, on a new session.
    db.abandon_session();
    assert_eq!(cells(&db.run("select 1", 10).await.unwrap()), vec![vec![Some("1")]]);
    db.run("select 1", 10).await.unwrap();
}

/// The statements Podėlis writes itself, in each engine's dialect: ending a
/// transaction, savepoints, the ping, a sandbox's session (MySQL's
/// autocommit), a file database's copy, and the statements for rows.
#[test]
fn the_statements_podelis_writes() {
    for engine in Engine::ALL {
        let Some(d) = engine.dialect() else { continue };
        assert_eq!((d.end(TxEnd::Commit), d.end(TxEnd::Rollback)), ("COMMIT", "ROLLBACK"), "{engine:?}");
        assert_eq!(d.savepoint("p_1"), "SAVEPOINT p_1");
        assert_eq!(d.rollback_to_savepoint("p_1"), "ROLLBACK TO SAVEPOINT p_1");
        assert_eq!(d.ping(), "SELECT 1");
        assert_eq!(d.sandbox_session().is_some(), d.capabilities().ddl_commits, "{engine:?}: MySQL's autocommit");
        // Only a file is copied (not every file engine can yet: DuckDB).
        assert!(d.copy_into("/tmp/x.db").is_none() || engine.is_file_based(), "{engine:?}");
        assert_eq!(d.select_rows("t", None, None), "SELECT * FROM t");
        assert_eq!(d.select_rows("t", Some("a = 1"), Some(100)), "SELECT * FROM t WHERE a = 1 LIMIT 100");
        let columns = ["a".to_string(), "b".to_string()];
        assert_eq!(
            d.insert("t", &columns, &["(1, 2)".into(), "(3, 4)".into()]),
            "INSERT INTO t (a, b) VALUES (1, 2), (3, 4)"
        );
        let set = [("a".to_string(), "1".to_string()), ("b".to_string(), "NULL".to_string())];
        assert_eq!(d.update("t", &set, "id = 7"), "UPDATE t SET a = 1, b = NULL WHERE id = 7");
        assert_eq!(d.delete("t", "(id = 7) OR (id = 8)"), "DELETE FROM t WHERE (id = 7) OR (id = 8)");
    }
    let copy = Engine::ALL.into_iter().find(|e| e.is_file_based()).and_then(|e| e.dialect()?.copy_into("/tmp/o'k.db"));
    assert_eq!(copy.as_deref(), Some("VACUUM INTO '/tmp/o''k.db'"), "the path quoted as a literal");
}

/// Each engine words its own connection errors, and only its dialect
/// answers them; the network's are no engine's, and `hint` finds both.
#[test]
fn each_engine_hints_at_its_own_connection_errors() {
    let whose = |message: &str| {
        let m = message.to_lowercase();
        Engine::ALL.into_iter().filter(|e| e.backend().connect_hint(&m).is_some()).collect::<Vec<_>>()
    };
    let postgres = "password authentication failed for user \"app\"";
    let mysql = "Access denied for user 'root'@'localhost' (using password: NO)";
    let sqlite = "unable to open database file";
    assert_eq!(whose(postgres), [Engine::Postgres]);
    assert_eq!(whose(mysql), [Engine::MySql]);
    assert_eq!(whose(sqlite), [Engine::Sqlite]);
    assert!(whose("Connection refused (os error 61)").is_empty(), "the network's");
    for message in [postgres, mysql, sqlite, "Connection refused (os error 61)", "invalid peer certificate"] {
        assert!(super::diagnose::hint(message).is_some(), "{message}");
    }
    assert!(super::diagnose::hint(mysql).unwrap().contains("wants a password"));
}

// Column types across engines (`db::types`): each engine's names from its
// dialect, the standard's shared.
#[cfg(test)]
mod types {
    use super::super::types::{same_type, translate_type};
    use super::*;

    const PG: Engine = Engine::Postgres;
    const MY: Engine = Engine::MySql;
    const LITE: Engine = Engine::Sqlite;
    #[test]
    fn the_same_types_under_other_names() {
        // What the catalogs report for the same CREATE TABLE.
        for (pg, my) in [
            ("int4", "int"),
            ("int8", "bigint"),
            ("int2", "smallint"),
            ("varchar(120)", "varchar(120)"),
            ("char(3)", "char(3)"),
            ("numeric(10,2)", "decimal(10,2)"),
            ("float4", "float"),
            ("float8", "double"),
            ("bool", "tinyint(1)"),
            ("timestamp", "datetime(6)"),
            ("timestamptz", "timestamp(3)"),
            ("bytea", "longblob"),
            ("jsonb", "json"),
            ("text", "mediumtext"),
        ] {
            assert!(same_type(PG, pg, MY, my), "{pg} = {my}");
        }
        for (pg, my) in [("varchar(120)", "varchar(255)"), ("int4", "int unsigned"), ("timestamp", "timestamp")] {
            assert!(!same_type(PG, pg, MY, my), "{pg} ≠ {my}");
        }
        // SQLite keeps only the affinity.
        assert!(same_type(LITE, "INTEGER", PG, "int4") && same_type(LITE, "NVARCHAR(120)", MY, "varchar(40)"));
        assert!(!same_type(LITE, "INTEGER", PG, "text"));
    }

    #[test]
    fn types_as_another_engine_writes_them() {
        let to = |from, ty, to| translate_type(from, ty, to);
        assert_eq!(to(PG, "varchar(120)", MY).as_deref(), Some("varchar(120)"));
        assert_eq!(to(PG, "varchar", MY).as_deref(), Some("longtext"));
        assert_eq!(to(PG, "numeric", MY).as_deref(), Some("decimal(65,30)"));
        assert_eq!(to(PG, "timestamptz", MY).as_deref(), Some("timestamp(6)"));
        assert_eq!(to(MY, "tinyint(1)", PG).as_deref(), Some("boolean"));
        assert_eq!(to(MY, "datetime", PG).as_deref(), Some("timestamp"));
        assert_eq!(to(MY, "timestamp", PG).as_deref(), Some("timestamptz"));
        assert_eq!(to(LITE, "NVARCHAR(120)", PG).as_deref(), Some("varchar(120)"));
        assert_eq!(to(PG, "int4[]", LITE).as_deref(), Some("int4[]"), "SQLite takes any name");
        assert_eq!(to(MY, "int unsigned", PG), None);
        assert_eq!(to(PG, "int4[]", MY), None);
        assert_eq!(to(MY, "enum('a','b')", PG), None);
        assert_eq!(to(PG, "money", PG).as_deref(), Some("money"), "the same engine keeps it");
    }

    /// An engine's own names are its dialect's: another engine's
    /// reading of them is the standard's, or none.
    #[test]
    fn each_engine_reads_its_own_type_names() {
        assert!(same_type(PG, "int8", LITE, "UNSIGNED BIG INT"));
        assert!(same_type(MY, "real", PG, "float8"), "MySQL's real is a double");
        assert!(same_type(PG, "real", MY, "float"));
        assert!(same_type(PG, "bpchar(3)", MY, "char(3)"));
        assert_eq!(translate_type(MY, "int8", PG), None, "not MySQL's");
        assert_eq!(translate_type(PG, "datetime", MY), None, "not PostgreSQL's");
        assert_eq!(translate_type(LITE, "DATETIME", PG).as_deref(), Some("timestamp"));
    }
}

/// Each folder's `engine.toml` names its engine as its `Backend` does
/// (`label`, which `scripts/build.sh` shows), so the two can't drift.
#[test]
fn each_manifest_names_its_engine_as_its_backend_does() {
    let db = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/db");
    let mut seen = 0;
    for entry in std::fs::read_dir(db).unwrap().flatten() {
        let Ok(text) = std::fs::read_to_string(entry.path().join("engine.toml")) else { continue };
        let field = |key: &str| {
            text.lines().find_map(|l| {
                let (k, v) = l.split('#').next()?.split_once('=')?;
                (k.trim() == key).then(|| v.trim().trim_matches('"').to_string())
            })
        };
        let name = field("name").unwrap();
        let engine = Engine::ALL.into_iter().find(|e| format!("{e:?}") == name).unwrap();
        assert_eq!(field("label").as_deref(), Some(engine.backend().label()), "{name}");
        seen += 1;
    }
    assert_eq!(seen, Engine::ALL.len());
}

/// The connection pane says how many connections are in use and how many
/// this user may have: never what's kept back for superusers or
/// administrators.
#[tokio::test]
async fn connections_in_use_and_the_user_s_limit() {
    for engine in Engine::BUILT {
        let Some(db) = live_db(engine).await else { continue };
        let info = db.session_info().await;
        let connections = info.iter().find(|(k, _)| k == "Connections").map(|(_, v)| v.clone());
        let said = connections.unwrap_or_else(|| panic!("{engine:?}: {info:?}"));
        assert!(said.contains(" in use, up to "), "{engine:?}: {said}");
        let lower = said.to_lowercase();
        assert!(
            !lower.contains("reserved") && !lower.contains("superuser") && !lower.contains("admin"),
            "{engine:?}: {said}"
        );
        db.close().await;
    }
}

/// A schema changed from another connection (another tool, a migration)
/// while the session is open: the session sees it without reconnecting.
/// The editor's SELECT of a new column and a new table works; an empty
/// result's columns (from a prepared statement, which the driver caches)
/// are the new ones; the catalog loaded again has them; the server's
/// syntax check takes them.
#[tokio::test]
async fn a_schema_changed_elsewhere_is_seen() {
    for engine in Engine::BUILT {
        let Some((db, params)) = own_live_db(engine, "podelis_elsewhere").await else { continue };
        for drop in ["DROP TABLE IF EXISTS el_t", "DROP TABLE IF EXISTS el_new"] {
            db.run(drop, 1).await.unwrap();
        }
        db.run("CREATE TABLE el_t (id INTEGER)", 1).await.unwrap();
        // Seen once, so whatever is kept of it (a prepared statement, the
        // catalog) is the old shape.
        assert_eq!(db.run("SELECT * FROM el_t WHERE 1 = 0", 1).await.unwrap().columns, ["id"], "{engine:?}");
        assert!(db.catalog(false).await.unwrap().iter().any(|(t, _)| t.name == "el_t"), "{engine:?}");

        // Elsewhere: another connection to the same database.
        let other = Database::connect(params.clone()).await.unwrap();
        other.run("ALTER TABLE el_t ADD COLUMN note VARCHAR(20)", 1).await.unwrap();
        other.run("CREATE TABLE el_new (id INTEGER)", 1).await.unwrap();
        other.run("INSERT INTO el_t (id, note) VALUES (1, 'x')", 1).await.unwrap();
        other.close().await;

        let o = db.run("SELECT id, note FROM el_t", DEFAULT_ROW_LIMIT).await.unwrap();
        assert_eq!(cells(&o), vec![vec![Some("1"), Some("x")]], "{engine:?}: the new column");
        assert!(db.run("SELECT * FROM el_new", DEFAULT_ROW_LIMIT).await.is_ok(), "{engine:?}: the new table");
        let empty = db.run("SELECT * FROM el_t WHERE 1 = 0", 1).await.unwrap();
        assert_eq!(empty.columns, ["id", "note"], "{engine:?}: an empty result's columns, not the cached ones");
        let catalog = db.catalog(false).await.unwrap();
        let (_, columns) = catalog.iter().find(|(t, _)| t.name == "el_t").unwrap();
        assert_eq!(columns.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["id", "note"], "{engine:?}");
        assert!(catalog.iter().any(|(t, _)| t.name == "el_new"), "{engine:?}: the new table listed");
        assert_eq!(db.check_statement("SELECT note FROM el_t").await.unwrap(), CheckOutcome::Ok, "{engine:?}");
        for drop in ["DROP TABLE el_t", "DROP TABLE el_new"] {
            db.run(drop, 1).await.unwrap();
        }
        db.close().await;
    }
}

/// Every SQL engine's load reads without an error (a query against a view
/// this server lacks would say "not readable").
#[tokio::test]
async fn live_server_load() {
    for engine in [Engine::Postgres, Engine::MySql] {
        let Some(db) = live_db(engine).await else { continue };
        let load = db.server_load().await;
        assert!(!load.is_empty(), "{engine:?}");
        for (what, value) in &load {
            assert!(!value.starts_with("not readable"), "{engine:?} {what}: {value}");
        }
    }
}

/// A Unix socket at `path` passing each connection on to `to` (TCP): a
/// server's socket, for a server in a container.
fn socket_relay(path: &std::path::Path, to: (String, u16)) {
    let listener = tokio::net::UnixListener::bind(path).unwrap();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let to = to.clone();
            tokio::spawn(async move {
                if let Ok(mut tcp) = tokio::net::TcpStream::connect(to).await {
                    let _ = tokio::io::copy_bidirectional(&mut socket, &mut tcp).await;
                }
            });
        }
    });
}

/// A host starting with `/` is a Unix socket: PostgreSQL's a folder
/// holding `.s.PGSQL.<port>`, MySQL's the socket file. It logs in, runs,
/// and the connection test checks the socket (not DNS); a folder with no
/// socket is said, without the libraries' words.
#[tokio::test]
async fn live_a_unix_socket() {
    use std::os::unix::fs::PermissionsExt;
    // Where the engine's socket is, for a folder: PostgreSQL's is in it.
    let at = |engine: Engine, folder: &std::path::Path| {
        if engine == Engine::Postgres {
            folder.to_string_lossy().into_owned()
        } else {
            folder.join("mysql.sock").to_string_lossy().into_owned()
        }
    };
    for engine in [Engine::Postgres, Engine::MySql] {
        let Some((_, mut params)) = own_live_db(engine, "podelis_socket").await else { continue };
        let dir = tempfile::Builder::new().prefix("pdls").tempdir_in("/tmp").unwrap();
        let host = at(engine, dir.path());
        let socket = engine.backend().socket_file(&host, params.port);
        socket_relay(std::path::Path::new(&socket), (params.host.clone(), params.port));
        params.host = host;
        params.ssl_mode = SslMode::Disable;
        let db = Database::connect(params.clone()).await.unwrap_or_else(|e| panic!("{engine:?}: {e:#}"));
        assert_eq!(cells(&db.run("SELECT 1", 1).await.unwrap()), vec![vec![Some("1")]], "{engine:?}");
        if engine == Engine::Postgres {
            // The socket file itself given (its folder and port taken).
            let file = ConnectParams { host: socket.clone(), port: 1, ..params.clone() };
            let by_file = Database::connect(file).await.unwrap_or_else(|e| panic!("the socket file: {e:#}"));
            assert_eq!(cells(&by_file.run("SELECT 1", 1).await.unwrap()), vec![vec![Some("1")]]);
            by_file.close().await;
        }
        let steps = crate::db::diagnose(params.clone()).await;
        let socket_step = steps.iter().find(|s| s.name == "Socket").unwrap_or_else(|| panic!("{steps:?}"));
        assert_eq!(socket_step.state, crate::db::StepState::Ok, "{engine:?}: {steps:?}");
        assert!(steps.iter().all(|s| s.state != crate::db::StepState::Failed), "{engine:?}: {steps:?}");
        // The socket gone (the server stopped): checked before the session
        // reopens, and said in words.
        std::fs::remove_file(&socket).unwrap();
        let err = format!("{:#}", db.check_reach().await.expect_err("no socket any more"));
        assert!(err.contains("no socket there") && err.contains(&socket), "{engine:?}: {err}");
        db.close().await;

        // No socket in the folder: said, naming the socket looked for.
        let empty = tempfile::Builder::new().prefix("pdls").tempdir_in("/tmp").unwrap();
        params.host = at(engine, empty.path());
        let expected = engine.backend().socket_file(&params.host, params.port);
        let t = std::time::Instant::now();
        let err = Database::connect(params.clone()).await.err().expect("no socket there");
        assert!(t.elapsed() < Duration::from_secs(3), "{engine:?} missing: said at once, not retried");
        let said = format!("{err:#}");
        says_no_library_words(&said);
        assert!(said.contains("no socket there") && said.contains(&expected), "{engine:?}: {said}");
        assert!(crate::db::is_unreachable(&err), "{engine:?}");
        // The connection test says the same, and stops there.
        let steps = crate::db::diagnose(params.clone()).await;
        let last = steps.last().unwrap();
        assert!(last.name == "Socket" && last.detail.contains("no socket there"), "{engine:?}: {steps:?}");

        // A socket file left by a server that stopped: nothing answers.
        drop(std::os::unix::net::UnixListener::bind(&expected).unwrap());
        let t = std::time::Instant::now();
        let err = format!("{:#}", Database::connect(params.clone()).await.err().expect("nothing answers"));
        assert!(t.elapsed() < Duration::from_secs(3), "{engine:?} stale: said at once, not retried");
        assert!(err.contains("the server isn't running"), "{engine:?}: {err}");
        std::fs::remove_file(&expected).unwrap();

        // The socket file given, not there (a server that's stopped).
        if engine == Engine::Postgres {
            let file = ConnectParams { host: expected.clone(), ..params.clone() };
            let err = format!("{:#}", Database::connect(file).await.err().expect("no socket"));
            assert!(err.contains("no socket there") && err.contains(&expected), "{err}");
        }

        // A socket this user may not open: said so, not as a server away
        // (root may open any: not tried then).
        let _listening = std::os::unix::net::UnixListener::bind(&expected).unwrap();
        std::fs::set_permissions(&expected, std::fs::Permissions::from_mode(0o000)).unwrap();
        let as_root = std::os::unix::net::UnixStream::connect(&expected).is_ok();
        let t = std::time::Instant::now();
        let err = if as_root { None } else { Database::connect(params.clone()).await.err() };
        if let Some(err) = err {
            assert!(t.elapsed() < Duration::from_secs(3), "{engine:?} denied: said at once, not retried");
            assert!(format!("{err:#}").contains("not allowed to open"), "{engine:?}: {err:#}");
            assert!(!crate::db::is_unreachable(&err), "{engine:?}: not a server away");
        }

        // A folder that can't be looked in (not as root, who may).
        let locked = empty.path().join("locked");
        std::fs::create_dir(&locked).unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read_dir(&locked).is_err() {
            let inside = ConnectParams { host: at(engine, &locked.join("in")), ..params.clone() };
            let err = Database::connect(inside).await.err().expect("not allowed");
            assert!(format!("{err:#}").contains("not allowed to look in"), "{engine:?}: {err:#}");
            assert!(!crate::db::is_unreachable(&err), "{engine:?}");
        }
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).unwrap();
        if engine == Engine::Postgres {
            // A file of another name given: PostgreSQL wants the folder.
            let file = empty.path().join("pg.sock");
            std::fs::write(&file, "").unwrap();
            let named = ConnectParams { host: file.to_string_lossy().into_owned(), ..params.clone() };
            let err = format!("{:#}", Database::connect(named).await.err().expect("a file"));
            assert!(err.contains("is a file, not a folder: PostgreSQL's socket is given as its folder"), "{err}");
        }

        // A folder that isn't there.
        params.host = at(engine, &empty.path().join("no-such-folder"));
        let t = std::time::Instant::now();
        let err = format!("{:#}", Database::connect(params).await.err().expect("no folder"));
        assert!(t.elapsed() < Duration::from_secs(3), "{engine:?} folder: said at once, not retried");
        assert!(err.contains("there's no folder"), "{engine:?}: {err}");
    }
}

/// A socket's error by its kind: only a server that isn't there is taken
/// for one that's away (retried); a server too busy, a reset, a file where
/// a folder was wanted aren't.
#[test]
fn a_sockets_trouble_is_said_by_its_kind() {
    use std::io::{Error, ErrorKind as K};
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("mysql.sock").to_string_lossy().into_owned();
    let said = |kind| crate::db::socket_trouble(&target, None, &Error::from(kind));
    for (kind, words, away) in [
        (K::NotFound, "no socket there", true),
        (K::ConnectionRefused, "the server isn't running", true),
        (K::PermissionDenied, "not allowed to open", false),
        (K::WouldBlock, "too busy", false),
        (K::ConnectionReset, "couldn't connect over", false),
    ] {
        let e = said(kind);
        assert!(format!("{e:#}").contains(words), "{kind:?}: {e:#}");
        assert_eq!(crate::db::is_unreachable(&e), away, "{kind:?}");
    }
    // A file where a folder was wanted, as the engine says its socket's given.
    let file = dir.path().join("pg.sock");
    std::fs::write(&file, "").unwrap();
    let inside = file.join(".s.PGSQL.5432").to_string_lossy().into_owned();
    let e = crate::db::socket_trouble(&inside, Some("given so"), &Error::from(K::NotADirectory));
    assert!(format!("{e:#}").contains("is a file, not a folder: given so"), "{e:#}");
    assert!(!crate::db::is_unreachable(&e));
    // No folder: the first missing one from the top.
    let deep = dir.path().join("a/b/mysql.sock").to_string_lossy().into_owned();
    let e = crate::db::socket_trouble(&deep, None, &Error::from(K::NotFound));
    assert!(format!("{e:#}").contains(&format!("there's no folder {}", dir.path().join("a").display())), "{e:#}");
}

/// MongoDB's Unix socket is its driver's to reach: not looked up as a
/// host name first.
#[cfg(feature = "mongodb")]
#[tokio::test]
async fn a_mongodb_socket_isnt_looked_up_as_a_host() {
    crate::db::mongodb::connect::check_before_connect("/tmp/mongodb-27017.sock", 27017).await.unwrap();
}

/// A connection with no password takes the password command's output,
/// and logs in with it; one that prints the wrong one is refused as a
/// wrong password, not as a broken command.
#[tokio::test]
async fn live_a_password_command_logs_in() {
    for engine in [Engine::Postgres, Engine::MySql] {
        let Some(mut params) = live_params(engine) else { continue };
        let password = std::mem::take(&mut params.password);
        params.password_command = vec!["printf".into(), "%s".into(), password];
        let (params, from) = params.resolve_password().await.unwrap();
        assert_eq!(from, crate::db::PasswordSource::Command("printf".into()), "{engine:?}");
        let db = Database::connect(params.clone()).await.unwrap_or_else(|e| panic!("{engine:?}: {e:#}"));
        assert_eq!(cells(&db.run("SELECT 1", 1).await.unwrap()), vec![vec![Some("1")]], "{engine:?}");
        db.close().await;

        let mut wrong = ConnectParams { password: String::new(), ..params };
        wrong.password_command = vec!["printf".into(), "not-the-password".into()];
        let err = Database::connect(wrong.with_password().await.unwrap()).await.err().expect("refused");
        assert!(crate::db::is_auth_failure(&format!("{err:#}")), "{engine:?}: {err:#}");
    }
}

/// Set in a child run of `live_password_files_log_in`: the engine whose
/// password file its environment points at.
const PASSWORD_FILES_CHILD: &str = "PODELIS_TEST_PASSWORD_FILES_CHILD";

/// A connection with no password takes it from the engine's own file,
/// `~/.pgpass` (`PGPASSFILE`) or `~/.my.cnf`, and logs in. Each runs in a
/// child run of this test, with the file in its environment (this
/// process's can't be changed: no `unsafe`).
#[tokio::test]
async fn live_password_files_log_in() {
    if let Ok(engine) = std::env::var(PASSWORD_FILES_CHILD) {
        let engine = if engine == "postgres" { Engine::Postgres } else { Engine::MySql };
        let mut params = live_params(engine).expect("the parent's server");
        params.password.clear();
        let (params, from) = params.resolve_password().await.unwrap();
        let crate::db::PasswordSource::Found(from) = from else { panic!("{engine:?}: {from:?}") };
        assert!(from.contains(if engine == Engine::Postgres { "pgpass" } else { ".my.cnf" }), "{from}");
        let db = Database::connect(params).await.unwrap_or_else(|e| panic!("{engine:?}: {e:#}"));
        assert_eq!(cells(&db.run("SELECT 1", 1).await.unwrap()), vec![vec![Some("1")]], "{engine:?}");
        return;
    }
    for (engine, name) in [(Engine::Postgres, "postgres"), (Engine::MySql, "mysql")] {
        let Some(params) = live_params(engine) else { continue };
        let home = tempfile::tempdir().unwrap();
        let mut child = std::process::Command::new(std::env::current_exe().unwrap());
        child
            .args(["--exact", "db::tests::live_password_files_log_in", "--nocapture", "--test-threads=1"])
            .env(PASSWORD_FILES_CHILD, name)
            .env_remove("PGPASSWORD")
            .env_remove("MYSQL_PWD");
        if engine == Engine::Postgres {
            use std::os::unix::fs::PermissionsExt;
            let file = home.path().join("pgpass");
            // `:` and `\` escaped, as libpq reads them.
            let field = |f: &str| f.replace('\\', "\\\\").replace(':', "\\:");
            let line = format!(
                "{}:{}:*:{}:{}\n",
                field(&params.host),
                params.port,
                field(&params.user),
                field(&params.password)
            );
            std::fs::write(&file, line).unwrap();
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
            child.env("PGPASSFILE", &file);
        } else {
            let file = home.path().join(".my.cnf");
            // Quoted, `\` and `"` escaped, as the option file reads them.
            let quoted = |v: &str| format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\""));
            let text = format!(
                "[client]\nhost={}\nuser={}\npassword={}\n",
                params.host,
                quoted(&params.user),
                quoted(&params.password)
            );
            std::fs::write(&file, text).unwrap();
            child.env("HOME", home.path());
        }
        let out = child.output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success() && said.contains("1 passed"),
            "{engine:?}: {said}{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

/// A session's blockers, once `db.activity()` lists it waiting (5 s at most).
async fn blockers_of(db: &Database, waiting: SessionId) -> Vec<SessionId> {
    for _ in 0..50 {
        let sessions = db.activity().await.unwrap();
        if let Some(a) = sessions.iter().find(|a| a.id == waiting && !a.blocked_by.is_empty()) {
            return a.blocked_by.clone();
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    Vec::new()
}

/// A session waiting for a row another one's transaction changed is listed
/// with that one as its blocker; so is an `ALTER TABLE` waiting for a
/// transaction that read the table (MySQL: where `performance_schema` keeps
/// metadata locks, 8 on).
#[tokio::test]
async fn live_lock_waits_name_the_blocker() {
    for engine in [Engine::Postgres, Engine::MySql] {
        let Some((db, params)) = own_live_db(engine, "podelis_lock_waits").await else { continue };
        db.run("DROP TABLE IF EXISTS lock_t; CREATE TABLE lock_t (id int PRIMARY KEY, v int); INSERT INTO lock_t VALUES (1, 0)", 1)
            .await
            .unwrap();
        let holder = Database::connect(params.clone()).await.unwrap();
        let waiter = Database::connect(params.clone()).await.unwrap();
        holder.run("BEGIN", 1).await.unwrap();
        holder.run("UPDATE lock_t SET v = 1 WHERE id = 1", 1).await.unwrap();
        let w = waiter.clone();
        let update = tokio::spawn(async move { w.run("UPDATE lock_t SET v = 2 WHERE id = 1", 1).await });
        assert_eq!(blockers_of(&db, waiter.session_id()).await, [holder.session_id()], "{engine:?}: a row");
        holder.run("ROLLBACK", 1).await.unwrap();
        tokio::time::timeout(Duration::from_secs(5), update).await.expect("goes on").unwrap().unwrap();

        let mdl = engine == Engine::Postgres || (!db.version().contains("MariaDB") && !db.version().starts_with("5."));
        if mdl {
            holder.run("BEGIN", 1).await.unwrap();
            holder.run("SELECT * FROM lock_t", 1).await.unwrap();
            let w = waiter.clone();
            let alter = tokio::spawn(async move { w.run("ALTER TABLE lock_t ADD COLUMN w int", 1).await });
            assert_eq!(blockers_of(&db, waiter.session_id()).await, [holder.session_id()], "{engine:?}: a table");
            holder.run("ROLLBACK", 1).await.unwrap();
            tokio::time::timeout(Duration::from_secs(5), alter).await.expect("goes on").unwrap().unwrap();
        }
        db.run("DROP TABLE lock_t", 1).await.unwrap();
    }
}

/// The user's own prepared statement, its parameters bound by the server
/// (`EXECUTE`), runs as written, and is remembered as the session's: a
/// reconnect says it's gone.
#[tokio::test]
async fn live_the_users_prepared_statements_run() {
    for engine in [Engine::Postgres, Engine::MySql] {
        let Some(db) = live_db(engine).await else { continue };
        let script = if engine == Engine::MySql {
            "PREPARE podelis_q FROM 'SELECT ? + 1 AS n'; SET @a = 41; EXECUTE podelis_q USING @a"
        } else {
            "PREPARE podelis_q(int) AS SELECT $1 + 1 AS n; EXECUTE podelis_q(41)"
        };
        let got = db.run(script, 10).await.unwrap();
        assert_eq!(got.rows[0][0].as_deref(), Some("42"), "{engine:?}");
        assert!(db.remembered().contains(&"prepared statements".to_string()), "{engine:?}: {:?}", db.remembered());
        // Run again on its own, it's still there.
        let again = if engine == Engine::MySql { "EXECUTE podelis_q USING @a" } else { "EXECUTE podelis_q(1)" };
        let want = if engine == Engine::MySql { "42" } else { "2" };
        assert_eq!(db.run(again, 10).await.unwrap().rows[0][0].as_deref(), Some(want), "{engine:?}");
        if engine == Engine::Postgres {
            db.run("DEALLOCATE ALL", 1).await.unwrap();
            assert!(!db.remembered().contains(&"prepared statements".to_string()));
        }
    }
}

/// Values far past a packet (MySQL's 16 MB ones, joined) or toasted come
/// whole, text and bytes, run and streamed alike: a cell isn't cut (what a
/// window shows of one is the app's).
#[tokio::test]
async fn live_huge_values_come_whole() {
    for engine in [Engine::Postgres, Engine::MySql] {
        let Some(mut db) = live_db(engine).await else { continue };
        let mysql = engine == Engine::MySql;
        let len: usize = 20 << 20;
        // MySQL makes no longer value than its max_allowed_packet (4 MB on
        // 5.7, 16 MB on MariaDB, 64 MB on 8.4): raised for the test where
        // it's less (a new session takes it), and put back after.
        let mut put_back = None;
        if mysql {
            let most: usize = db.run("SELECT @@GLOBAL.max_allowed_packet", 1).await.unwrap().rows[0][0]
                .clone()
                .unwrap()
                .parse()
                .unwrap();
            if most < 2 * len {
                db.run(&format!("SET GLOBAL max_allowed_packet = {}", 2 * len), 1)
                    .await
                    .expect("a test server whose packets can be made large enough: past 16 MB is what's tested");
                put_back = Some(most);
                db.close().await;
                db = live_db(engine).await.expect("connect again");
            }
        }
        let (text, bytes) = if mysql {
            (format!("SELECT REPEAT('x', {len}) AS t"), "SELECT UNHEX(REPEAT('ab', 1 << 20)) AS b")
        } else {
            (format!("SELECT repeat('x', {len}) AS t"), "SELECT decode(repeat('ab', 1 << 20), 'hex') AS b")
        };
        let got = db.run(&text, 10).await.unwrap();
        assert_eq!(got.rows[0][0].as_ref().map(String::len), Some(len), "{engine:?}");
        let (got, _) = db.run_streaming(&text, 10).await.unwrap();
        assert_eq!(got.rows[0][0].as_ref().map(String::len), Some(len), "{engine:?} streamed");
        // A megabyte of bytes, as hex: twice as long, and a prefix.
        let got = db.run(bytes, 10).await.unwrap();
        let hex = got.rows[0][0].clone().unwrap();
        assert!(hex.len() >= 2 << 20 && hex.len() <= (2 << 20) + 2, "{engine:?}: {}", hex.len());
        assert!(hex.to_ascii_lowercase().ends_with("abab"), "{engine:?}: {}", &hex[..10]);
        // Two such rows, the stream let go after the first: the rest is
        // skipped, and the session goes on.
        let two = format!("{text} UNION ALL {}", text.replace("'x'", "'y'"));
        let (got, stream) = db.run_streaming(&two, 1).await.unwrap();
        assert_eq!(got.rows.len(), 1, "{engine:?}");
        drop(stream);
        assert_eq!(db.run("SELECT 1", 1).await.unwrap().rows[0][0].as_deref(), Some("1"), "{engine:?}");
        if let Some(most) = put_back {
            db.run(&format!("SET GLOBAL max_allowed_packet = {most}"), 1).await.unwrap();
        }
    }
}

/// The statements that took longest are read where the server keeps them
/// (MySQL's `performance_schema`, on by default; `pg_stat_statements`
/// preloaded and installed), with a statement just run among them; where
/// it doesn't, why not is said.
#[tokio::test]
async fn live_slow_statements() {
    for engine in [Engine::Postgres, Engine::MySql] {
        let Some((db, _)) = own_live_db(engine, "podelis_slow_statements").await else { continue };
        let (keeps, sleep) = if engine == Engine::Postgres {
            (
                "SELECT current_setting('shared_preload_libraries') LIKE '%pg_stat_statements%'",
                "SELECT pg_sleep(1.5) AS podelis_slow_marker",
            )
        } else {
            ("SELECT @@performance_schema = 1", "SELECT SLEEP(1.5) AS podelis_slow_marker")
        };
        let mut keeps = matches!(db.run(keeps, 1).await.unwrap().rows[0][0].as_deref(), Some("t" | "true" | "1"));
        if keeps && engine == Engine::Postgres {
            // A user who may not install it: said as not installed.
            keeps = db.run("CREATE EXTENSION IF NOT EXISTS pg_stat_statements", 1).await.is_ok();
        }
        db.run(sleep, 1).await.unwrap();
        match db.slow_statements().await {
            Ok(listed) => {
                let listed = listed.expect("a server keeps them");
                assert!(listed.windows(2).all(|p| p[0].total_ms >= p[1].total_ms), "longest first");
                match listed.iter().find(|s| s.query.contains("podelis_slow_marker")) {
                    Some(it) => {
                        assert!(it.calls >= 1 && it.total_ms >= 1400.0 && it.mean_ms > 0.0, "{engine:?}: {it:?}");
                    }
                    // Other tests' longer statements on a shared server
                    // can leave it out of the longest, and only so.
                    None => assert!(
                        listed.len() == crate::db::activity::SLOW_STATEMENTS as usize
                            && listed.last().is_some_and(|s| s.total_ms >= 1400.0),
                        "{engine:?}: {listed:?}"
                    ),
                }
            }
            Err(e) => {
                let e = e.to_string();
                assert!(!keeps, "{engine:?}: {e}");
                // Ours, or the server's: installed but not preloaded, or
                // not readable by this user.
                let why = [
                    "pg_stat_statements isn't installed",
                    "performance_schema is off",
                    "shared_preload_libraries",
                    "permission denied",
                ];
                assert!(why.iter().any(|w| e.contains(w)), "{engine:?}: {e}");
            }
        }
    }
    for engine in Engine::BUILT {
        if !engine.capabilities().activity {
            let Some((db, _)) = own_live_db(engine, "podelis_slow_statements").await else { continue };
            assert!(db.slow_statements().await.unwrap().is_none(), "{engine:?}");
        }
    }
}

/// Words the user mustn't see: the libraries' own (rustls', sqlx's, the
/// operating system's resolver's).
fn says_no_library_words(message: &str) {
    for word in [
        "UnknownIssuer",
        "peer certificate",
        "sqlx",
        "SSLRequest",
        "0x",
        "expected to read",
        "pool timed out",
        "nodename",
        "lookup address",
        "error returned from database",
        "error communicating with database",
        "attempting to establish",
    ] {
        assert!(!message.contains(word), "{word:?} in {message:?}");
    }
}

/// Something that isn't the database listens on the port (a web server):
/// each engine says so in a user's words, not its driver's.
#[tokio::test]
async fn another_protocol_on_the_port_is_said_in_plain_words() {
    use tokio::io::AsyncWriteExt as _;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = listener.accept().await {
            let _ = s.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n").await;
        }
    });
    for engine in Engine::BUILT.into_iter().filter(|e| matches!(e, Engine::Postgres | Engine::MySql)) {
        let params = ConnectParams {
            engine,
            host: "127.0.0.1".into(),
            port,
            user: "nobody".into(),
            password: "x".into(),
            database: String::new(),
            ssl_mode: SslMode::Disable,
            tls: crate::db::TlsFiles::default(),
            read_only: false,
            ssh: None,
            password_command: Vec::new(),
            for_agents: false,
        };
        let err = Database::connect(params).await.err().expect("not a database");
        let said = error_message(&err);
        says_no_library_words(&said);
        assert!(
            // (How the other end goes differs by system: reset on macOS,
            // closed on Linux.)
            ["this database's", "was cut", "closed the connection", "is it MySQL there"]
                .iter()
                .any(|w| said.contains(w)),
            "{engine:?}: {said}"
        );
    }
}

/// A certificate the test server signed itself, checked (MySQL's image
/// makes one; PostgreSQL's has TLS off): in a user's words, and not
/// "can't reach" (it answered).
#[tokio::test]
async fn a_certificate_that_isnt_trusted_is_said_in_plain_words() {
    for engine in Engine::BUILT {
        let Some(mut params) = live_params(engine) else { continue };
        params.ssl_mode = SslMode::VerifyFull;
        let err = Database::connect(params).await.err().expect("an untrusted certificate");
        let said = error_message(&err);
        says_no_library_words(&said);
        assert!(said.contains("TLS"), "{engine:?}: {said}");
        assert!(!said.contains("can't reach"), "{engine:?}: it answered: {said}");
    }
}

/// The TLS test servers (`scripts/tls-test-servers.sh`): their files'
/// folder and the engine's port, if they're up.
#[cfg(all(test, any(feature = "postgres", feature = "mysql")))]
fn tls_server(port_var: &str) -> Option<(std::path::PathBuf, u16)> {
    let dir = std::env::var("PODELIS_TEST_TLS_DIR").ok()?;
    let port = std::env::var(port_var).ok()?.parse().ok()?;
    Some((std::path::PathBuf::from(dir), port))
}

/// Every TLS mode against a server with a certificate of a test CA's for
/// `localhost` only: disable has none; require has it, and says it;
/// verify-full checks the CA and the name (`localhost` passes, 127.0.0.1
/// doesn't); verify-ca the CA only (127.0.0.1 passes); another CA is
/// refused, and said to be TLS's fault; a user who logs in only with a
/// client certificate does with it, and doesn't without.
#[cfg(all(test, any(feature = "postgres", feature = "mysql")))]
async fn live_tls(engine: Engine, port_var: &str, (admin, password): (&str, &str), cert_user: (&str, &str)) {
    let Some((dir, port)) = tls_server(port_var) else { return };
    let file = |name: &str| Some(dir.join(name).to_string_lossy().into_owned());
    let params = |host: &str, ssl_mode: SslMode, tls: crate::db::TlsFiles, (user, password): (&str, &str)| {
        ConnectParams {
            engine,
            host: host.into(),
            port,
            user: user.into(),
            password: password.into(),
            // (PostgreSQL's default is the user's own name: none such.)
            database: if engine == Engine::Postgres { "postgres".into() } else { String::new() },
            ssl_mode,
            tls,
            read_only: false,
            ssh: None,
            password_command: Vec::new(),
            for_agents: false,
        }
    };
    let ca = || crate::db::TlsFiles { ca: file("ca.crt"), ..crate::db::TlsFiles::default() };
    let connect = |p: ConnectParams| async move { Database::connect(p).await };
    let admin = (admin, password);

    let plain =
        connect(params("127.0.0.1", SslMode::Disable, crate::db::TlsFiles::default(), admin)).await.expect("disable");
    assert_eq!(plain.tls_info().await, None, "{engine:?}: disable has no TLS");
    let required =
        connect(params("127.0.0.1", SslMode::Require, crate::db::TlsFiles::default(), admin)).await.expect("require");
    let info = required.tls_info().await.unwrap_or_default();
    assert!(info.contains("TLS"), "{engine:?}: the session's TLS said: {info:?}");
    connect(params("localhost", SslMode::VerifyFull, ca(), admin)).await.expect("verify-full by its name");
    connect(params("127.0.0.1", SslMode::VerifyCa, ca(), admin)).await.expect("verify-ca without the name");
    let wrong_name = connect(params("127.0.0.1", SslMode::VerifyFull, ca(), admin)).await;
    let err = wrong_name.err().unwrap_or_else(|| panic!("{engine:?}: verify-full took a name not in the certificate"));
    assert!(crate::db::errors::tls_failure(&err).is_some(), "{engine:?}: said to be TLS's: {err:#}");
    let other = crate::db::TlsFiles { ca: file("other-ca.crt"), ..crate::db::TlsFiles::default() };
    let wrong_ca = connect(params("localhost", SslMode::VerifyCa, other, admin)).await;
    let err = wrong_ca.err().unwrap_or_else(|| panic!("{engine:?}: verify-ca took another CA's certificate"));
    assert!(crate::db::errors::tls_failure(&err).is_some(), "{engine:?}: said to be TLS's: {err:#}");
    let with_cert = crate::db::TlsFiles { cert: file("client.crt"), key: file("client.key"), ..ca() };
    connect(params("localhost", SslMode::VerifyFull, with_cert, cert_user))
        .await
        .expect("the client certificate's user");
    let without = connect(params("localhost", SslMode::VerifyFull, ca(), cert_user)).await;
    assert!(without.is_err(), "{engine:?}: the certificate's user logged in without it");
}

#[cfg(feature = "postgres")]
#[tokio::test]
async fn live_tls_postgres() {
    live_tls(Engine::Postgres, "PODELIS_TEST_TLS_PG_PORT", ("postgres", "postgres"), ("podelis_cert", "")).await;
}

#[cfg(feature = "mysql")]
#[tokio::test]
async fn live_tls_mysql() {
    live_tls(Engine::MySql, "PODELIS_TEST_TLS_MYSQL_PORT", ("root", "root"), ("podelis_cert", "certpw")).await;
}

/// A relay to `port` whose links can be cut (as a NAT or a firewall drops
/// an idle one): its own port, and the cut.
#[cfg(all(test, any(feature = "postgres", feature = "mysql")))]
async fn cuttable_relay(port: u16) -> (u16, impl Fn()) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let relay_port = listener.local_addr().unwrap().port();
    let links: std::sync::Arc<std::sync::Mutex<Vec<tokio::task::JoinHandle<()>>>> = std::sync::Arc::default();
    let kept = std::sync::Arc::clone(&links);
    tokio::spawn(async move {
        while let Ok((mut client, _)) = listener.accept().await {
            let link = tokio::spawn(async move {
                if let Ok(mut server) = tokio::net::TcpStream::connect(("127.0.0.1", port)).await {
                    let _ = tokio::io::copy_bidirectional(&mut client, &mut server).await;
                }
            });
            kept.lock().unwrap().push(link);
        }
    });
    (relay_port, move || links.lock().unwrap().drain(..).for_each(|l| l.abort()))
}

/// A TLS session whose link was cut while it idled: the check before the
/// next run finds it gone, a new TLS session opens, and the run goes on
/// there (the old one held nothing), said as a reconnect.
#[cfg(all(test, any(feature = "postgres", feature = "mysql")))]
async fn live_tls_after_idle(engine: Engine, port_var: &str, (user, password): (&str, &str)) {
    let Some((_, port)) = tls_server(port_var) else { return };
    let (relay, cut) = cuttable_relay(port).await;
    let params = ConnectParams {
        engine,
        host: "127.0.0.1".into(),
        port: relay,
        user: user.into(),
        password: password.into(),
        database: if engine == Engine::Postgres { "postgres".into() } else { String::new() },
        ssl_mode: SslMode::Require,
        tls: crate::db::TlsFiles::default(),
        read_only: false,
        ssh: None,
        password_command: Vec::new(),
        for_agents: false,
    };
    let db = Database::connect(params).await.expect("connect through the relay");
    db.run("SELECT 1", 1).await.unwrap();
    cut();
    tokio::time::sleep(Duration::from_millis(200)).await;
    // As the app does before a run: the session asked first.
    db.answers_within(Duration::from_secs(3)).await.expect("a new session in its place");
    let after = db.run("SELECT 2", 1).await.unwrap_or_else(|e| panic!("{engine:?}: on the new session: {e:#}"));
    assert_eq!(cells(&after), vec![vec![Some("2")]]);
    assert!(db.tls_info().await.unwrap_or_default().contains("TLS"), "{engine:?}: TLS again");
    assert_eq!(db.health().borrow().reconnects, 1, "{engine:?}: said as a reconnect");
}

#[cfg(feature = "postgres")]
#[tokio::test]
async fn live_tls_after_idle_postgres() {
    live_tls_after_idle(Engine::Postgres, "PODELIS_TEST_TLS_PG_PORT", ("postgres", "postgres")).await;
}

#[cfg(feature = "mysql")]
#[tokio::test]
async fn live_tls_after_idle_mysql() {
    live_tls_after_idle(Engine::MySql, "PODELIS_TEST_TLS_MYSQL_PORT", ("root", "root")).await;
}

/// Two sessions each waiting for the other's row: the server refuses one
/// (a deadlock), and what Podėlis says of it says so; the other goes on.
/// PostgreSQL leaves the refused one's transaction failed (a ROLLBACK
/// ends it); MySQL has rolled it back. A session waiting for a row longer
/// than its limit (`lock_timeout`) is told the wait timed out.
#[cfg(all(test, any(feature = "postgres", feature = "mysql")))]
async fn live_deadlock_and_lock_wait(engine: Engine, lock_limit: &str) {
    let Some((a, params)) = own_live_db(engine, "podelis_locks").await else { return };
    let b = Database::connect(params).await.expect("a second session");
    let said = |r: Result<QueryOutcome>| r.map(|_| ()).map_err(|e| crate::db::error_message(&e));
    a.run(
        "DROP TABLE IF EXISTS dl; CREATE TABLE dl (id INT PRIMARY KEY, n INT); INSERT INTO dl VALUES (1, 0), (2, 0)",
        1,
    )
    .await
    .unwrap();
    a.run("BEGIN; UPDATE dl SET n = 1 WHERE id = 1", 1).await.unwrap();
    b.run("BEGIN; UPDATE dl SET n = 1 WHERE id = 2", 1).await.unwrap();
    // a waits for b's row; b then for a's: a deadlock, one of them refused.
    let waiting = {
        let a = a.clone();
        tokio::spawn(async move { a.run("UPDATE dl SET n = 2 WHERE id = 2", 1).await })
    };
    tokio::time::sleep(Duration::from_millis(500)).await;
    let from_b = said(b.run("UPDATE dl SET n = 2 WHERE id = 1", 1).await);
    let from_a = said(waiting.await.unwrap());
    let refused: Vec<&String> = [&from_a, &from_b].into_iter().filter_map(|r| r.as_ref().err()).collect();
    assert_eq!(refused.len(), 1, "{engine:?}: one refused: {from_a:?} {from_b:?}");
    assert!(refused[0].to_lowercase().contains("deadlock"), "{engine:?}: said to be a deadlock: {}", refused[0]);
    let victim = if from_a.is_err() { &a } else { &b };
    let after = if engine == Engine::Postgres { TxnState::Aborted } else { TxnState::Idle };
    assert_eq!(victim.transaction_state().await, Some(after), "{engine:?}: its transaction failed or ended");
    a.run("ROLLBACK", 1).await.unwrap();
    b.run("ROLLBACK", 1).await.unwrap();
    // A lock waited for longer than the session's limit.
    a.run("BEGIN; UPDATE dl SET n = 3 WHERE id = 1", 1).await.unwrap();
    b.run(lock_limit, 1).await.unwrap();
    let waited = said(b.run("BEGIN; UPDATE dl SET n = 4 WHERE id = 1", 1).await);
    let why = waited.expect_err("the wait ended by its limit").to_lowercase();
    assert!(why.contains("lock") && why.contains("timeout"), "{engine:?}: said to be the lock's wait: {why}");
    a.run("ROLLBACK", 1).await.unwrap();
    b.run("ROLLBACK", 1).await.unwrap();
    assert_eq!(cells(&b.run("SELECT n FROM dl WHERE id = 1", 1).await.unwrap()), vec![vec![Some("0")]]);
}

#[cfg(feature = "postgres")]
#[tokio::test]
async fn live_deadlock_and_lock_wait_postgres() {
    live_deadlock_and_lock_wait(Engine::Postgres, "SET lock_timeout = '500ms'").await;
}

#[cfg(feature = "mysql")]
#[tokio::test]
async fn live_deadlock_and_lock_wait_mysql() {
    live_deadlock_and_lock_wait(Engine::MySql, "SET SESSION innodb_lock_wait_timeout = 1").await;
}

/// EXPLAIN ANALYZE, as each engine writes it (PostgreSQL's JSON, MySQL's
/// tree from 8.0.18, MariaDB's ANALYZE), made a plan with what it measured.
#[cfg(all(test, any(feature = "postgres", feature = "mysql")))]
async fn live_explain_analyze(engine: Engine, measured: &[&str]) {
    let Some((db, _)) = own_live_db(engine, "podelis_analyze").await else { return };
    db.run("DROP TABLE IF EXISTS pa; CREATE TABLE pa (id INT PRIMARY KEY, n INT); INSERT INTO pa VALUES (1, 1), (2, 2), (3, 3)", 1)
        .await
        .unwrap();
    let dialect = engine.dialect().unwrap();
    let Some(sql) = dialect.explain_analyze("SELECT * FROM pa WHERE n > 1", db.version()) else {
        // A server without it (MySQL before 8.0.18) says so where it's asked.
        return;
    };
    let o = db.run(&sql, 1000).await.unwrap_or_else(|e| panic!("{engine:?} {sql}: {e:#}"));
    let plan = dialect.format_plan(&o.columns, &o.rows).unwrap_or_else(|| panic!("{engine:?}: a plan from {o:?}"));
    let text = plan.text.to_lowercase();
    assert!(measured.iter().any(|m| text.contains(m)), "{engine:?}: what it measured, in\n{}", plan.text);
}

#[cfg(feature = "postgres")]
#[tokio::test]
async fn live_explain_analyze_postgres() {
    live_explain_analyze(Engine::Postgres, &["actual"]).await;
}

#[cfg(feature = "mysql")]
#[tokio::test]
async fn live_explain_analyze_mysql() {
    live_explain_analyze(Engine::MySql, &["actual", "r_rows"]).await;
}

/// MariaDB's own plans, where the test server is MariaDB: the classic
/// `EXPLAIN` table for a plan, and `ANALYZE <statement>` for one that runs
/// it, its rows read (`r_rows`) next to the estimates, made notes of.
#[cfg(feature = "mysql")]
#[tokio::test]
async fn live_mariadb_plans_its_own_way() {
    let Some((db, _)) = own_live_db(Engine::MySql, "podelis_mariadb_plans").await else { return };
    if !crate::db::mysql::server::Server::of(db.version()).is_mariadb() {
        return;
    }
    db.run("DROP TABLE IF EXISTS pm; CREATE TABLE pm (id INT PRIMARY KEY, n INT); INSERT INTO pm VALUES (1, 1), (2, 2), (3, 3)", 1)
        .await
        .unwrap();
    let dialect = Engine::MySql.dialect().unwrap();
    let stmt = "SELECT * FROM pm WHERE n > 1";
    let table_plan = |sql: String| {
        let db = &db;
        async move {
            let o = db.run(&sql, 1000).await.unwrap_or_else(|e| panic!("{sql}: {e:#}"));
            dialect.format_plan(&o.columns, &o.rows).unwrap_or_else(|| panic!("a plan from {o:?}"))
        }
    };
    let explain = dialect.explain(stmt, db.version());
    assert_eq!(explain, format!("EXPLAIN {stmt}"));
    let plan = table_plan(explain).await;
    let lines: Vec<&str> = plan.text.lines().collect();
    assert!(
        lines[0].starts_with("id") && lines[0].contains("select_type") && !lines[0].contains("r_rows"),
        "{}",
        plan.text
    );
    assert!(lines.iter().skip(2).any(|l| l.contains("pm") && l.contains("ALL")), "{}", plan.text);

    let analyze = dialect.explain_analyze(stmt, db.version()).expect("MariaDB analyzes");
    assert_eq!(analyze, format!("ANALYZE {stmt}"));
    let plan = table_plan(analyze).await;
    let lines: Vec<&str> = plan.text.lines().collect();
    let r_rows = lines[0].find("r_rows").unwrap_or_else(|| panic!("{}", plan.text));
    // The rows it read: all three, the filter keeping two.
    assert!(lines[2][r_rows..].trim_start().starts_with('3'), "{}", plan.text);
    // A run, not a plan: the session goes on, the rows unchanged.
    assert_eq!(db.run("SELECT COUNT(*) FROM pm", 1).await.unwrap().rows[0][0].as_deref(), Some("3"));
    db.run("DROP TABLE pm", 1).await.unwrap();
}

/// What a newer server has, said for an older one, both ways on whatever
/// server this is: a statement Podėlis says this server is too old for
/// (`too_new`) is refused by it, and one it refuses as unknown syntax is
/// one Podėlis names the version for. CI's `versions` job runs it on the
/// old servers; on the newest, nothing's refused, and that's checked too.
#[cfg(all(test, any(feature = "postgres", feature = "mysql")))]
async fn live_version_limits(engine: Engine, setup: &str, samples: &[&str]) {
    let Some((db, _)) = own_live_db(engine, "podelis_versions").await else { return };
    db.run(setup, 1).await.unwrap();
    let dialect = engine.dialect().unwrap();
    let mut wrong = Vec::new();
    for sql in samples {
        let said = dialect.too_new(sql, db.version());
        match (db.run(sql, 1).await, &said) {
            (Ok(_), Some(too_new)) => {
                wrong.push(format!("{sql}: said to need {}, but {} ran it", too_new.needs, db.version()));
            }
            (Err(e), None) if crate::db::missing_feature(&e) => {
                wrong.push(format!("{sql}: refused by {} as unknown, and no version said: {e:#}", db.version()));
            }
            _ => {}
        }
    }
    assert!(wrong.is_empty(), "{engine:?} {}:\n  {}", db.version(), wrong.join("\n  "));
}

#[cfg(feature = "postgres")]
#[tokio::test]
async fn live_version_limits_postgres() {
    live_version_limits(
        Engine::Postgres,
        "DROP TABLE IF EXISTS vt; CREATE TABLE vt (id int); INSERT INTO vt VALUES (1), (1), (2)",
        &[
            "MERGE INTO vt USING (SELECT 3 AS id) s ON vt.id = s.id WHEN NOT MATCHED THEN INSERT VALUES (s.id)",
            "SELECT * FROM JSON_TABLE('[1]', '$[*]' COLUMNS (x int PATH '$'))",
            "SELECT JSON_VALUE('{\"a\": 1}', '$.a')",
            "SELECT '1' IS JSON",
            "SELECT ANY_VALUE(id) FROM vt",
            "SELECT JSON_ARRAY(1, 2)",
            "CREATE TEMPORARY TABLE nnd (a int UNIQUE NULLS NOT DISTINCT)",
            "WITH RECURSIVE r(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM r WHERE n < 3) \
             SEARCH DEPTH FIRST BY n SET o SELECT n FROM r",
            "SELECT id FROM vt ORDER BY id FETCH FIRST 1 ROWS WITH TIES",
        ],
    )
    .await;
}

#[cfg(feature = "mysql")]
#[tokio::test]
async fn live_version_limits_mysql() {
    live_version_limits(
        Engine::MySql,
        "DROP TABLE IF EXISTS vt; CREATE TABLE vt (id INT); INSERT INTO vt VALUES (1), (2)",
        &[
            "WITH x AS (SELECT 1 AS a) SELECT a FROM x",
            "SELECT id, ROW_NUMBER() OVER (ORDER BY id) FROM vt",
            "SELECT * FROM vt, LATERAL (SELECT vt.id AS j) d",
            "SELECT * FROM JSON_TABLE('[1]', '$[*]' COLUMNS (x INT PATH '$')) t",
            "VALUES ROW(1, 2)",
            "TABLE vt",
            "EXPLAIN ANALYZE SELECT * FROM vt",
            "CREATE TEMPORARY TABLE rc (a INT); ALTER TABLE rc RENAME COLUMN a TO b",
        ],
    )
    .await;
}

/// What's said of the server's version on connecting, against what's
/// supported: PostgreSQL 14 on, MySQL 8.0 on, MariaDB 10.6 on, nothing
/// said; PostgreSQL 13 and MySQL 5.7 tried, said with their version (CI's
/// `versions` job has them). A server that only speaks the protocol
/// (Aurora, `TiDB`, Redshift…) is said as such, whatever its version.
#[cfg(all(test, any(feature = "postgres", feature = "mysql")))]
async fn live_server_support(engine: Engine) {
    use crate::db::server::Support;
    let Some(db) = live_db(engine).await else { return };
    let version = db.version().to_string();
    let support = db.support();
    let note = support.note();
    // What the server is, read as the app reads it; what's supported of
    // it, written out here (what CI's versions job is said to cover).
    // `None`: one that only speaks the protocol. A version that can't be
    // read is taken to be a current one.
    let (supported, said): (Option<bool>, String) = match engine {
        #[cfg(feature = "postgres")]
        Engine::Postgres => {
            if crate::db::postgres::COMPATIBLE.iter().any(|(mark, _)| version.ends_with(mark)) {
                (None, String::new())
            } else {
                let major = crate::db::server::parse_version(&version).map_or(u32::MAX, |v| v.0);
                (Some(major >= 14), version.split_whitespace().next().unwrap_or(&version).to_string())
            }
        }
        #[cfg(feature = "mysql")]
        Engine::MySql => match crate::db::mysql::server::Server::of(&version) {
            crate::db::mysql::server::Server::MariaDb(v) => {
                (Some((v.0, v.1) >= (10, 6)), format!("{}.{}.{}", v.0, v.1, v.2))
            }
            crate::db::mysql::server::Server::MySql(v) => {
                (Some(v.0 >= 8), version.split_whitespace().next().unwrap_or(&version).to_string())
            }
            crate::db::mysql::server::Server::Compatible { .. } => (None, String::new()),
        },
        other => unreachable!("{other:?} has no live server here"),
    };
    let Some(supported) = supported else {
        assert!(matches!(support, Support::Compatible { .. }), "{engine:?} {version}: {support:?}");
        assert!(note.is_some(), "{engine:?} {version}: said");
        return;
    };
    assert_eq!(matches!(support, Support::Supported), supported, "{engine:?} {version}: {support:?}");
    assert_eq!(note.is_none(), supported, "{engine:?} {version}: said {note:?}");
    if let Some(note) = note {
        assert!(note.contains(&said), "{engine:?} {version}: its version, {said}, said: {note}");
    }
}

#[cfg(feature = "postgres")]
#[tokio::test]
async fn live_server_support_postgres() {
    live_server_support(Engine::Postgres).await;
}

#[cfg(feature = "mysql")]
#[tokio::test]
async fn live_server_support_mysql() {
    live_server_support(Engine::MySql).await;
}

/// A statement stopped by the server's own time limit (`statement_timeout`,
/// MySQL's `max_execution_time`, MariaDB's `max_statement_time`): refused
/// with the server's own words for it, and the session goes on. Bounded:
/// a limit not applied fails the test, and the query is cancelled.
#[cfg(all(test, any(feature = "postgres", feature = "mysql")))]
async fn live_statement_timeout(engine: Engine) {
    let Some(db) = live_db(engine).await else { return };
    #[cfg(feature = "mysql")]
    let mariadb = matches!(engine, Engine::MySql) && crate::db::mysql::server::Server::of(db.version()).is_mariadb();
    #[cfg(not(feature = "mysql"))]
    let mariadb = false;
    // The limit, a statement it stops, the server's words for it, unset.
    let (limit, slow, words, reset) = match engine {
        Engine::Postgres => {
            ("SET statement_timeout = '200ms'", "SELECT pg_sleep(30)", "statement timeout", "RESET statement_timeout")
        }
        _ if mariadb => (
            "SET SESSION max_statement_time = 0.2",
            "SELECT SLEEP(30)",
            "max_statement_time exceeded",
            "SET SESSION max_statement_time = 0",
        ),
        // MySQL's limit stops a SELECT's work; a SLEEP it ends with 1.
        _ => (
            "SET SESSION max_execution_time = 200",
            "SELECT COUNT(*) FROM information_schema.columns a, information_schema.columns b, \
             information_schema.columns c",
            "maximum statement execution time exceeded",
            "SET SESSION max_execution_time = 0",
        ),
    };
    db.run(limit, 1).await.unwrap();
    let Ok(ran) = tokio::time::timeout(Duration::from_secs(20), db.run(slow, 1)).await else {
        // Bounded too: a cancel that misses leaves the session busy.
        let _ = tokio::time::timeout(Duration::from_secs(5), db.cancel()).await;
        let _ = tokio::time::timeout(Duration::from_secs(5), db.run(reset, 1)).await;
        panic!("{engine:?} {}: not stopped by its time limit within 20 s", db.version());
    };
    // Unset before anything's asserted: the session goes on either way.
    db.run(reset, 1).await.unwrap();
    let err = ran.expect_err("stopped by its time limit");
    let said = crate::db::error_message(&err);
    assert!(said.contains(words), "{engine:?} {}: the server's own words, {words:?}: {said}", db.version());
    assert_eq!(cells(&db.run("SELECT 1", 1).await.unwrap()), vec![vec![Some("1")]], "the session goes on");
}

#[cfg(feature = "postgres")]
#[tokio::test]
async fn live_statement_timeout_postgres() {
    live_statement_timeout(Engine::Postgres).await;
}

#[cfg(feature = "mysql")]
#[tokio::test]
async fn live_statement_timeout_mysql() {
    live_statement_timeout(Engine::MySql).await;
}

/// A setting made inside a query (`set_config()`; MySQL's `SELECT @x :=`,
/// `INTO @y`) is the session's as `SET` makes it: remembered (said gone
/// after a reconnect), and nothing runs aside on a connection without it.
#[tokio::test]
async fn live_a_setting_made_in_a_query_is_the_sessions() {
    for engine in [Engine::Postgres, Engine::MySql] {
        if !engine.built() {
            continue;
        }
        let Some((db, _)) = own_live_db(engine, "podelis_in_calls").await else { continue };
        let explain = engine.dialect().unwrap().explain("SELECT 1", db.version());
        assert!(db.run_aside(&explain, 5).await.unwrap().is_some(), "{engine:?}: aside before");
        let (sql, kept): (&str, &[&str]) = if engine == Engine::Postgres {
            ("SELECT set_config('search_path', 'pg_catalog', false)", &["search_path"])
        } else {
            ("SELECT @x := 5; SELECT 1 INTO @y", &["@x", "@y"])
        };
        db.run(sql, 5).await.unwrap();
        assert_eq!(db.remembered(), kept, "{engine:?}");
        assert!(db.run_aside(&explain, 5).await.unwrap().is_none(), "{engine:?}: not aside now");
        if engine == Engine::Postgres {
            db.run("RESET ALL", 5).await.unwrap();
            assert!(db.run_aside(&explain, 5).await.unwrap().is_some(), "aside again once it's undone");
        }
    }
}

/// A stream dropped while its query still runs is cancelled on the server;
/// the cancelled query's error is its own, not the next statement's.
#[tokio::test]
async fn live_a_cancelled_streams_error_isnt_the_next_runs() {
    for engine in [Engine::Postgres, Engine::MySql] {
        if !engine.built() {
            continue;
        }
        let Some(db) = live_db(engine).await else { continue };
        let long = if engine == Engine::Postgres {
            // In the select list it streams (in FROM it's all made first).
            "SELECT generate_series(1, 100000000)"
        } else {
            "SELECT a.COLUMN_NAME FROM information_schema.COLUMNS a CROSS JOIN information_schema.COLUMNS b"
        };
        let (_, stream) = db.run_streaming(long, 10).await.unwrap();
        assert!(stream.is_some(), "{engine:?}: more rows to come");
        drop(stream);
        let after = db.run("SELECT 5", 1).await.map_err(|e| format!("{e:#}"));
        let after = after.map(|o| o.rows.concat());
        assert_eq!(after, Ok(vec![Some("5".to_string())]), "{engine:?}");
        db.close().await;
    }
}
