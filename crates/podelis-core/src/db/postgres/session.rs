//! PostgreSQL's session memory: what changes a session (`SET`, `SET ROLE`,
//! `LISTEN`, temporary tables, prepared statements; `RESET` and `DISCARD`
//! undo), so a reconnect can say what's gone with the old one. There's no
//! `USE`: another database is another connection.

use super::super::session_memory::{SessionMemory, calls, leading_words};
use crate::language::TokenKind;
use super::super::*;

/// Whether it keeps anything of a session (else what runs isn't read for
/// it).
pub(in crate::db) const KEEPS: bool = true;

/// Words a statement that changes a session has (lowercase): a run with
/// none of them isn't read for it.
pub(in crate::db) const CHANGED_BY: &[&str] = &["set", "reset", "discard", "deallocate", "create", "prepare", "listen", "unlisten"];

/// Functions whose call anywhere in a statement changes the session
/// (lowercase, as they start): advisory locks held by the session (not a
/// transaction's, `pg_advisory_xact_lock`, which end with it); a setting
/// (`set_config`, as `SET` sets it).
pub(in crate::db) const CALLS: &[&str] = &["pg_advisory_lock", "pg_try_advisory_lock", "pg_advisory_unlock_all", "set_config"];

/// Whether `sql` may assign a variable of the session in a query: none
/// here.
pub(in crate::db) fn may_assign(_sql: &str) -> bool {
    false
}

/// A run (one query string) that fails is undone back to its last `COMMIT`
/// or `ROLLBACK`: the statements sent together run as one transaction.
pub(in crate::db) const FAILED_RUN_UNDONE: bool = true;

/// Whether a session's changes made in a transaction are undone by its
/// `ROLLBACK`. `SET`, `SET ROLE`, temporary tables: a `ROLLBACK` undoes them.
pub(in crate::db) const UNDONE_BY_ROLLBACK: bool = true;

/// Words of the engine's own statements that open or end a transaction
/// (lowercase), besides `BEGIN`, `COMMIT` and `ROLLBACK`: none here.
pub(in crate::db) const TRANSACTION_WORDS: &[&str] = &["prepare"];

/// Whether `statement` opens (`Some(true)`) or ends (`Some(false)`) a
/// transaction its own way: `PREPARE TRANSACTION` ends the session's (it
/// lives on, prepared, for any session to commit); `PREPARE name AS …`,
/// a statement's, doesn't.
pub(in crate::db) fn transaction_of(statement: &str) -> Option<bool> {
    let words = leading_words(statement, Engine::Postgres, 2);
    (words.first().map(String::as_str) == Some("prepare") && words.get(1).map(String::as_str) == Some("transaction"))
        .then_some(false)
}

/// Whether the database lives in the session itself, so a new session
/// can't have it: a server's doesn't.
pub(in crate::db) fn owns_data(_target: &str) -> bool {
    false
}

