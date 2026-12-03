//! Opening a mysql connection: the pool and the session connection.

#![expect(clippy::unused_async, reason = "every engine has these functions with one signature, the generated dispatch calling them alike (build.rs): some needn't wait for anything")]

use super::super::*;
use sqlx::pool::PoolConnection;
use sqlx::{Executor};
use sqlx::mysql::{MySql, MySqlConnectOptions, MySqlPoolOptions, MySqlSslMode};
use super::DriverConnection;

pub(in crate::db) async fn connect(params: &ConnectParams, host: &str, port: u16) -> Result<(Pool, Session)> {
    // sqlx adds PIPES_AS_CONCAT to sql_mode by default; keep the server's
    // own, so `||` means here what it means in the user's application.
    let mut opts = MySqlConnectOptions::new()
        .port(port)
        .username(&params.user)
        .ssl_mode(ssl_mode(params.tls_mode()))
        .pipes_as_concat(false);
    if !params.password.is_empty() {
        opts = opts.password(&params.password);
    }
    if let Some(ca) = &params.tls.ca {
        opts = opts.ssl_ca(TlsFiles::expanded(ca));
    }
    if let Some(cert) = &params.tls.cert {
        opts = opts.ssl_client_cert(TlsFiles::expanded(cert));
    }
    if let Some(key) = &params.tls.key {
        opts = opts.ssl_client_key(TlsFiles::expanded(key));
    }
    opts = if host.starts_with('/') { opts.socket(host) } else { opts.host(host) };
    if !params.database.is_empty() {
        opts = opts.database(&params.database);
    }
    // Over TCP (a socket is checked before, `check_before_connect`).
    if !host.starts_with('/') {
        try_login(&opts).await?;
    }
    let read_only = params.read_only;
    let pool = MySqlPoolOptions::new()
        .max_connections(3)
        .acquire_timeout(CONNECT_TIMEOUT)
        // Not kept idle long: a link that died while one waited in the pool
        // (a VPN, a laptop's sleep, a NAT's timeout) would hold up a `d` or a
        // cancel until the acquire timed out; a new one is quick to open.
        .idle_timeout(POOL_IDLE)
        .after_connect(move |conn, _| {
            Box::pin(async move {
                if read_only {
                    conn.execute("SET SESSION TRANSACTION READ ONLY").await?;
                }
                Ok(())
            })
        })
        .connect_with(opts)
        .await
        .context("couldn't connect")?;
    let conn = pool.acquire().await.context("failed to open session")?;
    Ok((Pool::MySql(pool), Session::MySql(conn)))
}

/// Podėlis's SSL mode as MySQL's: `verify-full` is MySQL's
/// `VERIFY_IDENTITY` (the certificate and the host name).
fn ssl_mode(mode: SslMode) -> MySqlSslMode {
    match mode {
        SslMode::Disable => MySqlSslMode::Disabled,
        SslMode::Prefer => MySqlSslMode::Preferred,
        SslMode::Require => MySqlSslMode::Required,
        SslMode::VerifyCa => MySqlSslMode::VerifyCa,
        SslMode::VerifyFull => MySqlSslMode::VerifyIdentity,
    }
}

/// One login of its own, outside the pool: a server that's down (refused,
/// no route, no such host) says so at once and why, where the pool would
/// try again until `CONNECT_TIMEOUT` and say only "timed out". A whole
/// login, not a bare TCP connect (`db::reach`): MySQL counts a connection
/// closed before its handshake against the host (`max_connect_errors`),
/// and blocks the host after enough; a login that completes resets that.
pub(in crate::db) async fn try_login(opts: &MySqlConnectOptions) -> Result<()> {
    use sqlx::Connection as _;
    match tokio::time::timeout(CONNECT_TIMEOUT, sqlx::MySqlConnection::connect_with(opts)).await {
        Ok(Ok(conn)) => {
            let _ = conn.close().await;
            Ok(())
        }
        // Closed before the login was through: likely not MySQL there.
        Ok(Err(sqlx::Error::Io(e))) if crate::db::errors::is_closed(&e) => {
            tracing::info!(error = %e, "closed during the login");
            Err(anyhow::anyhow!(
                "couldn't connect: {} closed the connection during the login: is it MySQL there (the host and port)?",
                crate::db::address_text(opts.get_host(), opts.get_port())
            ))
        }
        // The network's reasons as `reach` words them; a server that was
        // reached but failed the login (TLS, another protocol on the port)
        // and the server's own (a wrong password) as `error_message` says.
        Ok(Err(sqlx::Error::Io(e))) if crate::db::errors::is_unreachable_io(&e) => {
            Err(unreachable(opts, &crate::db::io_reason(&e)))
        }
        Ok(Err(e)) => Err(anyhow::Error::new(e).context("couldn't connect")),
        Err(_) => Err(unreachable(opts, &format!("no answer: timed out after {} s", CONNECT_TIMEOUT.as_secs()))),
    }
}

