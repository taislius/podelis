use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use futures_util::TryStreamExt;
use serde::{Deserialize, Serialize};
use tokio::io::AsyncReadExt;
use tokio::process::{Child, Command};
use tokio::sync::{mpsc, oneshot, watch};

// The engines (`Engine`, `Engine::ALL`, `Pool`, `Session`, their modules
// and `on_engine!` / `on_driver!` / `on_pool!` / `on_session!`), found by
// build.rs.
include!(concat!(env!("OUT_DIR"), "/engines.rs"));

mod activity;
pub mod agent_constraints;
mod backend;
mod catalog;
mod details;
mod diagnose;
mod dialect;
mod errors;
mod info;
pub(crate) use info::LOAD_SERVER_LIMIT;
pub use info::LOAD_WAIT;
pub mod keychain;
mod options;
pub mod password_command;
pub mod passwords;
mod run;
pub mod server;
mod session_memory;
mod supervisor;
use supervisor::SessionFuture;
pub mod services;
#[cfg(any(test, feature = "test-support"))]
pub mod tests;
mod tunnel;
mod types;
#[cfg(feature = "via-sqlx")]
mod via_sqlx;

pub use activity::{Activity, OwnSession, SessionId, SlowStatement};
pub use backend::{Backend, Capabilities, ContainerLogin, ContainerSecret, Transactions};
pub use details::{CheckInfo, Comment, ForeignKey, IndexInfo, Link, RoutineInfo, TableDetails, fk_rule};
pub use diagnose::{Step, StepState, diagnose, is_auth_failure, report, with_hint};
#[cfg(any(test, feature = "test-support"))]
pub use dialect::PlanNote;
pub use dialect::{LexerRules, Plan, SqlDialect, TxEnd, human_bytes, human_rows};
pub use errors::{
    CheckOutcome, ErrorPos, error_details, error_message, error_position, is_broken, is_link_failure, is_no_answer,
    is_reconnected, is_unreachable, missing_feature, sql_literal, value_literal,
};
pub use options::{AgentAccess, ConnectParams, ConnectionMode, PasswordSource, SslMode, TlsFiles, TxMode};
pub use run::RunError;
pub use supervisor::{CHECK_WITHIN, Health, HealthState, LOST_CHECKS, lost_wait};
use tunnel::{Tunnel, open_tunnel};
pub use types::kind as type_kind;
pub use types::{TypeKind, same_type, translate_type};

/// Default for the rows kept in memory per result set. Rows beyond the limit
/// are still read from the server (so multi-statement scripts run to
/// completion) but only counted.
pub const DEFAULT_ROW_LIMIT: usize = 1000;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// How long a connection of the pool's (not the session's) waits in it
/// before it's closed.
const POOL_IDLE: Duration = Duration::from_secs(60);

/// Which server session a session connection is, and how its query is
/// stopped.
#[derive(Clone, Copy, Debug)]
pub(in crate::db) struct BackendId {
    pub(in crate::db) id: i64,
    /// Behind ProxySQL: a cancel sent over another connection may reach
    /// another ProxySQL behind the same address (a load balancer's), which
    /// says it's done without stopping anything, or stops another session
    /// of the same user that has the same number there. The session's own
    /// ProxySQL stops its query when the session ends.
    pub(in crate::db) ended_to_cancel: bool,
    /// Which server it's on, where its engine can tell (a hash of what
    /// names the server): behind an address whose connections land on
    /// different servers (a load balancer, a cluster), a cancel or a check
    /// over another connection must reach this one, not another that may
    /// have a session of the same id.
    pub(in crate::db) server: Option<u64>,
}

impl From<i64> for BackendId {
    fn from(id: i64) -> Self {
        BackendId { id, ended_to_cancel: false, server: None }
    }
}

#[derive(Clone)]
pub struct Database(Arc<Inner>);

/// A connection's identity (`Database::identity`), not keeping it open.
#[derive(Clone, Debug)]
pub struct DatabaseId(std::sync::Weak<Inner>);

impl DatabaseId {
    /// Whether it's `db`'s.
    pub fn is(&self, db: &Database) -> bool {
        std::ptr::eq(self.0.as_ptr(), Arc::as_ptr(&db.0))
    }

    /// Whether its connection is still held by anything.
    pub fn is_open(&self) -> bool {
        self.0.strong_count() > 0
    }
}