/// Notes what `statement` (one, run without error) changed on the session.
pub(in crate::db) fn remember(statement: &str, memory: &mut SessionMemory) {
    for setting in set_by_set_config(statement) {
        memory.set(&setting, &setting);
    }
    let words = leading_words(statement, Engine::Postgres, 6);
    let word = |i: usize| words.get(i).map_or("", String::as_str);
    // A setting's whole name (`app.tenant_id`, not `app`), from word `i`.
    let name = |i: usize| match (word(i + 1), word(i + 2)) {
        (".", rest) if !rest.is_empty() => format!("{}.{rest}", word(i)),
        _ => word(i).to_string(),
    };
    match (word(0), word(1)) {
        // The transaction's only, or the next transaction's.
        ("set", "local" | "transaction" | "constraints") => {}
        ("set", "role") => memory.set("role", "role"),
        // A new authorization resets the role.
        ("set", "session") if word(2) == "authorization" => {
            memory.reset("role");
            memory.set("authorization", "session authorization");
        }
        ("set", "session") if word(2) == "characteristics" => memory.set("characteristics", "transaction settings"),
        ("set", "session") if word(2) == "time" => memory.set("timezone", "time zone"),
        ("set", "session") if !word(2).is_empty() => memory.set(&name(2), &name(2)),
        ("set", "time") => memory.set("timezone", "time zone"),
        ("set", n) if !n.is_empty() => memory.set(&name(1), &name(1)),
        // Not the role or the session authorization: RESET ALL leaves them.
        ("reset", "all") => memory.settings.retain(|s| matches!(s.key.as_str(), "role" | "authorization")),
        ("reset", "session") if word(2) == "authorization" => {
            memory.reset("role");
            memory.reset("authorization");
        }
        ("reset", "time") => memory.reset("timezone"),
        ("reset", _) => memory.reset(&name(1)),
        ("discard", "all") => *memory = SessionMemory::default(),
        ("discard", "temp" | "temporary") => memory.temporary_tables = false,
        ("deallocate", "all") | ("discard", "plans") => memory.prepared = false,
        ("create", "temp" | "temporary") => memory.temporary_tables = true,
        ("create", "global" | "local") if matches!(word(2), "temp" | "temporary") => memory.temporary_tables = true,
        ("prepare", _) => memory.prepared = true,
        ("listen", channel) if !channel.is_empty() => memory.set(&format!("listen {channel}"), &format!("LISTEN {channel}")),
        ("unlisten", "*") => memory.settings.retain(|s| !s.key.starts_with("listen ")),
        ("unlisten", channel) => memory.reset(&format!("listen {channel}")),
        _ => {}
    }
}

/// The settings `statement` sets for the session by `set_config(name,
/// value, is_local)` calls in its code (not its strings), and in a `DO`
/// block's body, which runs there and then (a function's runs only when
/// called): each whose `is_local` isn't true (the transaction's only). One
/// whose name isn't written out is said as `set_config`.
fn set_by_set_config(statement: &str) -> Vec<String> {
    if !crate::sql::contains_ignoring_case(statement, "set_config") {
        return Vec::new();
    }
    let tokens: Vec<_> = crate::language::tokenize(statement, Engine::Postgres)
        .into_iter()
        .filter(|t| !matches!(t.kind, TokenKind::Whitespace | TokenKind::Comment))
        .map(|t| (t.kind, statement[t.range].to_string()))
        .collect();
    if tokens.first().is_some_and(|(kind, w)| *kind == TokenKind::Word && w.eq_ignore_ascii_case("do")) {
        return tokens
            .iter()
            .filter_map(|(kind, text)| (*kind == TokenKind::String).then(|| dollar_quoted_body(text)).flatten())
            .flat_map(set_by_set_config)
            .collect();
    }
    if calls(statement, Engine::Postgres, &["set_config"]).is_empty() {
        return Vec::new();
    }
    let mut set = Vec::new();
    for (i, (kind, text)) in tokens.iter().enumerate() {
        if *kind != TokenKind::Word || !text.eq_ignore_ascii_case("set_config") {
            continue;
        }
        if tokens.get(i + 1).map(|(_, t)| t.as_str()) != Some("(") {
            continue;
        }
        // Its arguments, split at the commas outside brackets.
        let mut args: Vec<Vec<&(TokenKind, String)>> = vec![Vec::new()];
        let mut depth = 0;
        for token in &tokens[i + 2..] {
            match token.1.as_str() {
                "(" => depth += 1,
                ")" if depth == 0 => break,
                ")" => depth -= 1,
                "," if depth == 0 => {
                    args.push(Vec::new());
                    continue;
                }
                _ => {}
            }
            if let Some(arg) = args.last_mut() {
                arg.push(token);
            }
        }
        if args.get(2).is_some_and(|a| is_true(a)) {
            continue;
        }
        let name = match args.first().map(Vec::as_slice) {
            Some([(TokenKind::String, quoted)]) => quoted.trim_matches('\'').to_ascii_lowercase(),
            _ => "set_config".to_string(),
        };
        set.push(name);
    }
    set
}

