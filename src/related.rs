//! A table's neighbours through foreign keys. For agents working out
//! joins, two steps each way: what it points to (and what those point to),
//! and what points to it (and to those). For people, in the navigator, the
//! table's own links only, as the joins they make.

use std::fmt::Write as _;

use crate::db::Link;

/// Whether `schema.table` is the table named (an empty `want_schema`
/// matches any schema).
fn is(schema: &str, table: &str, want_schema: &str, want_table: &str) -> bool {
    table.eq_ignore_ascii_case(want_table) && (want_schema.is_empty() || schema.eq_ignore_ascii_case(want_schema))
}

/// The links from a table, and the links to it.
fn from<'a>(links: &'a [Link], schema: &str, table: &str) -> Vec<&'a Link> {
    links.iter().filter(|l| is(&l.schema, &l.table, schema, table)).collect()
}

fn to<'a>(links: &'a [Link], schema: &str, table: &str) -> Vec<&'a Link> {
    links.iter().filter(|l| is(&l.target_schema, &l.target_table, schema, table)).collect()
}

fn target_column(l: &Link) -> &str {
    l.target_column.as_deref().unwrap_or("its key")
}

/// `table`'s related tables as text. `schema` may be empty to match any.
pub fn describe(links: &[Link], schema: &str, table: &str) -> String {
    let mut out = format!("{table}\n");
    let points_to = from(links, schema, table);
    let _ = writeln!(out, "\n  points to");
    if points_to.is_empty() {
        let _ = writeln!(out, "    nothing");
    }
    for l in &points_to {
        let _ = writeln!(out, "    → {} ({} → {})", l.target_table, l.column, target_column(l));
        for next in from(links, &l.target_schema, &l.target_table) {
            if !is(&next.target_schema, &next.target_table, schema, table) {
                let _ = writeln!(out, "        → {} ({} → {})", next.target_table, next.column, target_column(next));
            }
        }
    }
    let pointed_by = to(links, schema, table);
    let _ = writeln!(out, "\n  pointed to by");
    if pointed_by.is_empty() {
        let _ = writeln!(out, "    nothing");
    }
    for l in &pointed_by {
        let _ = writeln!(out, "    ← {} ({} → {})", l.table, l.column, target_column(l));
        for next in to(links, &l.schema, &l.table) {
            if !is(&next.schema, &next.table, schema, table) {
                let _ = writeln!(out, "        ← {} ({} → {})", next.table, next.column, target_column(next));
            }
        }
    }
    out
}

/// The headings of [`joins`], in the reader's language.
pub struct Words<'a> {
    pub points_to: &'a str,
    pub pointed_to_by: &'a str,
}

/// One side of a link: `table.column` (the table alone when the column
/// isn't known).
fn end(table: &str, column: Option<&str>) -> String {
    column.map_or_else(|| table.to_string(), |c| format!("{table}.{c}"))
}

fn join(l: &Link) -> (String, String) {
    (end(&l.table, Some(&l.column)), end(&l.target_table, l.target_column.as_deref()))
}

/// `table`'s own links drawn for people: each foreign key as the join it
/// makes, `a.column → b.column`, the arrows lined up. One step each way:
/// the neighbours' links are theirs (`f` on them).
pub fn joins(links: &[Link], schema: &str, table: &str, words: &Words) -> String {
    let dedup = |links: Vec<&Link>| {
        let mut seen = std::collections::HashSet::new();
        links.into_iter().map(join).filter(|j| seen.insert(j.clone())).collect::<Vec<_>>()
    };
    let (out_links, in_links) = (dedup(from(links, schema, table)), dedup(to(links, schema, table)));
    let width = out_links.iter().chain(&in_links).map(|(from, _)| from.chars().count()).max().unwrap_or(0);
    let mut out = String::new();
    section(&mut out, words.points_to, &out_links, width);
    out.push('\n');
    section(&mut out, words.pointed_to_by, &in_links, width);
    out
}

/// A heading and its joins, or a dash under it: no word for none, as
/// "nothing" doesn't fit every language's heading.
fn section(out: &mut String, heading: &str, joins: &[(String, String)], width: usize) {
    let _ = writeln!(out, "{heading}");
    if joins.is_empty() {
        let _ = writeln!(out, "  –");
    }
    for (from, to) in joins {
        let pad = width - from.chars().count();
        let _ = writeln!(out, "  {from}{} → {to}", " ".repeat(pad));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Related tables made from each engine's own foreign keys, as
    /// `Database::links` reads them (the shape this module relies on).
    #[tokio::test]
    async fn describes_the_links_each_engine_reads() {
        use crate::db::Engine;
        use crate::db::tests::{drop_linked_tables, linked_tables, own_live_db};
        for engine in Engine::BUILT {
            let Some((db, _)) = own_live_db(engine, "podelis_related").await else { continue };
            linked_tables(&db, "rel_parent", "rel_child").await;
            let links = db.links().await.unwrap();
            let text = describe(&links, "", "rel_parent");
            assert!(text.contains("← rel_child (parent_id → id)"), "{engine:?}: {text}");
            drop_linked_tables(&db, "rel_parent", "rel_child").await;
        }
    }

    fn link(table: &str, column: &str, target: &str) -> Link {
        Link {
            schema: "s".into(),
            table: table.into(),
            column: column.into(),
            target_schema: "s".into(),
            target_table: target.into(),
            target_column: Some("id".into()),
        }
    }

    #[test]
    fn two_steps_each_way() {
        let links = [
            link("orders", "customer_id", "customers"),
            link("customers", "region_id", "regions"),
            link("order_items", "order_id", "orders"),
            link("shipments", "order_item_id", "order_items"),
            // Back to the table itself: not repeated as its own neighbour.
            link("customers", "last_order_id", "orders"),
        ];
        assert_eq!(
            describe(&links, "s", "orders"),
            "orders\n\n  points to\n    → customers (customer_id → id)\n        → regions (region_id → id)\n\n  \
             pointed to by\n    ← order_items (order_id → id)\n        ← shipments (order_item_id → id)\n    \
             ← customers (last_order_id → id)\n"
        );
        assert!(describe(&links, "", "regions").contains("points to\n    nothing"));
    }

    #[test]
    fn joins_for_people_are_the_tables_own_both_ends_named() {
        let links = [
            link("customer", "rep_id", "employee"),
            link("employee", "reports_to", "employee"),
            link("invoice", "customer_id", "customer"),
            link("invoice_line", "invoice_id", "invoice"),
            // The neighbours' own links (reports_to, invoice_line) aren't said.
            link("employee", "last_customer_id", "customer"),
        ];
        let words = Words { points_to: "Points to", pointed_to_by: "Pointed to by" };
        assert_eq!(
            joins(&links, "s", "customer", &words),
            "Points to\n\
             \x20 customer.rep_id           → employee.id\n\
             \n\
             Pointed to by\n\
             \x20 invoice.customer_id       → customer.id\n\
             \x20 employee.last_customer_id → customer.id\n"
        );
        assert!(joins(&links, "", "invoice_line", &words).ends_with("Pointed to by\n  –\n"));
    }
}