struct Inner {
    engine: Engine,
    pool: Pool,
    /// The task that owns the connection user queries run on (one
    /// connection: session state, `SET`, `BEGIN`, temp tables, survives
    /// between runs), and runs what's asked of it in turn.
    supervisor: supervisor::Handle,
    /// Server-side id of the session connection, used to cancel its query.
    /// and whether its query is stopped by ending the session instead
    /// (`BackendId::ended_to_cancel`): the two read together, never one
    /// session's id with another's way.
    backend: std::sync::Mutex<BackendId>,
    /// SQLite has no server to ask: cancelling sets this, and the
    /// connection's progress handler stops the query when it sees it.
    interrupt: Arc<AtomicBool>,
    /// Keeps the SSH tunnel process alive; killed when dropped.
    _tunnel: Option<Tunnel>,
    /// The server's version string, e.g. "16.2".
    version: String,
    /// The session's `sql_mode` (MySQL), refreshed with the catalog.
    sql_mode: std::sync::Mutex<String>,
    /// Why TLS failed when SSL mode `prefer` fell back to no encryption.
    tls_failed: Option<String>,
    /// The session's settings were changed (`USE`, `SET`…): another
    /// connection wouldn't see the same, so nothing runs aside.
    session_changed: AtomicBool,
    /// The session was given up on mid-call (no answer: a dropped VPN, a
    /// dead link): its connection is in an unknown state, so the next run
    /// opens a new one first.
    stale: AtomicBool,
    /// The database lives in the session itself (SQLite's `:memory:`): a
    /// new session would be an empty database, so it's never replaced.
    owns_data: bool,
    /// The reconnects whoever runs (the app, a run's own error) was told of:
    /// one beyond them (a check reopened the session while nothing ran) and
    /// the next run isn't sent, so nothing lands on a new session unsaid.
    told_reconnects: std::sync::atomic::AtomicU64,
    /// What the user's statements changed on the session, said as gone
    /// after a reconnect (each engine's `session.rs` says what).
    memory: std::sync::Mutex<session_memory::SessionMemory>,
    /// Notices from runs, until the app takes them (`take_notices`).
    notices: std::sync::Mutex<Vec<String>>,
    /// When a check last asked which server session answers (a statement,
    /// unlike the check's protocol ping: not every time).
    server_session_checked: std::sync::Mutex<Option<Instant>>,
    /// The server's address, its TCP host (or a Unix socket's path, as the
    /// form gives it) and port, for its engine to check it answers before
    /// a new connection is made for a session or a cancel
    /// (`connect::check_reach`). None for a file or an SSH tunnel (its end
    /// is this machine).
    address: Option<(String, u16)>,
    /// The hosted service it's on, if one (`services`): its own schemas are
    /// system ones.
    service: Option<&'static dyn services::Service>,
    /// A connection its engine keeps beside the pool (MySQL's on the
    /// session's server, where the address spreads connections over
    /// several: found once, not again for every check).
    kept: std::sync::Mutex<Option<Box<dyn std::any::Any + Send>>>,
    /// The user's statement, one that may change something (not only
    /// reads), is on its way and its answer not in yet: given up on now,
    /// what it did isn't known (`abandon_session`).
    in_flight: AtomicBool,
}

/// Transaction state of the session connection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TxnState {
    #[default]
    Idle,
    Open,
    /// An error happened inside the transaction; only ROLLBACK works now.
    Aborted,
}

#[derive(Debug, Default)]
pub struct QueryOutcome {
    pub columns: Vec<String>,
    /// The server's type name for each column (may be empty if unknown).
    pub column_types: Vec<String>,
    /// `None` is SQL `NULL`.
    pub rows: Vec<Vec<Option<String>>>,
    /// Rows the statement returned, including any beyond the row limit.
    pub total_rows: u64,
    pub rows_affected: Option<u64>,
    pub statements: usize,
    pub elapsed: Duration,
    /// Earlier statements of the script that also returned rows, in order
    /// (this result is the last statement that did).
    pub earlier: Vec<QueryOutcome>,
    /// Which statement of the script produced this result (1-based; 0 when
    /// unknown).
    pub statement: usize,
    /// What the server said beside the results (PostgreSQL's notices:
    /// `RAISE NOTICE`, a DDL's NOTICE), as "SEVERITY: message".
    pub notices: Vec<String>,
}

