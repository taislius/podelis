//! MySQL's own `Database` tests (the shared ones and their helpers
//! are `db::tests`); live ones run with the `PODELIS_TEST_*` server set.

use crate::db::tests::*;
use crate::db::*;

/// Its test server: `PODELIS_TEST_MYSQL_PORT` (and `_HOST`, `_USER`…).
pub(in crate::db) fn live_params() -> Option<ConnectParams> {
    server_params(Engine::MySql, "PODELIS_TEST_MYSQL", "root")
}

/// A database `name` of the test's own on the test server: tests run at
/// once, and `live_mysql` drops `podelis_test` when it's done.
pub(in crate::db) async fn own_live_db(name: &str) -> Option<(Database, ConnectParams)> {
    let mut params = live_params()?;
    let server = Database::connect(params.clone()).await.expect("connect");
    // Fresh each time: a run before (one that failed) may have left it.
    // In utf8mb4, as 8's default: 5.7's is latin1, which can't hold `ą`.
    server
        .run(&format!("DROP DATABASE IF EXISTS {name}; CREATE DATABASE {name} CHARACTER SET utf8mb4"), 1)
        .await
        .expect("create the test's database");
    server.close().await;
    params.database = name.to_string();
    Some((Database::connect(params.clone()).await.expect("connect"), params))
}

pub static TEST_SQL: TestSql = TestSql {
    sleep: Some("SELECT SLEEP({s})"),
    // Cross joins, not a recursive CTE: MariaDB has no
    // cte_max_recursion_depth, MySQL 5.7 no CTEs.
    count_to_2500: "SELECT a.d * 1000 + b.d * 100 + c.d * 10 + e.d + 1 AS g \
        FROM (SELECT 0 d UNION ALL SELECT 1 UNION ALL SELECT 2 UNION ALL SELECT 3 UNION ALL SELECT 4 \
              UNION ALL SELECT 5 UNION ALL SELECT 6 UNION ALL SELECT 7 UNION ALL SELECT 8 UNION ALL SELECT 9) a, \
             (SELECT 0 d UNION ALL SELECT 1 UNION ALL SELECT 2 UNION ALL SELECT 3 UNION ALL SELECT 4 \
              UNION ALL SELECT 5 UNION ALL SELECT 6 UNION ALL SELECT 7 UNION ALL SELECT 8 UNION ALL SELECT 9) b, \
             (SELECT 0 d UNION ALL SELECT 1 UNION ALL SELECT 2 UNION ALL SELECT 3 UNION ALL SELECT 4 \
              UNION ALL SELECT 5 UNION ALL SELECT 6 UNION ALL SELECT 7 UNION ALL SELECT 8 UNION ALL SELECT 9) c, \
             (SELECT 0 d UNION ALL SELECT 1 UNION ALL SELECT 2 UNION ALL SELECT 3 UNION ALL SELECT 4 \
              UNION ALL SELECT 5 UNION ALL SELECT 6 UNION ALL SELECT 7 UNION ALL SELECT 8 UNION ALL SELECT 9) e \
        WHERE a.d * 1000 + b.d * 100 + c.d * 10 + e.d < 2500 ORDER BY g",
    // The classic table before 8.0.16 and on MariaDB; the tree after.
    plan_shows: &["select_type", "-> "],
    analyzed_shows: "actual time",
    analyze: "ANALYZE TABLE {table}",
    binary: ["CREATE TEMPORARY TABLE bin_t (b blob)", "X'00FF275C'", "0x00FF275C"],
    comments: Some(&["CREATE TABLE noted (id INT PRIMARY KEY, total DECIMAL(10,2) COMMENT 'VAT included', plain INT) \
         COMMENT 'One row per checkout'"]),
    sequence: None,
    read_only_off: None,
    without_rollback: Some("CREATE TABLE agent_m (x int) ENGINE=MyISAM"),
};

#[tokio::test]
async fn live_mysql() {
    let Some(db) = live_db(Engine::MySql).await else { return };
    db.run("CREATE DATABASE IF NOT EXISTS podelis_test; USE podelis_test", DEFAULT_ROW_LIMIT).await.unwrap();
    live_common(&db).await;
    // Tables a rollback can't undo: by schema, this database's marked.
    db.run("DROP TABLE IF EXISTS unrolled; CREATE TABLE unrolled (x int) ENGINE=MyISAM", DEFAULT_ROW_LIMIT).await.unwrap();
    let sql = db.engine().dialect().and_then(crate::db::SqlDialect::tables_without_rollback).unwrap();
    let o = db.run(sql, DEFAULT_ROW_LIMIT).await.unwrap();
    assert!(cells(&o).contains(&vec![Some("podelis_test"), Some("unrolled"), Some("1")]), "{:?}", cells(&o));
    db.run("DROP TABLE unrolled", DEFAULT_ROW_LIMIT).await.unwrap();
    let o = db
        .run(
            "SELECT CAST(1.50 AS DECIMAL(5,2)) d, DATE '2024-02-29' dt, \
              X'00FF' bin, JSON_OBJECT('k', 1) j, _utf8mb4'žąsis' u",
            DEFAULT_ROW_LIMIT,
        )
        .await
        .unwrap();
    assert_eq!(
        cells(&o),
        vec![vec![Some("1.50"), Some("2024-02-29"), Some("0x00FF"), Some("{\"k\": 1}"), Some("žąsis")]]
    );
    let o = db
        .run(
            "CREATE TEMPORARY TABLE bits (b BIT(8)); INSERT INTO bits VALUES (b'101'); SELECT b FROM bits",
            DEFAULT_ROW_LIMIT,
        )
        .await
        .unwrap();
    assert_eq!(cells(&o), vec![vec![Some("5")]]);
    db.run("CREATE TABLE IF NOT EXISTS podelis_test.people (id INT NOT NULL, nick TEXT)", DEFAULT_ROW_LIMIT)
        .await
        .unwrap();
    let tables = db.tables(false).await.unwrap();
    assert!(tables.iter().any(|t| t.name == "people"));
    let cols = db.columns("podelis_test", "people").await.unwrap();
    assert_eq!(cols.iter().map(|c| (c.name.as_str(), c.nullable)).collect::<Vec<_>>(), [("id", false), ("nick", true)]);
    let catalog = db.catalog(false).await.unwrap();
    let people = catalog.iter().find(|(t, _)| t.name == "people").unwrap();
    assert_eq!(people.1.len(), 2);
    assert!(people.0.bytes.is_some(), "MySQL keeps data_length + index_length");
    assert!(catalog.iter().all(|(t, _)| !t.system));
    let catalog = db.catalog(true).await.unwrap();
    let tables = catalog
        .iter()
        .find(|(t, _)| t.schema.eq_ignore_ascii_case("information_schema") && t.name.eq_ignore_ascii_case("tables"));
    assert!(tables.is_some_and(|(t, cols)| t.system && !cols.is_empty()));
    // The server's own sql_mode, read at connect and again on refresh.
    assert!(!db.sql_mode().contains("PIPES_AS_CONCAT"), "{}", db.sql_mode());
    let o = db.run("SELECT 'a' || 'b'", DEFAULT_ROW_LIMIT).await.unwrap();
    assert_eq!(cells(&o), vec![vec![Some("0")]], "|| is OR, as in the mysql client");
    db.run("SET SESSION sql_mode = 'ANSI'", DEFAULT_ROW_LIMIT).await.unwrap();
    db.refresh_sql_mode().await;
    assert!(db.sql_mode().contains("PIPES_AS_CONCAT"), "{}", db.sql_mode());
    db.run("SET SESSION sql_mode = DEFAULT", DEFAULT_ROW_LIMIT).await.unwrap();
    // SLEEP() returns 1 when interrupted rather than failing.
    live_cancel(&db, "SELECT SLEEP(10)", |r| {
        if let Ok(o) = r {
            assert_eq!(cells(&o), vec![vec![Some("1")]]);
        }
    })
    .await;
    db.run("DROP DATABASE podelis_test", DEFAULT_ROW_LIMIT).await.unwrap();
}

#[tokio::test]
async fn live_mysql_error_line_and_read_only() {
    let Some(mut params) = live_params() else { return };
    let db = Database::connect(params.clone()).await.unwrap();
    // The check before a run is a ping, not a statement: what the last
    // statement left (its warnings, its row count) is still there after it.
    db.run("SELECT CAST('x' AS SIGNED)", DEFAULT_ROW_LIMIT).await.unwrap();
    db.answers_within(std::time::Duration::from_secs(5)).await.unwrap();
    let warnings = db.run("SHOW WARNINGS", DEFAULT_ROW_LIMIT).await.unwrap();
    assert_eq!(warnings.rows.len(), 1, "{:?}", warnings.rows);
    let err = db.run("SELECT 1,\n2 FROM WHERE", DEFAULT_ROW_LIMIT).await.unwrap_err();
    assert_eq!(error_position(&err), Some(ErrorPos::Near { line: 2, text: "WHERE".into() }));
    assert!(error_message(&err).starts_with("syntax error near 'WHERE'"), "{}", error_message(&err));
    db.run(
        "CREATE DATABASE IF NOT EXISTS podelis_ro; CREATE TABLE IF NOT EXISTS podelis_ro.t (id int)",
        DEFAULT_ROW_LIMIT,
    )
    .await
    .unwrap();
    params.read_only = true;
    let ro = Database::connect(params).await.unwrap();
    assert!(ro.run("INSERT INTO podelis_ro.t VALUES (1)", DEFAULT_ROW_LIMIT).await.is_err());
    db.run("DROP DATABASE podelis_ro", DEFAULT_ROW_LIMIT).await.unwrap();
}