/// A dollar-quoted string's body (`$$…$$`, `$tag$…$tag$`).
fn dollar_quoted_body(text: &str) -> Option<&str> {
    let rest = text.strip_prefix('$')?;
    let tag_end = rest.find('$')?;
    let tag = &text[..tag_end + 2];
    text.get(tag.len()..)?.strip_suffix(tag)
}

/// Whether an argument is written as true, in any of the ways PostgreSQL
/// reads one (`true`, `'on'`, `'t'`, `'yes'`, `'1'`, `1::bool`…). Anything
/// else (an expression, a parameter) isn't taken as true: the setting is
/// then kept as the session's, which says more rather than less.
fn is_true(arg: &[&(TokenKind, String)]) -> bool {
    // A cast to boolean after it changes nothing.
    let arg = match arg {
        [value, (_, colon), (_, colon2), (TokenKind::Word, ty)]
            if colon == ":" && colon2 == ":" && ["bool", "boolean"].iter().any(|t| ty.eq_ignore_ascii_case(t)) =>
        {
            std::slice::from_ref(value)
        }
        _ => arg,
    };
    match arg {
        [(TokenKind::Word, w)] => w.eq_ignore_ascii_case("true"),
        [(TokenKind::Number, n)] => n == "1",
        [(TokenKind::String, s)] => {
            let v = s.trim_matches('\'').trim().to_ascii_lowercase();
            // Unambiguous prefixes of `true` and `yes` are read as them.
            !v.is_empty() && ("true".starts_with(&v) || "yes".starts_with(&v) || v == "on" || v == "1")
        }
        _ => false,
    }
}

/// The memory's keys for locks: forgotten again after a run whose lock
/// calls all came back not taken (`lock_taken`).
pub(in crate::db) const LOCK_KEYS: &[&str] = &["advisory locks"];

/// Whether `statement` took a lock, by what it returned (`single`: its one
/// cell, when its result is one row of one column): a
/// `pg_try_advisory_lock` that says false didn't; without a single cell,
/// it may have. `None` when it calls no lock function.
pub(in crate::db) fn lock_taken(statement: &str, single: Option<&str>) -> Option<bool> {
    let calls = calls(statement, Engine::Postgres, CALLS);
    let called = |name: &str| calls.iter().any(|c| c.starts_with(name));
    if called("pg_try_advisory_lock") && !called("pg_advisory_lock") {
        return Some(!matches!(single, Some("f" | "false")));
    }
    called("pg_advisory_lock").then_some(true)
}