impl QueryOutcome {
    pub fn truncated(&self) -> bool {
        self.total_rows > self.rows.len() as u64
    }
}

/// One statement's result while a script is being read.
#[derive(Default)]
struct StatementResult {
    /// (name, type name) per column.
    columns: Option<Vec<(String, String)>>,
    rows: Vec<Vec<Option<String>>>,
    total_rows: u64,
    rows_affected: u64,
}

/// More rows of a streamed result.
pub struct Page {
    pub rows: Vec<Vec<Option<String>>>,
    /// No rows remain.
    pub done: bool,
}

type PageRequest = (usize, oneshot::Sender<Result<Page, String>>);

/// Fetches further pages of a [`Database::run_streaming`] result. Cheap to
/// clone; the query is cancelled once every clone is dropped.
#[derive(Clone)]
pub struct RowStream {
    tx: mpsc::Sender<PageRequest>,
    /// The connection itself broke, rather than the server saying no: an
    /// error's text no longer tells.
    broken: Arc<AtomicBool>,
}

impl std::fmt::Debug for RowStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RowStream")
    }
}

impl RowStream {
    /// Whether the last page's error was the connection breaking.
    pub fn broke(&self) -> bool {
        self.broken.load(Ordering::SeqCst)
    }

    pub async fn next_page(&self, rows: usize) -> Result<Page, String> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.tx.send((rows, reply_tx)).await.map_err(|_| "the query was closed".to_string())?;
        reply_rx.await.map_err(|_| "the query was closed".to_string())?
    }
}

/// A row as a driver streams it: its cells as text, and the columns with
/// the first row.
struct FetchedRow {
    columns: Option<Vec<(String, String)>>,
    cells: Vec<Option<String>>,
}

/// One statement's rows as a driver streams them (`driver::fetch`).
type Rows<'c> = futures_util::stream::BoxStream<'c, Result<FetchedRow>>;

/// A stream's first page: its columns, rows, whether that's all, and the
/// notices that came before them (only when it's all: else they wait).
type FirstPage = (Option<Vec<(String, String)>>, Vec<Vec<Option<String>>>, bool, Vec<String>);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TableInfo {
    pub schema: String,
    pub name: String,
    pub is_view: bool,
    /// The server's row-count estimate, if it keeps one.
    pub rows: Option<i64>,
    /// Its size on disk with its indexes, in bytes: an estimate (Postgres
    /// as of the last VACUUM/ANALYZE), and none for SQLite.
    pub bytes: Option<i64>,
    /// Part of the database's own catalog (`pg_catalog`, `sqlite_schema`…).
    pub system: bool,
    /// The table it's a partition of (Postgres): its rows are the
    /// parent's too, so queries read the parent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partition_of: Option<(String, String)>,
    /// A materialized view (PostgreSQL): a view whose rows are kept.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub materialized: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ColumnInfo {
    pub name: String,
    pub data_type: String,
    pub nullable: bool,
    pub primary_key: bool,
    /// A generated column, how its value is kept: "virtual" (worked out
    /// when read) or "stored".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generated: Option<String>,
}

/// Why a connection to a server failed, in a user's words.
fn io_reason(e: &std::io::Error) -> String {
    errors::io_words(e)
}

/// `host:port` as written in messages (an IPv6 address in brackets).
fn address_text(host: &str, port: u16) -> String {
    if host.contains(':') { format!("[{host}]:{port}") } else { format!("{host}:{port}") }
}

/// How long a server's address has to answer `reach`.
const REACH_TIMEOUT: Duration = Duration::from_secs(3);

/// Whether something answers at `host:port` (a TCP connection, closed at
/// once): the reason in words when not (no such host, refused, no route,
/// no answer), which a pool would only report as a timeout.
pub(super) async fn reach(host: &str, port: u16) -> Result<()> {
    let at = address_text(host, port);
    let unreachable = |why: String| unreachable_at(&at, why);
    let addrs: Vec<std::net::SocketAddr> =
        match tokio::time::timeout(REACH_TIMEOUT, tokio::net::lookup_host((host, port))).await {
            Ok(Ok(addrs)) => addrs.collect(),
            // (`diagnose::hint` adds what to do about each.)
            Ok(Err(_)) => return Err(unreachable("no such host".into())),
            Err(_) => return Err(unreachable("its name didn't resolve in time (DNS)".into())),
        };
    match tokio::time::timeout(REACH_TIMEOUT, tokio::net::TcpStream::connect(&addrs[..])).await {
        Ok(Ok(_)) => Ok(()),
        Ok(Err(e)) => Err(unreachable(io_reason(&e))),
        Err(_) => Err(unreachable(format!("no answer: timed out after {} s", REACH_TIMEOUT.as_secs()))),
    }
}