#[tokio::test]
async fn live_check_statement_mysql() {
    let Some(db) = live_db(Engine::MySql).await else { return };
    db.run("CREATE DATABASE IF NOT EXISTS podelis_chk_db; USE podelis_chk_db", DEFAULT_ROW_LIMIT).await.unwrap();
    live_check(&db).await;
    db.run("DROP DATABASE podelis_chk_db", DEFAULT_ROW_LIMIT).await.unwrap();
}

#[tokio::test]
async fn live_details_mysql() {
    let Some(db) = live_db(Engine::MySql).await else { return };
    let setup = format!(
        "DROP DATABASE IF EXISTS podelis_det; CREATE DATABASE podelis_det; USE podelis_det;
         {DETAILS_TABLES}
         CREATE FUNCTION det_fn(x INT) RETURNS INT DETERMINISTIC RETURN x + 1;"
    );
    live_details(&db, "podelis_det", &setup, true).await;
    let routines = db.routines().await.unwrap();
    let f = routines.iter().find(|r| r.name == "det_fn").expect("det_fn listed");
    assert_eq!(f.kind, "function");
    assert!(db.routine_definition(f).await.unwrap().contains("x + 1"));
    db.run("DROP DATABASE podelis_det", DEFAULT_ROW_LIMIT).await.unwrap();
}

#[tokio::test]
async fn live_begin_in_script_mysql() {
    let Some(db) = live_db(Engine::MySql).await else { return };
    // Its own database: live_mysql drops podelis_test when it's done.
    db.run("CREATE DATABASE IF NOT EXISTS podelis_script; USE podelis_script", 10).await.unwrap();
    live_begin_in_script(&db, "podelis_review").await;
}