/// Notes what `statement` changed on the session that no ROLLBACK undoes:
/// advisory locks taken or all let go of by a call in it (its code, not its
/// strings), even in a transaction rolled back or a run that failed later.
/// One let go of (`pg_advisory_unlock`) may leave others: they're still
/// said to be held.
pub(in crate::db) fn remember_kept(statement: &str, memory: &mut SessionMemory) {
    let calls = calls(statement, Engine::Postgres, CALLS);
    let called = |name: &str| calls.iter().any(|c| c.starts_with(name));
    if called("pg_advisory_unlock_all") {
        memory.reset("advisory locks");
    }
    if called("pg_advisory_lock") || called("pg_try_advisory_lock") {
        memory.set("advisory locks", "advisory locks");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn remembered(statements: &[&str]) -> SessionMemory {
        let mut memory = SessionMemory::default();
        for s in statements {
            remember_kept(s, &mut memory);
            remember(s, &mut memory);
        }
        memory
    }

    #[test]
    fn what_changes_a_session_is_remembered_and_reset_undoes_it() {
        let memory = remembered(&[
            "SET search_path TO app, public",
            "SET LOCAL statement_timeout = 0",
            "set session work_mem = '64MB'",
            "SET ROLE reporting",
            "SET TIME ZONE 'UTC'",
            "LISTEN jobs",
            "CREATE TEMP TABLE t (x int)",
            "PREPARE q AS SELECT 1",
            "RESET work_mem",
        ]);
        let labels: Vec<&str> = memory.settings.iter().map(|s| s.label.as_str()).collect();
        assert_eq!(labels, ["search_path", "role", "time zone", "LISTEN jobs"]);
        assert!(memory.temporary_tables && memory.prepared);
        let memory = remembered(&["SET search_path TO app", "RESET ALL"]);
        assert!(memory.settings.is_empty());
        // RESET ALL leaves the role and the session authorization (as the
        // server does); a new authorization resets the role.
        let memory = remembered(&["SET ROLE r", "SET search_path TO app", "RESET ALL"]);
        let labels: Vec<&str> = memory.settings.iter().map(|s| s.label.as_str()).collect();
        assert_eq!(labels, ["role"]);
        let memory = remembered(&["SET SESSION AUTHORIZATION u1", "SET ROLE r", "SET SESSION AUTHORIZATION u2"]);
        let labels: Vec<&str> = memory.settings.iter().map(|s| s.label.as_str()).collect();
        assert_eq!(labels, ["session authorization"]);
        // A dotted name is one setting: two of them under `app` are two.
        let memory = remembered(&["SET app.tenant_id = '42'", "SET app.request_id = 'abc'", "RESET app.request_id"]);
        assert_eq!(memory.lost(), ["app.tenant_id"]);
        let memory = remembered(&["SET search_path TO app", "CREATE TEMPORARY TABLE t (x int)", "DISCARD ALL"]);
        assert!(memory.is_empty());
    }

    /// `set_config()` sets as `SET` does, unless only for the transaction;
    /// a name in a string elsewhere, or a plan of the call, sets nothing.
    #[test]
    fn set_config_is_remembered_as_set_is() {
        assert_eq!(remembered(&["SELECT set_config('search_path', 'app', false)"]).lost(), ["search_path"]);
        assert_eq!(remembered(&["select SET_CONFIG('App.Tenant', '7', /* not local */ false), 1"]).lost(), ["app.tenant"]);
        assert!(remembered(&["SELECT set_config('search_path', 'app', true)"]).lost().is_empty(), "the transaction's");
        assert_eq!(remembered(&["SELECT set_config(name, 'x', false) FROM t"]).lost(), ["set_config"]);
        assert_eq!(remembered(&["SELECT set_config('a', 'x', coalesce(local, false))"]).lost(), ["a"], "maybe not local");
        assert!(remembered(&["SELECT 'set_config(''a'', ''x'', false)'"]).lost().is_empty(), "a string");
        assert!(remembered(&["EXPLAIN SELECT set_config('a', 'x', false)"]).lost().is_empty(), "a plan");
        let both = remembered(&["SELECT set_config('a', 'x', false), set_config('b', lower('Y'), false)"]);
        assert_eq!(both.lost(), ["a", "b"]);
        assert!(remembered(&["SELECT set_config('a', 'x', false)", "RESET a"]).lost().is_empty(), "RESET undoes it");
        // True written any way PostgreSQL reads it: the transaction's.
        for local in ["'on'", "'t'", "'YES'", "'1'", "1::bool", "'true'::boolean", "TRUE"] {
            let sql = format!("SELECT set_config('a', 'x', {local})");
            assert!(remembered(&[sql.as_str()]).lost().is_empty(), "{sql}");
        }
        for session in ["'off'", "'f'", "'no'", "0", "$1"] {
            let sql = format!("SELECT set_config('a', 'x', {session})");
            assert_eq!(remembered(&[sql.as_str()]).lost(), ["a"], "{sql}");
        }
        // A DO block runs its body there and then; a function's runs later.
        let done = "DO $$ BEGIN PERFORM set_config('app.tenant', '7', false); END $$";
        assert_eq!(remembered(&[done]).lost(), ["app.tenant"]);
        let tagged = "do $body$ begin perform set_config('a', '1', true); perform set_config('b', '1', false); end $body$";
        assert_eq!(remembered(&[tagged]).lost(), ["b"]);
        // A plan that runs it runs the call; one that doesn't, doesn't.
        assert_eq!(remembered(&["EXPLAIN ANALYZE SELECT set_config('a', 'x', false)"]).lost(), ["a"]);
        let options = "EXPLAIN (FORMAT JSON, ANALYZE) SELECT set_config('a', 'x', false)";
        assert_eq!(remembered(&[options]).lost(), ["a"]);
        assert!(remembered(&["EXPLAIN (ANALYZE false) SELECT set_config('a', 'x', false)"]).lost().is_empty());
        assert!(remembered(&["EXPLAIN (ANALYZE off) SELECT pg_advisory_lock(1)"]).is_empty());
        assert_eq!(remembered(&["EXPLAIN ANALYZE SELECT pg_advisory_lock(1)"]).lost(), ["advisory locks"]);
        let made = "CREATE FUNCTION f() RETURNS void AS $$ SELECT set_config('a', 'x', false) $$ LANGUAGE sql";
        assert!(remembered(&[made]).lost().is_empty(), "a function's body");
    }

    #[test]
    fn session_advisory_locks_are_remembered_not_a_transactions() {
        assert_eq!(remembered(&["SELECT pg_advisory_lock(42)"]).lost(), ["advisory locks"]);
        assert_eq!(remembered(&["select pg_try_advisory_lock_shared(1, 2)"]).lost(), ["advisory locks"]);
        assert!(remembered(&["SELECT pg_advisory_xact_lock(42)"]).is_empty(), "ends with the transaction");
        assert!(remembered(&["SELECT 'pg_advisory_lock(1)'"]).is_empty(), "a string, not a call");
        assert!(remembered(&["SELECT pg_advisory_lock(1)", "SELECT pg_advisory_unlock_all()"]).is_empty());
        assert!(remembered(&["SELECT pg_advisory_lock(1)", "DISCARD ALL"]).is_empty());
        assert_eq!(lock_taken("SELECT pg_try_advisory_lock(1)", Some("f")), Some(false));
        assert_eq!(lock_taken("SELECT pg_try_advisory_lock(1)", Some("true")), Some(true));
        assert_eq!(lock_taken("SELECT pg_advisory_lock(1)", None), Some(true));
        assert_eq!(lock_taken("SELECT id, pg_try_advisory_lock(id) FROM jobs", None), Some(true), "unknown: kept");
        assert_eq!(lock_taken("SELECT pg_advisory_xact_lock(1)", None), None);
        // Written down, not run: a plan of it, a function made with it.
        assert!(remembered(&["EXPLAIN SELECT pg_advisory_lock(1)"]).is_empty());
        assert!(remembered(&["CREATE FUNCTION f() RETURNS void AS 'SELECT pg_advisory_lock(1)' LANGUAGE sql"]).is_empty());
        assert_eq!(lock_taken("EXPLAIN SELECT pg_try_advisory_lock(1)", None), None);
    }

    #[test]
    fn authorization_listening_and_what_discard_and_deallocate_undo() {
        let memory = remembered(&[
            "SET SESSION AUTHORIZATION app",
            "SET SESSION CHARACTERISTICS AS TRANSACTION READ ONLY",
            "LISTEN a",
            "LISTEN b",
            "UNLISTEN a",
            "CREATE GLOBAL TEMPORARY TABLE t (x int)",
            "PREPARE q AS SELECT 1",
            "SET TRANSACTION ISOLATION LEVEL SERIALIZABLE",
            "SET CONSTRAINTS ALL DEFERRED",
        ]);
        let labels: Vec<&str> = memory.settings.iter().map(|s| s.label.as_str()).collect();
        assert_eq!(labels, ["session authorization", "transaction settings", "LISTEN b"]);
        assert!(memory.temporary_tables && memory.prepared);
        let memory = remembered(&[
            "SET SESSION AUTHORIZATION app",
            "RESET SESSION AUTHORIZATION",
            "LISTEN a",
            "UNLISTEN *",
            "CREATE TEMP TABLE t (x int)",
            "DISCARD TEMP",
            "PREPARE q AS SELECT 1",
            "DEALLOCATE ALL",
        ]);
        assert!(memory.is_empty(), "{memory:?}");
    }
}
