//! Database work started by the run coordinator. Each task gets its inputs
//! and an event sender; none of them reads or mutates app state.

use crate::app::events::RunEvent;
use crate::app::*;

use super::ANSWER_WITHIN;

pub(super) async fn run_query(
    db: Database,
    sql: String,
    row_limit: usize,
    stream: bool,
    check_first: bool,
    send: impl Fn(RunEvent) + Send + 'static,
) {
    // A session that didn't answer, or whose link broke, is given up on:
    // the run then opens a new one and isn't sent on it (it says so, to run
    // again), or says the server can't be reached.
    if check_first && let Err(e) = db.answers_within(ANSWER_WITHIN).await {
        send(RunEvent::SessionReplaced(crate::db::error_message(&e)));
    }
    if stream {
        // No transaction probe before the rows are shown: a read changes
        // the state only where it can open one (MySQL's with autocommit
        // off), asked after (`TxnSeen`) once it's all here; an open
        // stream's is asked when it ends (`fetch_page`).
        match db.run_streaming(&sql, row_limit).await {
            Ok((outcome, rows)) => {
                let all_here = rows.is_none();
                send(RunEvent::QueryDone(outcome, None, rows));
                if all_here {
                    ask_after_a_read(&db, &send).await;
                }
            }
            Err(e) => send(failed(&e, db.engine(), after_error(&db, &e).await)),
        }
        return;
    }
    match db.run(&sql, row_limit).await {
        Ok(outcome) => {
            let txn = db.transaction_state().await;
            send(RunEvent::QueryDone(outcome, txn, None));
        }
        Err(e) => send(failed(&e, db.engine(), after_error(&db, &e).await)),
    }
}

/// `db`: the stream's, asked for the transaction's state once it ends or
/// fails (after its rows or error are sent: they don't wait for it).
pub(super) async fn fetch_page(
    stream: RowStream,
    db: Option<Database>,
    rows: usize,
    shown: bool,
    send: impl Fn(RunEvent) + Send + 'static,
) {
    match stream.next_page(rows).await {
        Ok(page) => {
            let done = page.done;
            send(RunEvent::MoreRows { page, shown });
            if let Some(db) = db.filter(|_| done) {
                ask_after_a_read(&db, &send).await;
            }
        }
        Err(e) => {
            send(RunEvent::MoreFailed(e));
            // A failure can end or spoil a transaction (PostgreSQL's).
            if let Some(db) = db {
                send(RunEvent::TxnSeen(db.transaction_state().await));
            }
        }
    }
}

/// After a read: the transaction's state, where a read can change it.
async fn ask_after_a_read(db: &Database, send: &impl Fn(RunEvent)) {
    if db.engine().capabilities().reads_open_transactions {
        send(RunEvent::TxnSeen(db.transaction_state().await));
    }
}

pub(super) async fn cancel_on_server(db: Database, send: impl Fn(RunEvent) + Send + 'static) {
    if let Err(e) = db.cancel().await {
        send(RunEvent::CancelFailed {
            message: crate::db::error_message(&e),
            unreachable: crate::db::is_unreachable(&e),
        });
    }
}

pub(super) async fn check_guarded_read(
    db: Database,
    sql: String,
    offset: usize,
    infos: Vec<StatementInfo>,
    filled: Option<Filled>,
    send: impl Fn(DbEventKind) + Send + 'static,
) {
    let scans = db.full_scans(&sql).await.map_err(|e| crate::db::error_message(&e));
    send(DbEventKind::Guarded { sql, offset, infos, filled, scans });
}

fn failed(e: &anyhow::Error, engine: crate::db::Engine, txn: Option<TxnState>) -> RunEvent {
    let message = crate::db::error_message(e);
    let position = crate::db::error_position(e).or_else(|| engine.backend().position_in_message(&message));
    let cause = if crate::db::is_link_failure(e) {
        ErrorCause::Link
    } else if crate::db::is_reconnected(e) {
        ErrorCause::Reconnected
    } else {
        ErrorCause::Sql
    };
    RunEvent::QueryFailed { message, position, txn, missing_feature: crate::db::missing_feature(e), cause }
}

async fn after_error(db: &Database, err: &anyhow::Error) -> Option<TxnState> {
    if crate::db::is_reconnected(err) { Some(TxnState::Idle) } else { db.transaction_state().await }
}