/// Behind ProxySQL (`PODELIS_TEST_PROXYSQL_*`; `scripts/proxysql-test-servers.sh`,
/// one ProxySQL or two behind a load balancer): a cancel sent over another
/// connection may reach another ProxySQL, which says it's done without
/// stopping anything, so the query's stopped by ending its session. The
/// MySQL server behind (`PODELIS_TEST_MYSQL_*`) no longer runs it, and the
/// next run has a new session.
#[tokio::test]
async fn live_cancel_behind_proxysql_ends_the_session() {
    let Some(params) = server_params(Engine::MySql, "PODELIS_TEST_PROXYSQL", "app") else { return };
    let Some(server) = live_db(Engine::MySql).await else { return };
    let db = Database::connect(params).await.expect("connect through ProxySQL");
    assert!(db.ends_session_to_cancel(), "ProxySQL known");
    let databases = db.databases().await.unwrap().expect("a server has databases to pick");
    assert!(databases.iter().any(|d| d == "information_schema"), "{databases:?}");
    // Nothing on the server: nothing ended, what the session holds kept.
    db.run("BEGIN", 1).await.unwrap();
    assert!(!db.end_to_cancel(), "no query to stop");
    db.cancel().await.expect("nothing to cancel");
    assert!(db.in_transaction(), "kept");
    db.run("ROLLBACK", 1).await.unwrap();
    // Nor a session stopped by an id a KILL may take for another's.
    let id = crate::db::SessionId::parse("1").unwrap();
    assert!(db.stop_session(id, false).await.is_err(), "refused behind ProxySQL");
    let mark = "podelis_proxysql_cancel";
    let running = async || {
        let sql = format!(
            "SELECT COUNT(*) FROM information_schema.processlist WHERE info LIKE '%SLEEP(30) AS {mark}%' \
             AND info NOT LIKE '%processlist%'"
        );
        cells(&server.run(&sql, 1).await.unwrap())[0][0].map(str::to_string)
    };
    let run = tokio::spawn({
        let db = db.clone();
        async move { db.run(&format!("SELECT SLEEP(30) AS {mark}"), 1).await }
    });
    // Running on the server.
    let mut seen = false;
    for _ in 0..50 {
        if running().await.as_deref() == Some("1") {
            seen = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(seen, "the query runs on the server");
    // The server lists its own sessions, not ProxySQL's: no word on this
    // one, rather than "gone".
    assert_eq!(db.own_session().await.unwrap(), None);
    // Nor is any of them taken for this session in the running queries.
    assert!(db.activity().await.unwrap().iter().all(|a| !a.own), "ProxySQL's number isn't the server's");
    run.abort();
    assert!(db.end_to_cancel(), "the query's on the server: its session's ended");
    let mut stopped = false;
    for _ in 0..50 {
        if running().await.as_deref() == Some("0") {
            stopped = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(stopped, "the server no longer runs it");
    // A new session's open at once: the next run isn't refused.
    let o = db.run("SELECT 7", 1).await.expect("runs on the new session");
    assert_eq!(cells(&o), vec![vec![Some("7")]]);
    assert_eq!(db.health().borrow().reconnects, 1, "said as a reconnect");
}

/// Behind ProxySQL, an end asked for comes before a run sent right after
/// it: the run finds the new session, not the old one with the query still
/// on it.
#[tokio::test]
async fn live_a_run_right_after_ending_the_session_behind_proxysql_gets_the_new_one() {
    let Some(params) = server_params(Engine::MySql, "PODELIS_TEST_PROXYSQL", "app") else { return };
    let db = Database::connect(params).await.expect("connect through ProxySQL");
    let run = tokio::spawn({
        let db = db.clone();
        async move { db.run("SELECT SLEEP(30)", 1).await }
    });
    tokio::time::sleep(Duration::from_millis(500)).await;
    run.abort();
    assert!(db.end_to_cancel());
    let started = std::time::Instant::now();
    let o = db.run("SELECT 8", 1).await.expect("runs on the new session");
    assert_eq!(cells(&o), vec![vec![Some("8")]]);
    assert!(started.elapsed() < Duration::from_secs(10), "not after the old query's 30 s");
}

/// Behind ProxySQL, a run out of time ends its session; its caller isn't
/// told what went with it, so the next run is (not sent: a new session),
/// as after any reconnect.
#[tokio::test]
async fn live_a_time_limit_behind_proxysql_ends_the_session_and_the_next_run_says_so() {
    let Some(params) = server_params(Engine::MySql, "PODELIS_TEST_PROXYSQL", "app") else { return };
    let db = Database::connect(params).await.expect("connect through ProxySQL");
    db.run("BEGIN", 1).await.unwrap();
    let limit = Duration::from_millis(500);
    let ran = tokio::time::timeout(Duration::from_secs(10), db.run_within("SELECT SLEEP(30)", 1, Some(limit)))
        .await
        .expect("stopped at its limit");
    assert!(matches!(ran, Err(crate::db::RunError::TimedOut(_))), "{ran:?}");
    let err = db.run("SELECT 1", 1).await.expect_err("the next run's told");
    assert!(crate::db::is_reconnected(&err), "{err:#}");
    assert!(!db.in_transaction(), "its transaction gone");
    assert_eq!(cells(&db.run("SELECT 2", 1).await.unwrap()), vec![vec![Some("2")]], "then it goes on");
}

/// Behind ProxySQL, a close while a query runs ends its session at once,
/// with no new one opened (nor said) on the way; its caller still waiting
/// (on several threads, where the supervisor can wake between the two).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn live_a_close_behind_proxysql_mid_query_opens_nothing_new() {
    let Some(params) = server_params(Engine::MySql, "PODELIS_TEST_PROXYSQL", "app") else { return };
    let db = Database::connect(params).await.expect("connect through ProxySQL");
    let run = tokio::spawn({
        let db = db.clone();
        async move { db.run("SELECT SLEEP(30)", 1).await }
    });
    tokio::time::sleep(Duration::from_millis(500)).await;
    tokio::time::timeout(Duration::from_secs(5), db.close()).await.expect("closed at once");
    assert_eq!(db.health().borrow().reconnects, 0, "no new session");
    let _ = run.await;
}

/// Behind ProxySQL, rows no longer wanted: a few are read and dropped,
/// the session kept (what it holds too, and no reconnect); too many, and
/// it's ended (a new one at once), with its transaction.
#[tokio::test]
async fn live_unread_rows_behind_proxysql_are_dropped_unless_too_many() {
    let Some(params) = server_params(Engine::MySql, "PODELIS_TEST_PROXYSQL", "app") else { return };
    let db = Database::connect(params).await.expect("connect through ProxySQL");
    let reconnects = || db.health().borrow().reconnects;
    // Rows enough to be left unread after the first page, few enough to
    // read and drop quickly.
    let few = "SELECT a.column_name FROM information_schema.columns a LIMIT 20000";
    let (_, stream) = db.run_streaming(few, 10).await.unwrap();
    assert!(stream.is_some(), "rows left");
    drop(stream);
    db.run("SELECT 1", 1).await.unwrap();
    assert_eq!(reconnects(), 0, "a few: read and dropped");
    db.run("BEGIN", 1).await.unwrap();
    let (_, stream) = db.run_streaming(few, 10).await.unwrap();
    drop(stream);
    db.run("SELECT 1", 1).await.unwrap();
    assert_eq!(reconnects(), 0, "a transaction open: kept");
    assert!(db.in_transaction());
    // Rows past what's read to keep it: ended, the transaction with it.
    let many = "SELECT a.column_name FROM information_schema.columns a, information_schema.columns b LIMIT 300000";
    let (_, stream) = db.run_streaming(many, 10).await.unwrap();
    drop(stream);
    db.run("SELECT 1", 1).await.unwrap();
    assert_eq!(reconnects(), 1, "too many rows left: ended");
    assert!(!db.in_transaction(), "its transaction gone");
}

/// Behind ProxySQL with reads sent to other servers than writes: `SET
/// @id` ties the session to the writers' group, and a SELECT after it
/// fails, said in words; the next run has a new session, not one that
/// fails every SELECT until the app is closed.
/// Run in one transaction, they work.
#[tokio::test]
async fn live_a_session_proxysql_tied_is_said_and_replaced() {
    let Some(params) = server_params(Engine::MySql, "PODELIS_TEST_PROXYSQL", "app") else { return };
    let db = Database::connect(params).await.expect("connect through ProxySQL");
    // One batch goes where its first statement goes: the SELECT after it
    // in a run of its own is what fails.
    db.run("SET @id = 1", DEFAULT_ROW_LIMIT).await.unwrap();
    let err = db.run("SELECT @id", DEFAULT_ROW_LIMIT).await.unwrap_err();
    let said = crate::db::error_message(&err);
    assert!(said.contains("locked to hostgroup") && said.contains("BEGIN … COMMIT"), "{said}");
    assert_eq!(cells(&db.run("SELECT 7", DEFAULT_ROW_LIMIT).await.unwrap()), vec![vec![Some("7")]], "a new session");
    let o = db.run("BEGIN; SET @id = 8; SELECT @id; COMMIT", DEFAULT_ROW_LIMIT).await.unwrap();
    assert_eq!(cells(&o), vec![vec![Some("8")]], "in one transaction");
}

#[test]
fn proxysqls_session_id_is_read_from_its_json() {
    let json = "{\n  \"age_ms\": 17,\n  \"client\": {\"encrypted\": true},\n  \"thread_session_id\": 15\n}";
    assert_eq!(super::connect::proxysql_thread_session_id(json), Some(15));
    assert_eq!(super::connect::proxysql_thread_session_id("not json"), None);
}

#[tokio::test]
async fn live_reconnect_mysql() {
    let Some(db) = live_db(Engine::MySql).await else { return };
    let other = live_db(Engine::MySql).await.unwrap();
    live_reconnect(&db, &other, "SELECT CAST(CONNECTION_ID() AS CHAR)", "KILL {pid}").await;
}

/// Stopping a session that's gone (closed, or reconnected under another
/// id) is done, not MySQL's "Unknown thread id".
#[tokio::test]
async fn live_stopping_a_gone_session_is_done_mysql() {
    let Some(db) = live_db(Engine::MySql).await else { return };
    let Some(other) = live_db(Engine::MySql).await else { return };
    let gone = i64::from(i32::MAX) - 7;
    // An id the server hasn't (a session gone): done.
    super::queries::cancel(&db, crate::db::BackendId { id: gone, ..db.backend() }).await.unwrap();
    super::queries::stop_session(&db, gone, true).await.unwrap();
    // The connection's own session, ended on the server: the KILL QUERY
    // is sent and its "Unknown thread id" taken as done.
    let own = db.backend();
    other.run(&format!("KILL {}", own.id), 1).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    super::queries::cancel(&db, own).await.unwrap();
}

#[tokio::test]
async fn live_activity_mysql() {
    // KILL QUERY ends SLEEP early, with a result rather than an error.
    live_activity(Engine::MySql, "SELECT SLEEP(10) AS podelis_activity_test", false).await;
}

#[tokio::test]
async fn a_mysql_server_that_is_down_says_why_at_once() {
    // Port 1: nothing listens there, and nobody can bind it without root
    // (a port freed for the test could be taken by another test meanwhile).
    let port = 1;
    let opts = sqlx::mysql::MySqlConnectOptions::new().host("127.0.0.1").port(port).username("root");
    let started = std::time::Instant::now();
    let err = super::connect::try_login(&opts).await.unwrap_err();
    assert!(started.elapsed() < std::time::Duration::from_secs(1), "not the pool's 10 s");
    assert_eq!(err.to_string(), format!("can't reach 127.0.0.1:{port}: connection refused"));
    assert!(crate::db::is_unreachable(&err));
}


#[tokio::test]
async fn live_own_session_mysql() {
    crate::db::tests::live_own_session(Engine::MySql, "SELECT SLEEP(2)", "KILL {pid}").await;
}

#[tokio::test]
async fn live_dead_link_mysql() {
    let big = "SELECT a.column_name FROM information_schema.columns a, information_schema.columns b";
    crate::db::tests::live_dead_link(Engine::MySql, big).await;
}

#[tokio::test]
async fn live_supervisor_keeps_the_connection_mysql() {
    crate::db::tests::live_supervisor_keeps_the_connection(Engine::MySql).await;
}

/// What the session had (its database, a setting, a user variable, a
/// temporary table) is said gone after a reconnect, and not run again: the
/// new session has the connection's own.
#[tokio::test]
async fn live_session_memory_mysql() {
    let Some((db, _)) = own_live_db("podelis_memory").await else { return };
    let Some(other) = live_db(Engine::MySql).await else { return };
    let own = db.run("SELECT DATABASE()", 1).await.unwrap().rows[0][0].clone();
    db.run("CREATE DATABASE IF NOT EXISTS podelis_memory_b", 1).await.unwrap();
    db.run("USE podelis_memory_b", 1).await.unwrap();
    db.run("SET SESSION sql_mode = 'ANSI_QUOTES'; SET @id = 42", 1).await.unwrap();
    db.run("CREATE TEMPORARY TABLE podelis_tmp (x int)", 1).await.unwrap();
    let pid = db.run("SELECT CAST(CONNECTION_ID() AS CHAR)", 1).await.unwrap().rows[0][0].clone().unwrap();
    other.run(&format!("KILL {pid}"), 1).await.unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    let o = crate::db::tests::rerun(&db, "SELECT DATABASE(), @@session.sql_mode, CAST(@id AS CHAR)", 1).await;
    assert_eq!(o.rows[0][0], own, "the connection's own database");
    assert_ne!(o.rows[0][1].as_deref(), Some("ANSI_QUOTES"));
    assert_eq!(o.rows[0][2], None, "no @id");
    let health = db.health().borrow().clone();
    assert_eq!(health.lost, ["database podelis_memory_b", "sql_mode", "@id", "temporary tables"]);
    // The lint reads the new session's sql_mode, not the old one's.
    assert!(!db.sql_mode().contains("ANSI_QUOTES"), "{}", db.sql_mode());
    other.run("DROP DATABASE podelis_memory_b", 1).await.unwrap();
}

/// Behind ProxySQL, a SELECT after `SET @id` fails (the session's tied to
/// one group of servers) and a new session opens: said as a reconnect, the
/// variable gone with the old one.
#[tokio::test]
async fn live_session_memory_behind_proxysql() {
    let Some(params) = server_params(Engine::MySql, "PODELIS_TEST_PROXYSQL", "app") else { return };
    let db = Database::connect(params).await.expect("connect through ProxySQL");
    db.run("SET @id = 1", 1).await.unwrap();
    let err = db.run("SELECT @id", 1).await.unwrap_err();
    assert!(crate::db::is_reconnected(&err), "{err:#}");
    let health = db.health().borrow().clone();
    assert!(health.lost.contains(&"@id".to_string()), "{health:?}");
}

#[tokio::test]
async fn live_a_run_after_a_killed_session_reconnects_mysql() {
    crate::db::tests::live_a_run_after_a_killed_session_reconnects(Engine::MySql, "SELECT CAST(CONNECTION_ID() AS CHAR)", "KILL {pid}").await;
}

#[tokio::test]
async fn live_a_check_reopens_a_killed_session_in_a_transaction_mysql() {
    crate::db::tests::live_a_check_reopens_a_killed_session_in_a_transaction(Engine::MySql, "SELECT CAST(CONNECTION_ID() AS CHAR)", "KILL {pid}").await;
}

#[tokio::test]
async fn live_a_check_cut_short_while_reopening_mysql() {
    crate::db::tests::live_a_check_cut_short_while_reopening(Engine::MySql).await;
}

#[tokio::test]
async fn live_a_lost_transaction_isnt_reopened_behind_its_back_mysql() {
    crate::db::tests::live_a_lost_transaction_isnt_reopened_behind_its_back(Engine::MySql).await;
}

/// What ran before a failing statement in the same run stands, and is
/// said gone after a reconnect: `USE shop; SELECT … missing` left the
/// session in shop.
#[tokio::test]
async fn live_a_failed_runs_earlier_statements_are_remembered_mysql() {
    let Some((db, _)) = own_live_db("podelis_memory_part").await else { return };
    let Some(other) = live_db(Engine::MySql).await else { return };
    db.run("CREATE DATABASE IF NOT EXISTS podelis_memory_part_b", 1).await.unwrap();
    db.run("USE podelis_memory_part_b; SELECT * FROM no_such_table", 1).await.expect_err("the second fails");
    let pid = db.run("SELECT CAST(CONNECTION_ID() AS CHAR)", 1).await.unwrap().rows[0][0].clone().unwrap();
    other.run(&format!("KILL {pid}"), 1).await.unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    let o = crate::db::tests::rerun(&db, "SELECT DATABASE()", 1).await;
    assert_ne!(cells(&o), vec![vec![Some("podelis_memory_part_b")]], "not put back");
    assert_eq!(db.health().borrow().lost, ["database podelis_memory_part_b"]);
    other.run("DROP DATABASE podelis_memory_part_b", 1).await.unwrap();
}

#[tokio::test]
async fn live_a_broken_stream_reopens_its_session_mysql() {
    // More than the link holds on its way: the kill is met mid-read.
    let big = "SELECT a.ORDINAL_POSITION FROM information_schema.COLUMNS a, information_schema.COLUMNS b";
    crate::db::tests::live_a_broken_stream_reopens_its_session(Engine::MySql, big, "SELECT CAST(CONNECTION_ID() AS CHAR)", "KILL {pid}").await;
}

/// A `CALL` gives several results, each counted as a statement: from the
/// first, which statements of a failed run ran isn't known, and none after
/// it is said lost (`USE other` after a failure never ran).
#[tokio::test]
async fn live_a_call_doesnt_make_a_failed_runs_count_wrong_mysql() {
    let Some((db, _)) = own_live_db("podelis_memory_call").await else { return };
    let Some(other) = live_db(Engine::MySql).await else { return };
    db.run("DROP PROCEDURE IF EXISTS podelis_two", 1).await.unwrap();
    db.run("CREATE PROCEDURE podelis_two() BEGIN SELECT 1; SELECT 2; END", 1).await.unwrap();
    db.run("CALL podelis_two(); SELECT * FROM no_such_table; USE mysql", 1).await.expect_err("the second fails");
    let pid = db.run("SELECT CAST(CONNECTION_ID() AS CHAR)", 1).await.unwrap().rows[0][0].clone().unwrap();
    other.run(&format!("KILL {pid}"), 1).await.unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    crate::db::tests::rerun(&db, "SELECT 1", 1).await;
    assert!(db.health().borrow().lost.is_empty(), "{:?}", db.health().borrow().lost);
}


/// After `USE`, the catalog is the session's database's even while the
/// session is busy: it waits for its turn rather than read a pool
/// connection, which is still in the connection's own.
#[tokio::test]
async fn live_the_catalog_follows_use_while_the_session_is_busy() {
    let Some((db, _)) = own_live_db("podelis_catalog_use").await else { return };
    db.run("CREATE DATABASE IF NOT EXISTS podelis_catalog_b", 1).await.unwrap();
    db.run("CREATE TABLE IF NOT EXISTS podelis_catalog_b.only_in_b (x int)", 1).await.unwrap();
    db.run("USE podelis_catalog_b", 1).await.unwrap();
    db.mark_session_changed();
    let busy = db.clone();
    let sleeping = tokio::spawn(async move { busy.run("SELECT SLEEP(1)", 1).await });
    tokio::time::sleep(Duration::from_millis(200)).await;
    let tables = db.tables(false).await.unwrap();
    assert!(tables.iter().any(|t| t.name == "only_in_b"), "{:?}", tables.iter().map(|t| &t.name).collect::<Vec<_>>());
    sleeping.await.unwrap().unwrap();
    db.run("DROP DATABASE podelis_catalog_b", 1).await.unwrap();
}

/// A batch whose `BEGIN` and insert ran before a statement failed leaves
/// its transaction open (MySQL doesn't say; what ran does), and a rollback
/// undoes the insert.
#[tokio::test]
async fn live_a_failed_batch_leaves_its_transaction_open_mysql() {
    let Some((db, _)) = own_live_db("podelis_failed_batch").await else { return };
    db.run("CREATE TABLE IF NOT EXISTS podelis_batch (x int) ENGINE = InnoDB", 1).await.unwrap();
    db.run("BEGIN; INSERT INTO podelis_batch VALUES (1); SELECT * FROM podelis_nowhere", 1).await.unwrap_err();
    assert!(db.in_transaction(), "the BEGIN ran");
    db.run("ROLLBACK", 1).await.unwrap();
    assert!(!db.in_transaction());
    let counted = db.run("SELECT CAST(count(*) AS CHAR) FROM podelis_batch", 1).await.unwrap();
    assert_eq!(cells(&counted), vec![vec![Some("0")]]);
    db.run("DROP TABLE podelis_batch", 1).await.unwrap();
}

/// A `CALL` that gives several results, then a failing statement, then a
/// `COMMIT` that never ran: the transaction is still open (the results
/// counted aren't statements).
#[tokio::test]
async fn live_a_call_doesnt_end_a_transaction_that_stays_open_mysql() {
    let Some((db, _)) = own_live_db("podelis_call_txn").await else { return };
    db.run("DROP PROCEDURE IF EXISTS podelis_two", 1).await.unwrap();
    db.run("CREATE PROCEDURE podelis_two() BEGIN SELECT 1; SELECT 2; END", 1).await.unwrap();
    db.run("BEGIN", 1).await.unwrap();
    db.run("CALL podelis_two(); SELECT * FROM podelis_nowhere; COMMIT", 1).await.unwrap_err();
    assert!(db.in_transaction(), "the COMMIT after the failure never ran");
    db.run("ROLLBACK; DROP PROCEDURE podelis_two", 1).await.unwrap();
}

/// After `USE`, a catalog load behind an open result (its rows hold the
/// session) doesn't wait for good: it says the session's busy, in seconds.
#[tokio::test]
async fn live_the_catalog_after_use_doesnt_wait_behind_an_open_result() {
    let Some((db, _)) = own_live_db("podelis_catalog_open").await else { return };
    db.run("USE podelis_catalog_open", 1).await.unwrap();
    db.mark_session_changed();
    let big = "SELECT a.COLUMN_NAME FROM information_schema.COLUMNS a CROSS JOIN information_schema.COLUMNS b";
    let (_, stream) = db.run_streaming(big, 10).await.unwrap();
    assert!(stream.is_some(), "more rows to come: the session's held");
    let tables = tokio::time::timeout(Duration::from_secs(15), db.tables(false)).await.expect("not for good");
    let err = tables.expect_err("busy");
    assert!(format!("{err:#}").contains("busy"), "{err:#}");
    drop(stream);
}

/// A user variable set in a query keeps runs off other connections, but
/// it changes no database: the catalog still loads from the pool behind an
/// open result.
#[tokio::test]
async fn live_a_user_variable_doesnt_hold_the_catalog() {
    let Some((db, _)) = own_live_db("podelis_catalog_var").await else { return };
    db.run("CREATE TABLE IF NOT EXISTS podelis_catalog_var.here (x int)", 1).await.unwrap();
    db.run("SELECT @n := 0", 1).await.unwrap();
    let big = "SELECT a.COLUMN_NAME FROM information_schema.COLUMNS a CROSS JOIN information_schema.COLUMNS b";
    let (_, stream) = db.run_streaming(big, 10).await.unwrap();
    assert!(stream.is_some(), "more rows to come: the session's held");
    let tables = tokio::time::timeout(Duration::from_secs(15), db.tables(false)).await.expect("not for good");
    assert!(tables.unwrap().iter().any(|t| t.name == "here"));
    assert!(db.run_aside("EXPLAIN SELECT 1", 1).await.unwrap().is_none(), "nothing runs aside");
    drop(stream);
    db.run("DROP DATABASE podelis_catalog_var", 1).await.unwrap();
}

/// A connection check doesn't run a statement on the session: a run's
/// warnings (and `ROW_COUNT()`) are still there after it.
#[tokio::test]
async fn live_a_check_keeps_the_last_runs_warnings_mysql() {
    let Some(db) = live_db(Engine::MySql).await else { return };
    db.run("SELECT CAST('7x' AS UNSIGNED)", 1).await.unwrap();
    db.check_now().await.unwrap();
    let warnings = db.run("SHOW WARNINGS", 10).await.unwrap();
    assert!(!warnings.rows.is_empty(), "the warning kept");
    // Nor does asking for the transaction's state, after a run or an error.
    db.run("SELECT CAST('7x' AS UNSIGNED)", 1).await.unwrap();
    assert_eq!(db.transaction_state().await, Some(TxnState::Idle));
    assert!(!db.run("SHOW WARNINGS", 10).await.unwrap().rows.is_empty(), "the warning kept by the ask");
    assert!(db.run("SELECT * FROM no_such_table_here", 1).await.is_err());
    assert_eq!(db.transaction_state().await, Some(TxnState::Idle));
    let errors = db.run("SHOW ERRORS", 10).await.unwrap();
    assert!(!errors.rows.is_empty(), "the error kept by the ask (a ping)");
}

#[tokio::test]
async fn live_a_script_with_delimiter_lines_makes_its_routine() {
    let Some((db, _)) = own_live_db("podelis_delimiter").await else { return };
    let script = "DELIMITER $$\nCREATE PROCEDURE two() BEGIN SELECT 1; SELECT 2; END$$\nDELIMITER ;\nCALL two();";
    let o = db.run(script, DEFAULT_ROW_LIMIT).await.unwrap();
    assert_eq!(cells(&o), vec![vec![Some("2")]], "the procedure was made whole and ran");
    // Its body's SET isn't the session's.
    let script = "DELIMITER $$\nCREATE PROCEDURE three() BEGIN DECLARE v INT; SET v = 3; SELECT v; END$$";
    db.run(script, DEFAULT_ROW_LIMIT).await.unwrap();
    assert!(!db.remembered().iter().any(|s| s == "v"), "{:?}", db.remembered());
    // A single read under a DELIMITER line, streamed as the app does.
    let (o, _) = db.run_streaming("DELIMITER $$\nSELECT 7$$", 10).await.unwrap();
    assert_eq!(cells(&o), vec![vec![Some("7")]]);
    db.run("DROP DATABASE podelis_delimiter", DEFAULT_ROW_LIMIT).await.unwrap();
}

#[tokio::test]
async fn live_mysql_details_have_check_constraints() {
    let Some((db, _)) = own_live_db("podelis_checks").await else { return };
    // MySQL before 8.0.16 keeps no CHECK (it parses and drops them).
    if !super::server::Server::of(db.version()).has(super::server::Feature::CheckConstraints) {
        return;
    }
    db.run("CREATE TABLE orders (total INT, CONSTRAINT positive CHECK (total > 0))", DEFAULT_ROW_LIMIT).await.unwrap();
    // Another table's CHECK on a column of the same name (MariaDB names
    // both after it) isn't this one's.
    db.run("CREATE TABLE others (total INT CHECK (total < 100))", DEFAULT_ROW_LIMIT).await.unwrap();
    db.run("CREATE TABLE more_others (total INT CHECK (total < 50))", DEFAULT_ROW_LIMIT).await.unwrap();
    let others = db.table_details("podelis_checks", "others").await.unwrap();
    assert_eq!(others.checks.len(), 1, "{:?}", others.checks);
    assert!(others.checks[0].definition.contains("100"), "{:?}", others.checks);
    let details = db.table_details("podelis_checks", "orders").await.unwrap();
    assert_eq!(details.checks.len(), 1, "{:?}", details.checks);
    assert_eq!(details.checks[0].name, "positive");
    assert!(details.checks[0].definition.starts_with("CHECK (") && details.checks[0].definition.contains("total"));
    db.run("DROP DATABASE podelis_checks", DEFAULT_ROW_LIMIT).await.unwrap();
}

/// MySQL's and MariaDB's kinds of table (`TABLE_TYPE`) and routine
/// (`ROUTINE_TYPE`) the navigator accounts for: tables and views listed
/// (a MariaDB sequence or system-versioned table with the tables);
/// functions and procedures with their definitions. MariaDB's packages
/// (Oracle mode) aren't: a server with one fails here.
#[cfg(test)]
const MYSQL_TABLE_TYPES: &[&str] = &["BASE TABLE", "VIEW", "SYSTEM VIEW", "SEQUENCE", "SYSTEM VERSIONED", "TEMPORARY"];
#[cfg(test)]
const MYSQL_ROUTINE_TYPES: &[&str] = &["FUNCTION", "PROCEDURE"];

/// One of each kind of object a user makes, found in the navigator with
/// its kind and its definition; and every kind the server's catalog has,
/// accounted for: a new version's new kind fails here until the navigator
/// knows what to do with it.
#[tokio::test]
async fn live_mysql_lists_every_kind_of_object() {
    let Some((db, _)) = own_live_db("podelis_kinds").await else { return };
    db.run(
        "CREATE TABLE t (id INT PRIMARY KEY);
         CREATE VIEW v AS SELECT 1 AS x;
         CREATE FUNCTION f() RETURNS INT DETERMINISTIC RETURN 1;
         CREATE PROCEDURE pr() SELECT 1;
         CREATE TRIGGER tr BEFORE INSERT ON t FOR EACH ROW SET NEW.id = NEW.id;
         CREATE EVENT ev ON SCHEDULE EVERY 1 DAY DISABLE DO SELECT 1",
        DEFAULT_ROW_LIMIT,
    )
    .await
    .unwrap();
    let tables = db.tables(false).await.unwrap();
    let is_view = |name: &str| {
        tables.iter().find(|t| t.name == name).unwrap_or_else(|| panic!("{name} listed: {tables:?}")).is_view
    };
    assert!(!is_view("t") && is_view("v"));
    let routines = db.routines().await.unwrap();
    for (name, wanted) in [("f", "function"), ("pr", "procedure"), ("tr (t)", "trigger"), ("ev", "event")] {
        let routine = routines.iter().find(|r| r.name == name).unwrap_or_else(|| panic!("{name} listed: {routines:?}"));
        assert_eq!(routine.kind, wanted, "{name}");
        let definition = db.routine_definition(routine).await.unwrap_or_else(|e| panic!("{name}: {e:#}"));
        assert!(definition.contains("CREATE"), "{name}: {definition}");
    }
    // Every kind the server's catalog has, accounted for.
    for (sql, known) in [
        ("SELECT DISTINCT CAST(TABLE_TYPE AS CHAR) FROM information_schema.TABLES", MYSQL_TABLE_TYPES),
        ("SELECT DISTINCT CAST(ROUTINE_TYPE AS CHAR) FROM information_schema.ROUTINES", MYSQL_ROUTINE_TYPES),
    ] {
        let o = db.run(sql, 1000).await.unwrap();
        let new: Vec<String> = cells(&o)
            .into_iter()
            .filter_map(|row| row[0].map(str::to_string))
            .filter(|k| !known.contains(&k.as_str()))
            .collect();
        assert!(new.is_empty(), "{sql}: kinds the navigator doesn't account for: {new:?}");
    }
    db.run("DROP DATABASE podelis_kinds", 1).await.unwrap();
}

/// MySQL's types: the column type, its `DATA_TYPE` name, a sample value.
#[cfg(test)]
const MYSQL_TYPES: &[(&str, &str, &str)] = &[
    ("TINYINT", "tinyint", "1"),
    ("SMALLINT", "smallint", "-2"),
    ("MEDIUMINT", "mediumint", "3"),
    ("INT", "int", "4"),
    ("BIGINT UNSIGNED", "bigint", "18446744073709551615"),
    ("DECIMAL(10,2)", "decimal", "1.10"),
    ("FLOAT", "float", "1.5"),
    ("DOUBLE", "double", "2.25"),
    ("BIT(3)", "bit", "b'101'"),
    ("DATE", "date", "'2024-02-29'"),
    ("DATETIME(3)", "datetime", "'2024-01-02 12:30:00.123'"),
    ("TIMESTAMP", "timestamp", "'2024-01-02 12:30:00'"),
    ("TIME", "time", "'-12:30:05'"),
    ("YEAR", "year", "2024"),
    ("CHAR(3)", "char", "'ž'"),
    ("VARCHAR(10)", "varchar", "'a;b'"),
    // Text compared byte by byte: text all the same, not bytes.
    ("VARCHAR(10) COLLATE utf8mb4_bin", "varchar", "'bin text'"),
    ("BINARY(2)", "binary", "0x00ff"),
    ("VARBINARY(4)", "varbinary", "0x00ff"),
    ("TINYBLOB", "tinyblob", "0x01"),
    ("BLOB", "blob", "0x0102"),
    ("MEDIUMBLOB", "mediumblob", "0x03"),
    ("LONGBLOB", "longblob", "0x04"),
    ("TINYTEXT", "tinytext", "'t'"),
    ("TEXT", "text", "'line one\nline two'"),
    ("MEDIUMTEXT", "mediumtext", "'m'"),
    ("LONGTEXT", "longtext", "'l'"),
    ("ENUM('sad','ok')", "enum", "'ok'"),
    ("SET('a','b')", "set", "'a,b'"),
    ("JSON", "json", "'{\"a\": [1, null]}'"),
    ("GEOMETRY", "geometry", "ST_GeomFromText('POINT(1 2)')"),
    ("POINT", "point", "ST_GeomFromText('POINT(1 2)')"),
    ("LINESTRING", "linestring", "ST_GeomFromText('LINESTRING(0 0,1 1)')"),
    ("POLYGON", "polygon", "ST_GeomFromText('POLYGON((0 0,1 0,1 1,0 0))')"),
    ("MULTIPOINT", "multipoint", "ST_GeomFromText('MULTIPOINT((0 0),(1 1))')"),
    ("MULTILINESTRING", "multilinestring", "ST_GeomFromText('MULTILINESTRING((0 0,1 1))')"),
    ("MULTIPOLYGON", "multipolygon", "ST_GeomFromText('MULTIPOLYGON(((0 0,1 0,1 1,0 0)))')"),
    ("GEOMETRYCOLLECTION", "geomcollection", "ST_GeomFromText('GEOMETRYCOLLECTION(POINT(1 2))')"),
];

/// How the server writes a column of each type as text, where `CAST(… AS
/// CHAR)` doesn't: binary as hex (as `mysql --binary-as-hex` shows it),
/// spatial as WKT, BIT as its bits.
#[cfg(test)]
fn mysql_written(data_type: &str) -> &'static str {
    match data_type {
        "binary" | "varbinary" | "tinyblob" | "blob" | "mediumblob" | "longblob" => "CONCAT('0x', HEX(c))",
        "bit" => "BIN(c)",
        t if t.contains("point") || t.contains("line") || t.contains("polygon") || t.contains("geom") => {
            "ST_AsText(c)"
        }
        _ => "CAST(c AS CHAR)",
    }
}

/// Where Podėlis shows a type otherwise than the server writes it, on
/// purpose: the type, the server's text, what's shown, why.
#[cfg(test)]
const MYSQL_SHOWN_OTHERWISE: &[(&str, &str, &str, &str)] =
    &[("bit", "101", "5", "BIT as its number, as `b + 0` gives it: the mysql client shows its raw bytes")];

/// Every type MySQL's own tables use (`information_schema.COLUMNS`), each
/// shown by Podėlis as the server writes it, or as `MYSQL_SHOWN_OTHERWISE`
/// says on purpose: a type the server uses that `MYSQL_TYPES` doesn't know
/// fails here, until it's looked at. (Text in a binary collation, MariaDB's
/// JSON with it, was shown as hex before patches/sqlx-mysql's fix.)
#[tokio::test]
async fn live_mysql_shows_every_type_as_the_server_writes_it() {
    let Some((db, _)) = own_live_db("podelis_server_types").await else { return };
    // The server's own schemas only: other databases' tables, being made
    // meanwhile, aren't locked by the reading.
    let used = db
        .run(
            "SELECT DISTINCT LOWER(CAST(DATA_TYPE AS CHAR)) FROM information_schema.COLUMNS
             WHERE TABLE_SCHEMA IN ('mysql', 'information_schema', 'performance_schema', 'sys')",
            10_000,
        )
        .await;
    let known: Vec<&str> = MYSQL_TYPES.iter().map(|(_, name, _)| *name).collect();
    let unknown: Vec<String> = cells(&used.unwrap())
        .into_iter()
        .filter_map(|row| row[0].map(str::to_string))
        .filter(|t| !known.contains(&t.as_str()) && t != "geometrycollection")
        .collect();
    assert!(unknown.is_empty(), "types the server's own tables use that MYSQL_TYPES doesn't know: {unknown:?}");
    let mut differ = Vec::new();
    for (column, name, sample) in MYSQL_TYPES {
        let setup = format!("DROP TABLE IF EXISTS ty; CREATE TABLE ty (c {column}); INSERT INTO ty VALUES ({sample})");
        if let Err(e) = db.run(&setup, 1).await {
            differ.push(format!("{name}: {e:#}"));
            continue;
        }
        let written = db.run(&format!("SELECT {} FROM ty", mysql_written(name)), 1).await.unwrap();
        let shown = db.run("SELECT c FROM ty", 1).await.unwrap();
        let (written, shown) = (cells(&written)[0][0].map(str::to_string), cells(&shown)[0][0].map(str::to_string));
        let chosen = MYSQL_SHOWN_OTHERWISE
            .iter()
            .find(|(t, w, _, _)| t == name && written.as_deref() == Some(*w))
            .map(|(_, _, s, _)| (*s).to_string());
        if written != shown && (chosen.is_none() || shown != chosen) {
            differ.push(format!("{name}: the server writes {written:?}, Podėlis shows {shown:?}"));
        }
    }
    assert!(differ.is_empty(), "shown otherwise than the server writes them:\n  {}", differ.join("\n  "));
    db.run("DROP DATABASE podelis_server_types", 1).await.unwrap();
}

/// One value of each kind of type there is, as the mysql client shows it.
#[tokio::test]
async fn live_mysql_shows_every_kind_of_type_as_text() {
    let Some((db, _)) = own_live_db("podelis_types").await else { return };
    db.run(
        "SET SESSION sql_mode = ''; \
         CREATE TABLE t (zero_date DATE, zero_dt DATETIME, y YEAR, e ENUM('a','b'), s SET('x','y'), \
           u BIGINT UNSIGNED, f FLOAT, g GEOMETRY, tm TIME(3), tx TINYTEXT, vb VARBINARY(4)); \
         INSERT INTO t VALUES ('0000-00-00', '0000-00-00 00:00:00', 2024, 'b', 'x,y', \
           18446744073709551615, 1.5, ST_GeomFromText('POINT(1 2)'), '-838:59:59.000', 'ž', X'00FF'); \
         SET SESSION sql_mode = DEFAULT",
        DEFAULT_ROW_LIMIT,
    )
    .await
    .unwrap();
    let o = db.run("SELECT * FROM t", DEFAULT_ROW_LIMIT).await.unwrap();
    assert_eq!(
        cells(&o),
        vec![vec![
            Some("0000-00-00"),
            Some("0000-00-00 00:00:00"),
            Some("2024"),
            Some("b"),
            Some("x,y"),
            Some("18446744073709551615"),
            Some("1.5"),
            Some("POINT(1 2)"),
            Some("-838:59:59.000"),
            Some("ž"),
            Some("0x00FF"),
        ]]
    );
    db.run("DROP DATABASE podelis_types", DEFAULT_ROW_LIMIT).await.unwrap();
}

#[tokio::test]
async fn live_mysql_lists_triggers_and_events_with_their_definitions() {
    let Some((db, _)) = own_live_db("podelis_obj").await else { return };
    db.run(
        "CREATE TABLE logged (id INT); \
         CREATE TRIGGER logged_touch BEFORE INSERT ON logged FOR EACH ROW SET NEW.id = NEW.id + 1; \
         CREATE EVENT nightly ON SCHEDULE EVERY 1 DAY DISABLE DO DELETE FROM logged",
        DEFAULT_ROW_LIMIT,
    )
    .await
    .unwrap();
    let objects = db.routines().await.unwrap();
    let trigger = objects.iter().find(|r| r.kind == "trigger").expect("the trigger listed");
    assert_eq!(trigger.name, "logged_touch (logged)");
    assert!(db.routine_definition(trigger).await.unwrap().contains("BEFORE INSERT"));
    let event = objects.iter().find(|r| r.kind == "event").expect("the event listed");
    assert!(db.routine_definition(event).await.unwrap().contains("EVERY 1 DAY"));
    db.run("DROP DATABASE podelis_obj", DEFAULT_ROW_LIMIT).await.unwrap();
}

/// A `GET_LOCK` that times out (another session holds it) isn't remembered.
#[tokio::test]
async fn live_a_named_lock_not_taken_isnt_remembered() {
    let Some(db) = live_db(Engine::MySql).await else { return };
    let Some(other) = live_db(Engine::MySql).await else { return };
    other.run("SELECT GET_LOCK('podelis_held', 0)", DEFAULT_ROW_LIMIT).await.unwrap();
    let o = db.run("SELECT GET_LOCK('podelis_held', 0)", DEFAULT_ROW_LIMIT).await.unwrap();
    assert_eq!(cells(&o), vec![vec![Some("0")]]);
    assert!(!db.remembered().iter().any(|s| s.starts_with("named locks")), "{:?}", db.remembered());
    let o = db.run("SELECT GET_LOCK('podelis_free', 0)", DEFAULT_ROW_LIMIT).await.unwrap();
    assert_eq!(cells(&o), vec![vec![Some("1")]]);
    assert!(db.remembered().iter().any(|s| s.starts_with("named locks")), "{:?}", db.remembered());
    db.run("DO RELEASE_ALL_LOCKS()", DEFAULT_ROW_LIMIT).await.unwrap();
    // No rows to read the answer from: taken, maybe, and noted.
    db.run("DO GET_LOCK('podelis_do', 0)", DEFAULT_ROW_LIMIT).await.unwrap();
    assert!(db.remembered().iter().any(|s| s.starts_with("named locks")), "{:?}", db.remembered());
    db.run("DO RELEASE_ALL_LOCKS()", DEFAULT_ROW_LIMIT).await.unwrap();
    other.run("DO RELEASE_ALL_LOCKS()", DEFAULT_ROW_LIMIT).await.unwrap();
}

/// A transaction begun lets go of LOCK TABLES: no longer said held, a run
/// of nothing else too.
#[tokio::test]
async fn live_start_transaction_lets_go_of_table_locks() {
    let Some((db, _)) = own_live_db("podelis_tlocks").await else { return };
    db.run("CREATE TABLE t (x int)", DEFAULT_ROW_LIMIT).await.unwrap();
    db.run("LOCK TABLES t WRITE", DEFAULT_ROW_LIMIT).await.unwrap();
    assert!(db.remembered().iter().any(|s| s == "LOCK TABLES"), "{:?}", db.remembered());
    db.run("START TRANSACTION", DEFAULT_ROW_LIMIT).await.unwrap();
    assert!(!db.remembered().iter().any(|s| s == "LOCK TABLES"), "{:?}", db.remembered());
    db.run("ROLLBACK; DROP DATABASE podelis_tlocks", DEFAULT_ROW_LIMIT).await.unwrap();
}

/// `d` on a table: MySQL's own SHOW CREATE TABLE, and each key's rules.
#[tokio::test]
async fn live_mysql_table_ddl_and_key_rules() {
    let Some((db, _)) = own_live_db("podelis_ddl").await else { return };
    db.run(
        "CREATE TABLE users (id INT PRIMARY KEY); \
         CREATE TABLE orders (id INT PRIMARY KEY, user_id INT, total DECIMAL(10,2) NOT NULL DEFAULT 0 COMMENT 'VAT in', \
           CONSTRAINT orders_user FOREIGN KEY (user_id) REFERENCES users (id) ON DELETE CASCADE ON UPDATE SET NULL) \
           COMMENT 'One row per order'; \
         CREATE TABLE plain (id INT, user_id INT, FOREIGN KEY (user_id) REFERENCES users (id))",
        DEFAULT_ROW_LIMIT,
    )
    .await
    .unwrap();
    let details = db.table_details("podelis_ddl", "orders").await.unwrap();
    let fk = details.foreign_keys.first().expect("the foreign key");
    assert_eq!((fk.on_delete.as_deref(), fk.on_update.as_deref()), (Some("CASCADE"), Some("SET NULL")));
    let ddl = db.table_ddl("podelis_ddl", "orders").await.unwrap().expect("SHOW CREATE TABLE");
    for part in ["CREATE TABLE `orders`", "ON DELETE CASCADE ON UPDATE SET NULL", "COMMENT 'VAT in'", "ENGINE="] {
        assert!(ddl.contains(part), "{part}\n\nin\n\n{ddl}");
    }
    // No rule said: none shown (NO ACTION, or RESTRICT as the server says it).
    let plain = db.table_details("podelis_ddl", "plain").await.unwrap();
    let fk = plain.foreign_keys.first().expect("its foreign key");
    assert!(fk.on_delete.as_deref().is_none_or(|r| r == "RESTRICT"), "{:?}", fk.on_delete);
    // Its time limit asked on a connection of its own: none in the pool
    // keeps it.
    for _ in 0..3 {
        db.table_ddl("podelis_ddl", "orders").await.unwrap();
    }
    let Pool::MySql(p) = &db.0.pool else { unreachable!() };
    let mut held = Vec::new();
    for _ in 0..p.size() {
        let mut c = p.acquire().await.unwrap();
        let (limit,): (u64,) = sqlx::query_as("SELECT @@SESSION.lock_wait_timeout").fetch_one(&mut *c).await.unwrap();
        assert_ne!(limit, 5, "a pooled connection kept the DDL's lock wait");
        held.push(c);
    }
    db.run("DROP DATABASE podelis_ddl", DEFAULT_ROW_LIMIT).await.unwrap();
}

/// Dates and times as the server writes them: a TIMESTAMP in the session's
/// `time_zone` (stored as UTC, shown as the zone set now), a DATETIME as
/// written, fractions as declared; on a run and a stream alike.
#[tokio::test]
async fn live_mysql_dates_in_the_sessions_zone() {
    let Some((db, _)) = own_live_db("podelis_dates").await else { return };
    db.run("DROP TABLE IF EXISTS dated", 1).await.unwrap();
    db.run("CREATE TABLE dated (ts TIMESTAMP(3) NULL, dt DATETIME, d DATE, t TIME)", 1).await.unwrap();
    db.run("SET time_zone = '+00:00'", 1).await.unwrap();
    db.run("INSERT INTO dated VALUES ('2026-01-01 00:00:00.5', '2026-01-01 00:00:00', '2026-02-28', '23:59:59')", 1)
        .await
        .unwrap();
    db.run("SET time_zone = '+09:00'", 1).await.unwrap();
    let sql = "SELECT ts, dt, d, t FROM dated";
    let row =
        vec![Some("2026-01-01 09:00:00.500"), Some("2026-01-01 00:00:00"), Some("2026-02-28"), Some("23:59:59")];
    assert_eq!(cells(&db.run(sql, 1).await.unwrap()), vec![row.clone()], "a run");
    let (o, _) = db.run_streaming(sql, 10).await.unwrap();
    assert_eq!(cells(&o), vec![row], "a stream");
    db.run("DROP TABLE dated", 1).await.unwrap();
}

/// Connecting with no database given: none's in use (`DATABASE()` is
/// NULL), no tables are listed, and the server's databases are, to pick.
#[tokio::test]
async fn live_mysql_without_a_database() {
    let Some(params) = live_params() else { return };
    let db = Database::connect(ConnectParams { database: String::new(), ..params }).await.expect("connect");
    assert_eq!(cells(&db.run("SELECT DATABASE()", 1).await.unwrap()), vec![vec![None]]);
    assert!(db.tables(false).await.unwrap().is_empty(), "no tables without a database");
    let databases = db.databases().await.unwrap().expect("a server's databases");
    assert!(databases.iter().any(|d| d == "mysql"), "{databases:?}");
}

/// Savepoints in the user's own script: a ROLLBACK TO keeps the
/// transaction open, and its rows before the savepoint; RELEASE too.
#[tokio::test]
async fn live_mysql_savepoints() {
    let Some((db, _)) = own_live_db("podelis_savepoints").await else { return };
    db.run("DROP TABLE IF EXISTS sp_t; CREATE TABLE sp_t (x int)", 1).await.unwrap();
    db.run("BEGIN; INSERT INTO sp_t VALUES (1); SAVEPOINT a; INSERT INTO sp_t VALUES (2); ROLLBACK TO SAVEPOINT a", 1)
        .await
        .unwrap();
    assert!(db.in_transaction(), "still open after ROLLBACK TO");
    db.run("SAVEPOINT b; RELEASE SAVEPOINT b", 1).await.unwrap();
    assert!(db.in_transaction(), "still open after RELEASE");
    assert_eq!(cells(&db.run("COMMIT; SELECT COUNT(*) FROM sp_t", 1).await.unwrap()), vec![vec![Some("1")]]);
    assert!(!db.in_transaction());
    db.run("DROP TABLE sp_t", 1).await.unwrap();
}

/// An XA transaction is the session's from XA START (a write in it isn't
/// committed: what's said of an open transaction is), until it's prepared
/// (it outlives the session then), committed or rolled back.
#[tokio::test]
async fn live_mysql_xa_transactions_are_seen() {
    let Some((db, params)) = own_live_db("podelis_xa").await else { return };
    db.run("DROP TABLE IF EXISTS xa_t; CREATE TABLE xa_t (x int)", 1).await.unwrap();
    db.run("XA START 'podelis_xa1'; INSERT INTO xa_t VALUES (1)", 1).await.unwrap();
    assert!(db.in_transaction(), "open from XA START");
    db.run("XA END 'podelis_xa1'", 1).await.unwrap();
    assert!(db.in_transaction(), "still the session's after XA END");
    db.run("XA PREPARE 'podelis_xa1'", 1).await.unwrap();
    assert!(!db.in_transaction(), "prepared: no longer the session's");
    let other = Database::connect(params).await.unwrap();
    assert_eq!(cells(&other.run("SELECT COUNT(*) FROM xa_t", 1).await.unwrap()), vec![vec![Some("0")]]);
    db.run("XA COMMIT 'podelis_xa1'", 1).await.unwrap();
    assert_eq!(cells(&other.run("SELECT COUNT(*) FROM xa_t", 1).await.unwrap()), vec![vec![Some("1")]]);
    db.run("XA START 'podelis_xa2'; INSERT INTO xa_t VALUES (2); XA END 'podelis_xa2'", 1).await.unwrap();
    assert!(db.in_transaction());
    db.run("XA ROLLBACK 'podelis_xa2'", 1).await.unwrap();
    assert!(!db.in_transaction(), "rolled back");
    db.run("DROP TABLE xa_t", 1).await.unwrap();
}

/// A partitioned table is one table to MySQL: listed once, not a view, its
/// partitions not listed as tables of their own.
#[tokio::test]
async fn live_mysql_a_partitioned_table_is_listed_once() {
    let Some((db, _)) = own_live_db("podelis_parted").await else { return };
    db.run(
        "DROP TABLE IF EXISTS parted; CREATE TABLE parted (id int, y int) PARTITION BY RANGE (y) \
         (PARTITION p2025 VALUES LESS THAN (2026), PARTITION pmax VALUES LESS THAN MAXVALUE)",
        1,
    )
    .await
    .unwrap();
    let tables = db.tables(false).await.unwrap();
    let parted: Vec<_> = tables.iter().filter(|t| t.name.starts_with("parted") || t.name.starts_with('p')).collect();
    assert_eq!(parted.len(), 1, "{tables:?}");
    assert_eq!((parted[0].name.as_str(), parted[0].is_view, &parted[0].partition_of), ("parted", false, &None));
    db.run("DROP TABLE parted", 1).await.unwrap();
}

/// A user without privileges: a table refused in the server's words (the
/// user and the table named), no tables listed, only the databases it may
/// see.
#[tokio::test]
async fn live_mysql_a_refused_permission_is_said() {
    let Some((db, params)) = own_live_db("podelis_refused").await else { return };
    db.run("DROP TABLE IF EXISTS kept; CREATE TABLE kept (x int)", 1).await.unwrap();
    db.run("DROP USER IF EXISTS 'podelis_noperm'@'%'", 1).await.unwrap();
    db.run("CREATE USER 'podelis_noperm'@'%' IDENTIFIED BY 'np'", 1).await.unwrap();
    let params =
        ConnectParams { user: "podelis_noperm".into(), password: "np".into(), database: String::new(), ..params };
    let refused = Database::connect(params).await.expect("a user without privileges logs in");
    let err = refused.run("SELECT * FROM podelis_refused.kept", 1).await.unwrap_err();
    let said = crate::db::error_message(&err);
    assert!(said.contains("denied") && said.contains("podelis_noperm") && said.contains("kept"), "{said}");
    assert!(refused.tables(false).await.unwrap().is_empty());
    let databases = refused.databases().await.unwrap().unwrap_or_default();
    assert!(!databases.iter().any(|d| d == "podelis_refused"), "{databases:?}");
    refused.close().await;
    db.run("DROP USER 'podelis_noperm'@'%'", 1).await.unwrap();
    db.run("DROP TABLE kept", 1).await.unwrap();
}

/// The server says whether a transaction is open, past what ran: a write
/// with autocommit off opens one, DDL commits it, a procedure's own COMMIT
/// ends it, and asking opens none.
#[tokio::test]
async fn live_mysql_transaction_state_is_the_servers() {
    let Some((db, _)) = own_live_db("podelis_txn_state").await else { return };
    let state = || db.transaction_state();
    db.run(
        "DROP TABLE IF EXISTS ts; CREATE TABLE ts (x INT) ENGINE=InnoDB; \
         DROP PROCEDURE IF EXISTS ts_commit; \
         CREATE PROCEDURE ts_commit() BEGIN INSERT INTO ts VALUES (9); COMMIT; END",
        1,
    )
    .await
    .unwrap();
    assert_eq!(state().await, Some(TxnState::Idle));
    db.run("START TRANSACTION", 1).await.unwrap();
    assert_eq!(state().await, Some(TxnState::Open));
    db.run("COMMIT", 1).await.unwrap();
    assert_eq!(state().await, Some(TxnState::Idle));

    db.run("SET autocommit = 0", 1).await.unwrap();
    assert_eq!(state().await, Some(TxnState::Idle), "asking opens none");
    db.run("INSERT INTO ts VALUES (1)", 1).await.unwrap();
    assert_eq!(state().await, Some(TxnState::Open), "a write with autocommit off opens one");
    db.run("CREATE TABLE ts2 (x INT)", 1).await.unwrap();
    assert_eq!(state().await, Some(TxnState::Idle), "DDL commits it");
    db.run("SET autocommit = 1", 1).await.unwrap();

    // DDL commits before it runs, so even a failing one ends it: the error
    // brings no status, and the server is asked again.
    db.run("BEGIN; INSERT INTO ts VALUES (5)", 1).await.unwrap();
    assert!(db.run("CREATE TABLE ts (x INT)", 1).await.is_err());
    assert_eq!(state().await, Some(TxnState::Idle), "the failing DDL committed it");
    db.run("DELETE FROM ts WHERE x = 5", 1).await.unwrap();

    // ROW_COUNT() is the run's, after asking.
    db.run("INSERT INTO ts VALUES (7), (8)", 1).await.unwrap();
    assert_eq!(state().await, Some(TxnState::Idle));
    assert_eq!(cells(&db.run("SELECT ROW_COUNT()", 1).await.unwrap()), vec![vec![Some("2")]]);
    db.run("DELETE FROM ts WHERE x IN (7, 8)", 1).await.unwrap();

    db.run("BEGIN; INSERT INTO ts VALUES (2)", 1).await.unwrap();
    db.run("CALL ts_commit()", 1).await.unwrap();
    assert_eq!(state().await, Some(TxnState::Idle), "the procedure's COMMIT ended it");
    assert_eq!(cells(&db.run("SELECT COUNT(*) FROM ts", 1).await.unwrap()), vec![vec![Some("3")]]);

    // A streamed read with autocommit off opens one, said once it ends.
    db.run("SET autocommit = 0", 1).await.unwrap();
    let (_, stream) = db.run_streaming("SELECT x FROM ts", 1).await.unwrap();
    let stream = stream.expect("more than a page");
    while !stream.next_page(1).await.unwrap().done {}
    assert_eq!(state().await, Some(TxnState::Open), "the read opened one");
    db.run("ROLLBACK; SET autocommit = 1", 1).await.unwrap();
    db.run("DROP PROCEDURE ts_commit; DROP TABLE ts, ts2", 1).await.unwrap();
}

/// Behind ProxySQL, a ping's answered by the proxy with its own status
/// (open still, after a failing DDL committed on the server): so after an
/// error the state isn't known there, and what ran says it. After a run
/// that went through, the server's own status is.
#[tokio::test]
async fn live_transaction_state_after_an_error_behind_proxysql() {
    let Some(params) = server_params(Engine::MySql, "PODELIS_TEST_PROXYSQL", "app") else { return };
    let Some(server) = live_db(Engine::MySql).await else { return };
    server
        .run("CREATE DATABASE IF NOT EXISTS podelis_proxy_txn; CREATE TABLE IF NOT EXISTS podelis_proxy_txn.t (x int) ENGINE=InnoDB", 1)
        .await
        .unwrap();
    let db = Database::connect(params).await.expect("connect through ProxySQL");
    db.run("BEGIN; INSERT INTO podelis_proxy_txn.t VALUES (1)", 1).await.unwrap();
    assert_eq!(db.transaction_state().await, Some(TxnState::Open));
    assert!(db.run("SELECT * FROM podelis_proxy_txn.nowhere", 1).await.is_err());
    assert_eq!(db.transaction_state().await, None, "not known after an error");
    assert!(db.run("CREATE TABLE podelis_proxy_txn.t (x int)", 1).await.is_err());
    assert_eq!(db.transaction_state().await, None, "nor after this one, which committed it");
    db.run("SELECT 1", 1).await.unwrap();
    assert_eq!(db.transaction_state().await, Some(TxnState::Idle), "the server's word again");
    db.close().await;
    server.run("DROP DATABASE podelis_proxy_txn", 1).await.unwrap();
}

/// The navigator's MySQL objects beyond tables: a view, a generated
/// column marked virtual or stored, the collations the database uses (a
/// column's own among them, `d` saying what uses it), and the server's
/// accounts with their grants.
#[tokio::test]
async fn live_mysql_lists_views_generated_columns_collations_and_users() {
    let Some((db, _)) = own_live_db("podelis_objects").await else { return };
    db.run(
        "CREATE TABLE order_lines (id INT PRIMARY KEY, price INT, qty INT,
                             total INT AS (price * qty) VIRTUAL, kept INT AS (price + 1) STORED,
                             code VARCHAR(10) COLLATE latin1_bin);
         CREATE VIEW dear AS SELECT id FROM order_lines WHERE price > 10;
         DROP USER IF EXISTS 'podelis_reader'@'%', 'podelis_o''brien'@'%', 'podelis_bs\\\\'@'%';
         CREATE USER 'podelis_reader'@'%' IDENTIFIED BY 'x';
         CREATE USER 'podelis_o''brien'@'%' IDENTIFIED BY 'x';
         CREATE USER 'podelis_bs\\\\'@'%' IDENTIFIED BY 'x';
         GRANT SELECT ON podelis_objects.* TO 'podelis_reader'@'%'",
        1,
    )
    .await
    .unwrap();
    let catalog = db.catalog(false).await.unwrap();
    let view = catalog.iter().find(|(t, _)| t.name == "dear").expect("the view");
    assert!(view.0.is_view);
    let (_, columns) = catalog.iter().find(|(t, _)| t.name == "order_lines").expect("the table");
    let generated = |name: &str| columns.iter().find(|c| c.name == name).and_then(|c| c.generated.clone());
    assert_eq!(generated("total").as_deref(), Some("virtual"));
    assert_eq!(generated("kept").as_deref(), Some("stored"));
    assert_eq!(generated("price"), None);
    assert!(columns.iter().find(|c| c.name == "id").is_some_and(|c| c.primary_key));

    let objects = db.routines().await.unwrap();
    let collation = objects.iter().find(|o| o.kind == "collation" && o.name == "latin1_bin").expect("the column's");
    let said = db.routine_definition(collation).await.unwrap();
    assert!(said.contains("character set latin1") && said.contains("order_lines.code"), "{said}");
    let user = objects.iter().find(|o| o.kind == "user" && o.name == "podelis_reader@%").expect("the account");
    assert_eq!(user.sql_name(Engine::MySql), "'podelis_reader'@'%'");
    let grants = db.routine_definition(user).await.unwrap();
    assert!(grants.contains("GRANT SELECT ON `podelis_objects`.*"), "{grants}");
    // A quote in the name: quoted as SQL's strings are, whatever the mode.
    let quoted = objects.iter().find(|o| o.kind == "user" && o.name == "podelis_o'brien@%").expect("the account");
    assert_eq!(quoted.sql_name(Engine::MySql), "'podelis_o''brien'@'%'");
    let grants = db.routine_definition(quoted).await.unwrap();
    assert!(grants.contains("GRANT USAGE"), "{grants}");
    // The database's own default (MariaDB 11.4's named in full,
    // `utf8mb4_uca1400_ai_ci`).
    let default = objects.iter().find(|o| o.kind == "collation" && o.name != "latin1_bin").expect("the default");
    let said = db.routine_definition(default).await.unwrap();
    assert!(said.contains("the default of the database podelis_objects"), "{said}");
    // A backslash in it: quoted as the server's mode reads strings.
    let slashed = objects.iter().find(|o| o.kind == "user" && o.name == "podelis_bs\\@%").expect("the account");
    let grants = db.routine_definition(slashed).await.unwrap();
    assert!(grants.contains("GRANT USAGE"), "{grants}");
    db.run("DROP USER 'podelis_reader'@'%', 'podelis_o''brien'@'%', 'podelis_bs\\\\'@'%'", 1).await.unwrap();
}

/// Behind an address whose connections land on different servers (a load
/// balancer, a cluster; `PODELIS_TEST_MYSQL_LB_PORT`, round-robin over
/// two): the session's query is cancelled on its own server, and a check
/// finds the session there, not "gone" because another server hasn't it.
#[tokio::test]
async fn live_mysql_behind_a_balancer_cancels_on_the_sessions_server() {
    let Some(params) = server_params(Engine::MySql, "PODELIS_TEST_MYSQL_LB", "root") else { return };
    let db = Database::connect(params).await.expect("connect");
    let slow = db.clone();
    let run = tokio::spawn(async move { slow.run("SELECT SLEEP(20)", 1).await });
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    for _ in 0..4 {
        assert_eq!(db.own_session().await.unwrap(), Some(crate::db::activity::OwnSession::Busy));
    }
    let asked = std::time::Instant::now();
    db.cancel().await.expect("the cancel reached the session's server");
    let _ = tokio::time::timeout(std::time::Duration::from_secs(5), run).await.expect("stopped at once");
    assert!(asked.elapsed() < std::time::Duration::from_secs(5));
    assert_eq!(db.run("SELECT 1", 1).await.unwrap().rows[0][0].as_deref(), Some("1"));
    // The running-queries window: its list is the session's server's, and
    // a query stopped from it is stopped there.
    let slow = db.clone();
    let run = tokio::spawn(async move { slow.run("SELECT SLEEP(20)", 1).await });
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let own = db.activity().await.unwrap().into_iter().find(|a| a.own).expect("its own session listed");
    let asked = std::time::Instant::now();
    db.stop_session(own.id, false).await.expect("stopped on its server");
    let _ = tokio::time::timeout(std::time::Duration::from_secs(5), run).await.expect("stopped at once");
    assert!(asked.elapsed() < std::time::Duration::from_secs(5));
}