/// "can't reach `at`: why", as an error the app takes for a server that's
/// away (`Unreachable`): retried, the connection said lost.
pub(super) fn unreachable_at(at: &str, why: impl std::fmt::Display) -> anyhow::Error {
    anyhow::Error::new(errors::Unreachable(format!("can't reach {at}: {why}")))
}

/// Why a connection over the Unix socket `target` failed, from the
/// operating system's error, in words. Only a server that isn't there (no
/// socket, nothing answering on it) is `Unreachable`, retried; not being
/// allowed in, a file where a folder was wanted, or a server too busy to
/// take it, aren't. `given_as`: how the engine's socket is given.
pub(super) fn socket_trouble(target: &str, given_as: Option<&str>, e: &std::io::Error) -> anyhow::Error {
    use std::io::ErrorKind as K;
    let not_a_folder = |file: &std::path::Path| match given_as {
        Some(how) => anyhow::anyhow!("{} is a file, not a folder: {how}", file.display()),
        None => anyhow::anyhow!("{} is a file, not a folder", file.display()),
    };
    // The nearest folder on the way that's missing, or a file, or not to
    // be looked in.
    let folder_trouble = || {
        let mut at = std::path::Path::new(target).parent();
        while let Some(folder) = at {
            match std::fs::metadata(folder) {
                Ok(m) if m.is_dir() => return None,
                Ok(_) => return Some(not_a_folder(folder)),
                Err(e) if e.kind() == K::PermissionDenied => {
                    return Some(anyhow::anyhow!("not allowed to look in {}", folder.display()));
                }
                // A file further up: found there.
                Err(e) if e.kind() == K::NotADirectory => at = folder.parent(),
                Err(_) => {
                    // Missing: said for the first missing one from the top.
                    let parent = folder.parent().filter(|p| !p.exists());
                    if parent.is_none() {
                        return Some(unreachable_at(target, format!("there's no folder {}", folder.display())));
                    }
                    at = parent;
                }
            }
        }
        None
    };
    match e.kind() {
        K::NotFound | K::NotADirectory => folder_trouble().unwrap_or_else(|| {
            unreachable_at(target, "no socket there (is the server running, and is that its socket?)")
        }),
        K::ConnectionRefused => unreachable_at(target, "nothing answers on the socket (the server isn't running)"),
        K::PermissionDenied => folder_trouble().unwrap_or_else(|| {
            anyhow::anyhow!(
                "not allowed to open {target}: the socket's permissions or group (or its folder's) don't let this \
                 user in"
            )
        }),
        K::WouldBlock => anyhow::anyhow!("{target} is too busy to take a connection (its queue is full): try again"),
        _ if errors::is_unreachable_io(e) => unreachable_at(target, io_reason(e)),
        _ => anyhow::anyhow!("couldn't connect over {target}: {}", io_reason(e)),
    }
}

/// Whether a server answers on its Unix socket (`path` as the form gives
/// it): the socket checked, or why not (`socket_trouble`). A bare
/// connection, closed at once, before connecting and before a cancel or a
/// reopen, for every engine: MySQL counts it as an aborted connection
/// (logged only at its most verbose), but blocks no host for one over a
/// socket.
pub(super) async fn socket_check(engine: Engine, path: &str, port: u16) -> Result<String> {
    let backend = engine.backend();
    let target = backend.socket_file(path, port);
    match tokio::time::timeout(REACH_TIMEOUT, tokio::net::UnixStream::connect(&target)).await {
        Ok(Ok(_)) => Ok(target),
        Ok(Err(e)) => Err(socket_trouble(&target, backend.socket_given_as(), &e)),
        Err(_) => Err(unreachable_at(&target, format!("no answer: timed out after {} s", REACH_TIMEOUT.as_secs()))),
    }
}

