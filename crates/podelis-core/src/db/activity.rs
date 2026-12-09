//! Who's connected to the server and what they're running, and stopping a
//! query or session (Postgres, MySQL).

use super::*;

/// A session on the server: PostgreSQL's backend pid, MySQL's connection
/// id (0 where there's none: SQLite, DuckDB). What a cancel or kill is
/// for, and how a reconnect is told from the same session.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SessionId(pub(crate) i64);

impl SessionId {
    /// As the server lists it (`pid::text`, `CAST(id AS CHAR)`).
    pub(crate) fn parse(text: &str) -> Option<Self> {
        text.trim().parse().ok().map(Self)
    }
}

impl std::fmt::Display for SessionId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Activity {
    /// Postgres backend pid / MySQL connection id.
    pub id: SessionId,
    pub user: String,
    pub database: String,
    pub client: String,
    /// active, idle, idle in transaction… (MySQL: the command and state).
    pub state: String,
    /// Seconds in the current state or query.
    pub seconds: Option<i64>,
    /// What it's waiting on, if anything.
    pub wait: String,
    pub query: String,
    /// Sessions holding locks this one waits for.
    pub blocked_by: Vec<SessionId>,
    /// The session of this app's tab.
    pub own: bool,
}

/// A statement as the server sums up its runs (`pg_stat_statements`,
/// MySQL's statement digests): the same text with other values is one.
#[derive(Clone, Debug, PartialEq)]
pub struct SlowStatement {
    /// Its text, values made `$1` or `?`.
    pub query: String,
    pub calls: i64,
    /// Milliseconds over all its runs.
    pub total_ms: f64,
    /// Milliseconds a run, on average.
    pub mean_ms: f64,
    /// Rows returned (or changed, on PostgreSQL) over all its runs.
    pub rows: i64,
}

/// A `SlowStatement` as the engines' queries read it: text, runs, total
/// and mean milliseconds, rows.
pub(crate) type SlowStatementRow = (String, i64, f64, f64, i64);

impl From<SlowStatementRow> for SlowStatement {
    fn from((query, calls, total_ms, mean_ms, rows): SlowStatementRow) -> Self {
        Self { query, calls, total_ms, mean_ms, rows }
    }
}

/// How many statements `Database::slow_statements` lists.
pub(crate) const SLOW_STATEMENTS: i64 = 10;

/// What the server says of this connection's own session while a query
/// of it runs (`Database::own_session`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnSession {
    /// Running something: the query (or its rows on their way).
    Busy,
    /// Waiting for a statement, this many seconds: the query never got
    /// there, or its answer never got back.
    Idle(i64),
    /// Not on the server at all: ended (a restart, a timeout, killed).
    Gone,
}

impl Database {
    /// The server's word on this connection's session, from a connection
    /// of the pool: whether the query being waited for still runs there.
    /// `None` where sessions can't be listed (or the session isn't known).
    pub async fn own_session(&self) -> Result<Option<OwnSession>> {
        if !self.0.engine.capabilities().activity {
            return Ok(None);
        }
        let own = self.session_id();
        if own == SessionId::default() {
            return Ok(None);
        }
        let sessions = match on_driver!(self.0.engine, engine::queries::activity(self, false).await) {
            Ok(sessions) => sessions,
            // No connection reached the session's server: it can't tell.
            Err(e) if errors::is_other_server(&e) => return Ok(None),
            Err(e) => return Err(e),
        };
        // Behind ProxySQL the id is ProxySQL's own session's, while the
        // sessions listed are a server's behind it: never among them (or
        // another's), so no word on this one. Asked all the same: a server
        // that doesn't answer is still found out (the caller's time limit).
        if self.ends_session_to_cancel() {
            return Ok(None);
        }
        Ok(Some(match sessions.iter().find(|a| a.id == own) {
            None => OwnSession::Gone,
            // PostgreSQL's idle (in transaction, too); MySQL's Sleep.
            Some(a) if a.state.starts_with("idle") || a.state == "sleep" => OwnSession::Idle(a.seconds.unwrap_or(0)),
            Some(_) => OwnSession::Busy,
        }))
    }

    /// Sessions on the server, busiest first, each with those holding the
    /// locks it waits for. Runs on a pool connection, so it works while
    /// this tab's query is running.
    pub async fn activity(&self) -> Result<Vec<Activity>> {
        // Behind ProxySQL each query may go to another server: the waits
        // read could be another server's than the sessions listed.
        let locks = !self.ends_session_to_cancel();
        let mut sessions = on_driver!(self.0.engine, engine::queries::activity(self, locks).await)?;
        // Behind ProxySQL the session's id is ProxySQL's: a server session
        // of the same number is another's.
        let own = (!self.ends_session_to_cancel()).then(|| self.session_id());
        for a in &mut sessions {
            a.own = Some(a.id) == own;
        }
        Ok(sessions)
    }

    /// The statements that took the server longest over all their runs,
    /// longest first (`SLOW_STATEMENTS` of them). `None` where the engine
    /// keeps no such sums; an error says why they can't be read (not
    /// installed, turned off, not allowed).
    pub async fn slow_statements(&self) -> Result<Option<Vec<SlowStatement>>> {
        on_driver!(self.0.engine, engine::queries::slow_statements(self).await)
    }

    /// Cancels session `id`'s running query, or (`terminate`) ends the
    /// session.
    pub async fn stop_session(&self, id: SessionId, terminate: bool) -> Result<()> {
        // Behind ProxySQL the sessions listed are the server's, while a KILL
        // goes to a ProxySQL (any of those behind the address), which takes
        // the id for one of its own: it could stop another session, or
        // nothing, and say done either way.
        if self.ends_session_to_cancel() {
            anyhow::bail!(
                "behind ProxySQL a session can't be stopped by its id here (the list has the server's ids, a KILL \
                 goes to a ProxySQL); stop this connection's own query with Esc"
            );
        }
        on_driver!(self.0.engine, engine::queries::stop_session(self, id.0, terminate).await)
    }
}