fn unreachable(opts: &MySqlConnectOptions, why: &str) -> anyhow::Error {
    crate::db::unreachable_at(&crate::db::address_text(opts.get_host(), opts.get_port()), why)
}

/// The session's connection id (for cancelling its queries).
///
/// Behind ProxySQL it's ProxySQL's own session id: `KILL QUERY` sent
/// through it means one of its sessions, while `CONNECTION_ID()` names
/// whichever server connection answered that statement (not necessarily
/// the one that runs the next: ProxySQL shares them), so a cancel by it
/// would miss, or stop another of the user's sessions' query. Even by
/// ProxySQL's id, a cancel can reach another ProxySQL behind the same
/// address: its query is stopped by ending the session instead.
pub(in crate::db) async fn backend_id(c: &mut PoolConnection<MySql>) -> Result<crate::db::BackendId> {
    if let Some(id) = proxysql_session_id(c).await {
        return Ok(crate::db::BackendId { id, ended_to_cancel: true });
    }
    let id: u64 = sqlx::query_scalar("SELECT CONNECTION_ID()")
        .fetch_one(&mut **c)
        .await
        .context("failed to read connection id")?;
    Ok((id as i64).into())
}

/// ProxySQL's id for this session, if it's ProxySQL that answers: it says
/// `(ProxySQL)` to exactly `select @@version_comment limit 1` (MySQL
/// gives its own comment), and its session as JSON to `PROXYSQL INTERNAL
/// SESSION`. Text protocol: ProxySQL answers these itself only so.
async fn proxysql_session_id(c: &mut PoolConnection<MySql>) -> Option<i64> {
    use sqlx::Row as _;
    let text = async |c: &mut PoolConnection<MySql>, sql: &'static str| -> Option<String> {
        let row = sqlx::raw_sql(sql).fetch_optional(&mut **c).await.ok()??;
        row.try_get::<String, _>(0).ok()
    };
    if text(c, "select @@version_comment limit 1").await? != "(ProxySQL)" {
        return None;
    }
    let session = text(c, "PROXYSQL INTERNAL SESSION").await?;
    proxysql_thread_session_id(&session)
}

/// `thread_session_id` from `PROXYSQL INTERNAL SESSION`'s JSON.
pub(super) fn proxysql_thread_session_id(json: &str) -> Option<i64> {
    serde_json::from_str::<serde_json::Value>(json).ok()?.get("thread_session_id")?.as_i64()
}

/// The server is told to cancel (`queries::cancel`): nothing to watch here.
pub(in crate::db) async fn watch_interrupt(_c: &mut DriverConnection, _interrupt: &Arc<AtomicBool>) -> Result<()> {
    Ok(())
}

/// Before connecting over TCP: nothing more (`connect` logs in once
/// itself first, `try_login`). Never a bare TCP connection: MySQL counts
/// one closed before its handshake against the host, and blocks it after
/// enough (`max_connect_errors`). A socket is checked as every engine's.
pub(in crate::db) async fn check_before_connect(host: &str, port: u16) -> Result<()> {
    // A socket: its own check, as every engine's (no host to block).
    if host.starts_with('/') {
        return crate::db::socket_check(crate::db::Engine::MySql, host, port).await.map(drop);
    }
    Ok(())
}

/// Before reopening the session or cancelling: a whole login of its own
/// over TCP (where MySQL counts a bare connection against the host); a
/// socket's own check over one (no host to block, and quicker before a
/// cancel).
pub(in crate::db) async fn check_reach(db: &Database) -> Result<()> {
    let Pool::MySql(p) = &db.0.pool else { unreachable!("engine matches pool") };
    let opts = p.connect_options();
    match opts.get_socket() {
        Some(path) => crate::db::socket_check(crate::db::Engine::MySql, &path.to_string_lossy(), opts.get_port())
            .await
            .map(drop),
        None => try_login(&opts).await,
    }
}