impl Database {
    /// Checks the server's address answers before a new connection is
    /// made for it after something went wrong: reopening the session,
    /// cancelling. There a server that's down fails at once, with why.
    async fn check_reach(&self) -> Result<()> {
        on_driver!(self.0.engine, engine::connect::check_reach(self).await)
    }

    pub async fn connect(params: ConnectParams) -> Result<Self> {
        // TLS's crypto, chosen before any TLS: a build with MongoDB has
        // ring beside aws-lc-rs, and rustls panics rather than pick one.
        static CRYPTO: std::sync::Once = std::sync::Once::new();
        CRYPTO.call_once(|| drop(rustls::crypto::aws_lc_rs::default_provider().install_default()));
        if !params.engine.built() {
            anyhow::bail!(
                "this Podėlis was built without {} (its Cargo feature is off; see `cargo build --features`)",
                params.engine.label()
            );
        }
        let mut params = params.with_password().await?;
        // An IPv6 address may come in brackets; a file path is used as given.
        let mut host = if params.engine.is_file_based() {
            params.host.trim().to_string()
        } else {
            params.host.trim().trim_start_matches('[').trim_end_matches(']').to_string()
        };
        let mut port = params.port;
        // A hosted service's own rules (Supabase's TLS, its pooler).
        let service = services::serving(params.engine, &host);
        if let Some(service) = service {
            if let Some(why) = service.refused(&host, port) {
                anyhow::bail!(why);
            }
            if service.requires_tls() && params.ssl_mode == SslMode::Prefer {
                params.ssl_mode = SslMode::Require;
            }
        }
        let mut tunnel = None;
        if let Some(dest) = params.ssh.as_deref().filter(|_| !params.engine.is_file_based()) {
            if host.starts_with('/') {
                anyhow::bail!("SSH tunnels need a TCP host, not a socket path");
            }
            let (t, local) = open_tunnel(dest, &host, port).await?;
            tunnel = Some(t);
            host = "127.0.0.1".to_string();
            port = local;
        }
        // The server's address, its TCP host or Unix socket (not a tunnel's
        // end on this machine): each engine checks it answers its own way
        // first (`check_before_connect`), so a server that's down says so at
        // once rather than as the pool's "timed out" 10 s later (or, over a
        // socket, as the operating system's error).
        let address = (!params.engine.is_file_based() && tunnel.is_none()).then(|| (host.clone(), port));
        if let Some((host, port)) = &address {
            on_driver!(params.engine, engine::connect::check_before_connect(host, *port).await)?;
        }
        let host = host.as_str();
        let owns_data = on_driver!(params.engine, engine::session::owns_data(host));
        let open = |params: ConnectParams| async move {
            on_driver!(params.engine, engine::connect::connect(&params, host, port).await)
        };
        // `prefer` means TLS if the server can: when it offers TLS the
        // client can't speak (an old MySQL's TLS 1.0/1.1), try without.
        let (pool, mut session, tls_failed) = match open(params.clone()).await {
            Err(e)
                if params.tls_mode() == SslMode::Prefer
                    && !host.starts_with('/')
                    && errors::tls_failure(&e).is_some() =>
            {
                let why = errors::tls_failure(&e).unwrap_or_default();
                tracing::warn!(why, "TLS failed; connecting without it (SSL mode prefer)");
                let (pool, session) = open(ConnectParams { ssl_mode: SslMode::Disable, ..params.clone() }).await?;
                (pool, session, Some(why))
            }
            result => {
                let (pool, session) = result?;
                (pool, session, None)
            }
        };
        let interrupt = Arc::new(AtomicBool::new(false));
        session.watch_interrupt(&interrupt).await?;
        let backend = session.backend_id().await?;
        let version = session.server_version().await;
        let sql_mode = session.sql_mode().await.unwrap_or_default();
        Ok(Database(Arc::new_cyclic(|this| Inner {
            engine: params.engine,
            pool,
            supervisor: supervisor::Handle::spawn(session, std::sync::Weak::clone(this)),
            backend: std::sync::Mutex::new(backend),
            interrupt,
            _tunnel: tunnel,
            version,
            sql_mode: std::sync::Mutex::new(sql_mode),
            tls_failed,
            session_changed: AtomicBool::new(false),
            stale: AtomicBool::new(false),
            owns_data,
            told_reconnects: std::sync::atomic::AtomicU64::new(0),
            memory: std::sync::Mutex::new(session_memory::SessionMemory::default()),
            notices: std::sync::Mutex::new(Vec::new()),
            server_session_checked: std::sync::Mutex::new(None),
            address,
            service,
            kept: std::sync::Mutex::new(None),
            in_flight: AtomicBool::new(false),
        })))
    }

