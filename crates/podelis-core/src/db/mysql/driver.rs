//! How `db` talks to MySQL: through sqlx (`via_sqlx`), and how its errors
//! read.

use sqlx::mysql::MySqlDatabaseError;

use crate::db::ErrorPos;
use crate::db::errors::{ErrorFacts, ServerError};
use crate::db::via_sqlx;

via_sqlx::driver!();

/// What one of sqlx's MySQL errors says.
pub(in crate::db) fn error_facts(cause: &(dyn std::error::Error + 'static)) -> Option<ErrorFacts> {
    via_sqlx::error_facts(cause, |err| {
        let my = err.try_downcast_ref::<MySqlDatabaseError>()?;
        let msg = my.message();
        Some(ServerError {
            // Its syntax errors start with a long boilerplate sentence.
            message: match msg.find("for the right syntax to use ") {
                Some(i) => format!("syntax error {}", &msg[i + "for the right syntax to use ".len()..]),
                None => msg.to_string(),
            },
            position: position(msg),
            // a syntax error, FUNCTION … does not exist
            missing_feature: matches!(my.number(), 1064 | 1305),
            closes_connection: false,
            check: match my.number() {
                1064 | 1149 => Some(true),
                // unknown table/column/function, no database selected
                1146 | 1054 | 1305 | 1046 | 1109 => Some(false),
                // 1295: statement can't be prepared; anything else: not a hint
                _ => None,
            },
        })
    })
}

/// "… at line N", and "near 'rest of the statement' at line N": the
/// quoted text is what follows the error, which pins down the column. With
/// no line, the name the server didn't know (`Unknown column 'x' in 'where
/// clause'`, `Table 'shop.x' doesn't exist`, `FUNCTION shop.f does not
/// exist`): its first place in the statement.
fn position(msg: &str) -> Option<ErrorPos> {
    let Some(at) = msg.rfind(" at line ") else { return unknown_name(msg).map(ErrorPos::Token) };
    let digits: String = msg[at + " at line ".len()..].chars().take_while(char::is_ascii_digit).collect();
    let line = digits.parse().ok()?;
    match msg[..at].find("near '") {
        Some(i) if msg[..at].ends_with('\'') => {
            let near = &msg[i + "near '".len()..at - 1];
            Some(if near.is_empty() { ErrorPos::Line(line) } else { ErrorPos::Near { line, text: near.to_string() } })
        }
        _ => Some(ErrorPos::Line(line)),
    }
}

/// The name in an unknown column's, table's or function's message, as
/// written (`b.id`: `error_range` tries it whole, then its last part).
fn unknown_name(msg: &str) -> Option<String> {
    let quoted = |prefix: &str| {
        let rest = msg.strip_prefix(prefix)?;
        Some(rest[..rest.find('\'')?].to_string())
    };
    let name = quoted("Unknown column '")
        .or_else(|| quoted("Table '").filter(|_| msg.contains("' doesn't exist")))
        .or_else(|| {
            let rest = msg.strip_prefix("FUNCTION ").or_else(|| msg.strip_prefix("PROCEDURE "))?;
            Some(rest[..rest.find(" does not exist")?].to_string())
        })?;
    let name = name.replace('`', "");
    (!name.is_empty()).then_some(name)
}

/// The notices the server sent since they were last taken: none here.
pub(in crate::db) fn take_notices(_c: &mut super::DriverConnection) -> Vec<String> {
    Vec::new()
}

/// After a query cancelled part-way (a stream dropped): see
/// [`crate::db::settle_after_cancel`].
pub(in crate::db) async fn settle(c: &mut super::DriverConnection) {
    crate::db::settle_after_cancel(&mut **c).await;
}

#[cfg(test)]
mod position_tests {
    use super::*;

    /// A name the server didn't know is where its error is.
    #[test]
    fn an_unknown_name_is_where_the_error_is() {
        let at = |m: &str| position(m);
        assert_eq!(at("Unknown column 'field_items_id' in 'where clause'"), Some(ErrorPos::Token("field_items_id".into())));
        assert_eq!(at("Unknown column 'o.totl' in 'field list'"), Some(ErrorPos::Token("o.totl".into())));
        assert_eq!(at("Table 'shop.ordrs' doesn't exist"), Some(ErrorPos::Token("shop.ordrs".into())));
        assert_eq!(at("FUNCTION shop.nope does not exist"), Some(ErrorPos::Token("shop.nope".into())));
        assert_eq!(at("Access denied for user 'a'@'%'"), None);
        let near = "You have an error in your SQL syntax; check the manual near 'WHERE x' at line 2";
        assert_eq!(at(near), Some(ErrorPos::Near { line: 2, text: "WHERE x".into() }));
    }
}