    /// Why TLS failed, if SSL mode `prefer` connected without it.
    pub fn tls_failed(&self) -> Option<&str> {
        self.0.tls_failed.as_deref()
    }

    pub fn engine(&self) -> Engine {
        self.0.engine
    }

    /// What the server said beside the results of the runs since this was
    /// last asked (PostgreSQL's notices: `RAISE NOTICE`, a DDL's NOTICE),
    /// oldest first.
    pub fn take_notices(&self) -> Vec<String> {
        self.0.notices.lock().map(|mut n| std::mem::take(&mut *n)).unwrap_or_default()
    }

    /// Notices a run brought, kept for `take_notices`: at most
    /// `MAX_NOTICES` waiting, the newest kept.
    fn keep_notices(&self, new: Vec<String>) {
        const MAX_NOTICES: usize = 200;
        if new.is_empty() {
            return;
        }
        if let Ok(mut kept) = self.0.notices.lock() {
            kept.extend(new);
            let over = kept.len().saturating_sub(MAX_NOTICES);
            kept.drain(..over);
        }
    }

    /// The server version, e.g. "16.2" (empty if it couldn't be read).
    pub fn version(&self) -> &str {
        &self.0.version
    }

    /// How the server's version stands against what Podėlis supports.
    pub fn support(&self) -> server::Support {
        self.0.engine.backend().support(&self.0.version)
    }

    /// Which server session the connection's session is (PostgreSQL's
    /// backend pid, MySQL's connection id; 0 for SQLite): another one after
    /// a reconnect, and with it any transaction is gone.
    pub fn session_id(&self) -> SessionId {
        SessionId(self.backend().id)
    }

    /// The session connection's server-side id and how its query's
    /// stopped, as one.
    pub(in crate::db) fn backend(&self) -> BackendId {
        // Kept through a panic while it was set: never read as another's.
        *self.0.backend.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(in crate::db) fn set_backend(&self, backend: BackendId) {
        *self.0.backend.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = backend;
    }

    /// Whether `other` is this same connection (not one opened again).
    pub fn same(&self, other: &Database) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// Which connection this is, without keeping it open (its tunnel, its
    /// supervisor): for what only has to know it later.
    pub fn identity(&self) -> DatabaseId {
        DatabaseId(Arc::downgrade(&self.0))
    }

    /// The session's `sql_mode` when last read (empty for other engines).
    pub fn sql_mode(&self) -> String {
        self.0.sql_mode.lock().map(|m| m.clone()).unwrap_or_default()
    }

    /// Forgets a cancel that came when nothing was running (SQLite), so it
    /// doesn't stop the next query. Called once a query has the session.
    fn clear_interrupt(&self) {
        self.0.interrupt.store(false, Ordering::SeqCst);
    }

    /// Re-reads the session's `sql_mode`, unless a query is running on it.
    pub async fn refresh_sql_mode(&self) {
        // Taken only if free right now, at once: never waited for.
        if let Some(Ok(Some(mode))) = self.with_free_session(|session| Box::pin(session.sql_mode())).await
            && let Ok(mut current) = self.0.sql_mode.lock()
        {
            *current = mode;
        }
    }
}

/// After a query cancelled part-way (a stream dropped), its error is still
/// on its way: read here (a ping waits for it, and fails with it), so it
/// isn't the next statement's. Within seconds: a dead link is the next
/// check's to find. A ping given up on leaves its answer for the driver to
/// read before the next command (PostgreSQL's counts it; MySQL's patched
/// one too), so the session stays in step.
#[cfg(any(feature = "postgres", feature = "mysql"))]
pub(in crate::db) async fn settle_after_cancel<C: sqlx::Connection>(c: &mut C) {
    let pings = async {
        for _ in 0..3 {
            if c.ping().await.is_ok() {
                return;
            }
        }
    };
    let _ = tokio::time::timeout(Duration::from_secs(5), pings).await;
}
