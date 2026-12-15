//! Windows over the query screen: the library, the server's sessions, the
//! AI's memory.

use super::*;
use crate::app::windows::memory::MemoryLine;
use podelis_ai::memory::Fact;
use podelis_ai::ontology::outline::SectionKind;

/// The library's tabs, the shown one marked, each with how many the search
/// finds there; their columns, to click.
fn library_tab_row(
    shown: crate::app::windows::library::LibraryTab,
    (saved, history): (usize, usize),
    x: u16,
) -> (Line<'static>, Vec<(u16, u16, crate::app::windows::library::LibraryTab)>) {
    use crate::app::windows::library::LibraryTab;
    let t = theme();
    let mut spans = vec![Span::raw(" ")];
    let mut at = x + 1;
    let mut columns = Vec::new();
    for (tab, title, n) in
        [(LibraryTab::Saved, t!("library.saved_tab"), saved), (LibraryTab::History, t!("library.history_tab"), history)]
    {
        let style = if tab == shown { bold(t.on_accent).bg(t.accent) } else { muted() };
        let text = format!(" {title} {n} ");
        let w = text.chars().count() as u16;
        columns.push((at, at + w, tab));
        at += w + 1;
        spans.push(Span::styled(text, style));
        spans.push(Span::raw(" "));
    }
    (Line::from(spans), columns)
}

/// A preview line, the part of it picked with the mouse (`sel`, from and
/// to as line and character) marked.
fn preview_line(text: &str, line: usize, sel: Option<((usize, usize), (usize, usize))>) -> Line<'static> {
    let t = theme();
    let chars: Vec<char> = text.chars().collect();
    let Some((a, b)) = sel.map(|(a, b)| if a <= b { (a, b) } else { (b, a) }) else {
        return Line::from(Span::styled(text.to_string(), muted()));
    };
    if line < a.0 || line > b.0 {
        return Line::from(Span::styled(text.to_string(), muted()));
    }
    let from = if line == a.0 { a.1.min(chars.len()) } else { 0 };
    let to = if line == b.0 { b.1.min(chars.len()) } else { chars.len() }.max(from);
    let part = |r: std::ops::Range<usize>| chars[r].iter().collect::<String>();
    Line::from(vec![
        Span::styled(part(0..from), muted()),
        Span::styled(part(from..to), fg(t.text_bright).bg(t.selection)),
        Span::styled(part(to..chars.len()), muted()),
    ])
}

/// When a library row was saved or ran: `changed`, for a saved one.
fn library_when(item: &LibraryItem, changed: Option<i64>, now: chrono::DateTime<chrono::Local>) -> String {
    let at = match item {
        LibraryItem::Saved(_) => changed,
        LibraryItem::History(_, at, _) => *at,
    };
    at.map(|at| when_label(at, now)).unwrap_or_default()
}

/// The library's rows as a table in `width` columns, and its header: the
/// query (a saved one's group and name first), then on History the
/// connection it ran on, then when.
fn library_rows(
    app: &App,
    items: &[LibraryItem],
    width: usize,
    tab: crate::app::windows::library::LibraryTab,
) -> (Line<'static>, Vec<ListItem<'static>>) {
    let t = theme();
    let now = chrono::Local::now();
    let history = tab == crate::app::windows::library::LibraryTab::History;
    // Each saved query by id, once: not a search of the library per row.
    let saved: std::collections::HashMap<_, _> = app.library.iter().map(|q| (&q.id, q)).collect();
    let whens: Vec<String> = items
        .iter()
        .map(|item| {
            let changed = if let LibraryItem::Saved(id) = item { saved.get(id).and_then(|q| q.changed) } else { None };
            library_when(item, changed, now)
        })
        .collect();
    let conns: Vec<String> = items
        .iter()
        .map(|item| match item {
            LibraryItem::History(_, _, Some(conn)) => conn.clone(),
            // Run before connections were kept.
            _ => "—".to_string(),
        })
        .collect();
    let (conn_head, when_head) = (t!("library.col_connection"), t!("library.col_when"));
    let widest =
        |texts: &[String], head: &str| texts.iter().map(|s| s.chars().count()).chain([head.chars().count()]).max();
    let when_w = widest(&whens, when_head).unwrap_or(0);
    // The query keeps at least half the width: the connection column is
    // narrowed for it, and left out where that's too narrow to say much.
    let room = (width / 4).min(24);
    let conn_w = widest(&conns, conn_head).unwrap_or(0).min(room);
    let history = history && room >= 6;
    // The columns after the query, two spaces before each, and a space at the edge.
    let right_w = when_w + 2 + if history { conn_w + 2 } else { 0 } + 1;
    let main_w = width.saturating_sub(right_w + 2);
    // Too narrow even for the time: the query alone.
    let narrow = main_w < width / 2;
    let (history, main_w) = if narrow { (false, width.saturating_sub(3)) } else { (history, main_w) };
    let column = |text: &str, w: usize| format!("  {:<w$}", truncate(text, w));
    let mut head = vec![Span::raw(" ".repeat(main_w + 2))];
    if history {
        head.push(Span::styled(column(conn_head, conn_w), dim()));
    }
    if !narrow {
        head.push(Span::styled(column(when_head, when_w), dim()));
    }
    let rows = items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let (icon, icon_style, group, name, sql) = match item {
                LibraryItem::Saved(id) => {
                    let Some(q) = saved.get(id) else { return ListItem::new("") };
                    let group = if q.group.is_empty() { String::new() } else { format!("{}/", q.group) };
                    ("★ ", fg(t.warn), group, q.name.clone(), q.sql.clone())
                }
                LibraryItem::History(sql, ..) => ("↺ ", dim(), String::new(), String::new(), sql.clone()),
            };
            // The group and name, two spaces, then as much of the SQL as fits.
            let gap = if name.is_empty() { "" } else { "  " };
            let head_len = group.chars().count() + name.chars().count() + gap.len();
            let sql = truncate(&one_line(&sql), main_w.saturating_sub(head_len));
            let pad = main_w.saturating_sub(head_len + sql.chars().count());
            let mut spans = vec![
                Span::styled(icon, icon_style),
                Span::styled(group, muted()),
                Span::styled(name.clone(), bold(t.text_bright)),
                Span::raw(gap),
                Span::styled(sql, if name.is_empty() { fg(t.text) } else { dim() }),
                Span::raw(" ".repeat(pad)),
            ];
            if history {
                spans.push(Span::styled(column(&conns[i], conn_w), muted()));
            }
            if !narrow {
                spans.push(Span::styled(column(&whens[i], when_w), dim()));
            }
            ListItem::new(Line::from(spans))
        })
        .collect();
    (Line::from(head), rows)
}

/// The F3 window: its tabs (saved queries ★, history ↺), the search box,
/// then the shown tab's rows.
pub(super) fn draw_library(f: &mut Frame, app: &mut App, area: Rect) {
    let t = theme();
    let Some(view) = &app.popups.library_view else { return };
    let rect = centered_box(area, fit(area.width * 4 / 5, 30, area.width), fit(area.height * 4 / 5, 8, area.height));
    f.render_widget(Clear, rect);
    // Whose: the project's (each project has its own).
    let title = match app.project() {
        Some(p) => format!("{} · {}", t!("library.title"), p.name),
        None => t!("library.title").to_string(),
    };
    let block = popup(&title, t.accent);
    let inner = block.inner(rect);
    f.render_widget(block, rect);
    let (saved_found, history_found) = app.library_matches();
    let counts = (saved_found.len(), history_found.len());
    let items = if view.tab == crate::app::windows::library::LibraryTab::Saved { saved_found } else { history_found };
    let selected = view.selected.min(items.len().saturating_sub(1));
    // The selected query's first lines, under the list: what it is,
    // without opening it (only with room left for the list).
    let preview = app.library_preview();
    let preview_h = if preview.is_empty() || inner.height < 12 { 0 } else { preview.len() as u16 + 1 };
    let [tabs, search, header_area, list, preview_area, hints] = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(0),
            Constraint::Length(preview_h),
            Constraint::Length(1),
        ])
        .areas(inner);
    let (tab_row, columns) = library_tab_row(view.tab, counts, tabs.x);
    f.render_widget(Paragraph::new(tab_row), tabs);
    let tab = view.tab;
    f.render_widget(
        Paragraph::new(Line::from(
            [vec![Span::styled(" / ", bold(t.accent))], input_spans(&view.query, fg(t.text_bright))].concat(),
        ))
        .style(Style::default().bg(t.inset)),
        search,
    );

    let (header, rows) = library_rows(app, &items, usize::from(list.width), tab);
    f.render_widget(Paragraph::new(header), header_area);
    app.hits.library_tabs = (tabs.y, columns);
    if rows.is_empty() {
        // Nothing saved yet: how to save, not "no matches".
        let none = if tab == crate::app::windows::library::LibraryTab::Saved && app.library.is_empty() {
            t!("library.none_saved")
        } else {
            t!("agents.no_matches")
        };
        f.render_widget(Paragraph::new(format!(" {none}")).style(dim()), list);
    } else {
        let offset = view.offset.min(selected);
        let mut state = ListState::default().with_selected(Some(selected)).with_offset(offset);
        f.render_stateful_widget(List::new(rows).highlight_style(Style::default().bg(t.active)), list, &mut state);
        app.hits.library_list = (list, state.offset());
        if let Some(view) = &mut app.popups.library_view {
            view.offset = state.offset();
        }
    }
    app.hits.library_preview = Rect::default();
    if preview_h > 0 {
        let w = usize::from(preview_area.width);
        let sel = app.popups.library_view.as_ref().and_then(|v| v.preview_sel);
        let mut lines = vec![Line::from(Span::styled("─".repeat(w), fg(t.line)))];
        lines.extend(preview.iter().enumerate().map(|(i, l)| preview_line(&truncate(l, w), i, sel)));
        f.render_widget(Paragraph::new(lines), preview_area);
        app.hits.library_preview =
            Rect { y: preview_area.y + 1, height: preview_area.height.saturating_sub(1), ..preview_area };
    }
    let Some(view) = &app.popups.library_view else { return };

    let hint = library_hint(view.confirm_delete, view.tab);
    f.render_widget(Paragraph::new(hint).style(Style::default().bg(t.inset)), hints);
}

/// The library's line of keys, or its question while deleting.
fn library_hint(confirm_delete: bool, tab: crate::app::windows::library::LibraryTab) -> Line<'static> {
    let t = theme();
    if confirm_delete {
        return Line::from(Span::styled(format!(" {}", t!("library.delete")), bold(t.warn)));
    }
    use crate::app::windows::library::{COPY_KEY, DELETE_KEY, LibraryTab, RENAME_CTRL};
    // A past run is opened (then saved, if it's to be kept), not renamed.
    if tab == LibraryTab::History {
        let keys = t!("library.history_keys", copy = crate::app::key_table::ctrl_label(COPY_KEY));
        return Line::from(Span::styled(format!(" {keys}"), dim()));
    }
    let rename = crate::app::key_table::ctrl_label(RENAME_CTRL);
    let keys = t!(
        "library.keys",
        rename = rename,
        delete = crate::app::key_table::ctrl_label(DELETE_KEY),
        copy = crate::app::key_table::ctrl_label(COPY_KEY)
    );
    Line::from(Span::styled(format!(" {keys}"), dim()))
}

/// When a library row was saved or ran, short: the time today, the day
/// this year, else the date.
fn when_label(at: i64, now: chrono::DateTime<chrono::Local>) -> String {
    use chrono::{Datelike, TimeZone};
    let Some(then) = chrono::Local.timestamp_opt(at, 0).single() else { return String::new() };
    if then.date_naive() == now.date_naive() {
        then.format("%H:%M").to_string()
    } else if then.year() == now.year() {
        then.format("%m-%d %H:%M").to_string()
    } else {
        then.format("%Y-%m-%d").to_string()
    }
}

/// The memory list's keys: with the ontology, its scope and the editor too.
fn list_hints(ontology: bool) -> String {
    use crate::app::key_table::hint_line;
    use crate::app::windows::memory::{MEMORY_KEYS, MemoryKey as M};
    let mut hints = vec![
        (M::Add, t!("memory.key_add")),
        (M::Change, t!("memory.key_change")),
        (M::Confirm, t!("memory.key_confirm")),
        (M::Forget, t!("memory.key_forget")),
    ];
    if ontology {
        hints.extend([(M::Scope, t!("memory.key_scope")), (M::Editor, t!("memory.key_editor"))]);
    }
    hints.push((M::Close, t!("memory.key_close")));
    hint_line(MEMORY_KEYS, &hints)
}

/// The keys of edits made in the editor: those that `failed` to load, or
/// else the plan of loading them.
fn edits_hints(failed: bool) -> String {
    use crate::app::key_table::hint_line;
    use crate::app::windows::memory::{EDITS_KEYS, EditsKey as E};
    if failed {
        hint_line(
            EDITS_KEYS,
            &[(E::EditAgain, t!("memory.key_edit_failed")), (E::Discard, t!("memory.key_discard_failed"))],
        )
    } else {
        hint_line(
            EDITS_KEYS,
            &[
                (E::Apply, t!("memory.key_apply")),
                (E::EditAgain, t!("memory.key_edit_again")),
                (E::Discard, t!("memory.key_discard_edits")),
            ],
        )
    }
}

/// The activity monitor: one line per session on the server.
pub(super) fn draw_activity(f: &mut Frame, app: &App, area: Rect) {
    let t = theme();
    let Some(view) = &app.popups.activity else { return };
    let rect = centered_box(area, area.width.saturating_sub(6).max(40), area.height.saturating_sub(4).max(8));
    f.render_widget(Clear, rect);
    let title = format!("{} · {}", t!("activity.title"), tn!("activity.sessions", view.rows.len()));
    let keys = {
        use crate::app::key_table::{UP_DOWN, hint_line};
        use crate::app::windows::activity::{ACTIVITY_KEYS, ActivityKey as A};
        let line = hint_line(
            ACTIVITY_KEYS,
            &[
                (A::Details, t!("activity.key_details")),
                (A::CancelQuery, t!("activity.key_cancel")),
                (A::EndSession, t!("activity.key_end")),
                (A::Refresh, t!("activity.key_refresh")),
                (A::Close, t!("activity.key_close")),
            ],
        );
        format!(" {UP_DOWN} {} · {line} ", t!("activity.key_select"))
    };
    let block = popup(&title, t.accent).title_bottom(Line::from(Span::styled(keys, dim())).right_aligned());
    let inner = block.inner(rect);
    f.render_widget(block, rect);
    let w = inner.width as usize;
    let mut lines = vec![Line::from(Span::styled(
        truncate(
            &format!(
                "{:<8} {:<12} {:<12} {:<20} {:>7} {:<18} {}",
                "ID",
                t!("activity.user"),
                t!("activity.database"),
                t!("activity.state"),
                t!("activity.time"),
                t!("activity.waiting"),
                t!("activity.query")
            ),
            w,
        ),
        bold(t.muted),
    ))];
    if let Some(e) = &view.error {
        lines.push(Line::from(Span::styled(e.clone(), fg(t.error))));
    }
    if let Some((id, kill)) = &view.confirm {
        let what = if *kill { t!("activity.end_session") } else { t!("activity.cancel_query") };
        lines.push(Line::from(vec![
            Span::styled(format!("{what} {id}? "), bold(t.error)),
            Span::styled(" y ", bold(t.on_accent).bg(t.error)),
            Span::styled(format!(" {}", t!("confirm.yes_other_no")), muted()),
        ]));
    }
    let rows = (inner.height as usize).saturating_sub(lines.len());
    let first = view.selected.saturating_sub(rows.saturating_sub(1));
    for (i, a) in view.rows.iter().enumerate().skip(first).take(rows) {
        let time = a.seconds.map_or_else(String::new, |s| match s {
            s if s >= 3600 => format!("{}h{:02}m", s / 3600, s % 3600 / 60),
            s if s >= 60 => format!("{}m{:02}s", s / 60, s % 60),
            s => format!("{s}s"),
        });
        let waiting = if a.blocked_by.is_empty() {
            a.wait.clone()
        } else {
            t!("activity.blocked_by", ids = a.blocked_by.iter().map(ToString::to_string).collect::<Vec<_>>().join(","))
        };
        let id = if a.own { format!("{}*", a.id) } else { a.id.to_string() };
        let text = format!(
            "{:<8} {:<12} {:<12} {:<20} {:>7} {:<18} {}",
            truncate(&id, 8),
            truncate(&a.user, 12),
            truncate(&a.database, 12),
            truncate(&a.state, 20),
            time,
            truncate(&waiting, 18),
            one_line(&a.query)
        );
        let style = if i == view.selected {
            bold(t.text_bright).bg(t.active)
        } else if !a.blocked_by.is_empty() {
            fg(t.error)
        } else if a.state == "active" || a.state == "query" {
            fg(t.text)
        } else {
            muted()
        };
        lines.push(Line::from(Span::styled(truncate(&text, w), style)));
    }
    if view.rows.iter().any(|a| a.own) {
        lines.push(Line::from(Span::styled(t!("activity.this_tab"), dim())));
    }
    f.render_widget(Paragraph::new(lines), inner);
}

/// `Ctrl+K y k`: the project's memory, a fact a line; a model's
/// suggestions, waiting to be confirmed, in orange. On a saved connection,
/// its database's ontology: a header line per table, column or term, its
/// facts under it, those about every database marked.
pub(super) fn draw_memory(f: &mut Frame, app: &App, area: Rect) {
    let t = theme();
    let Some(view) = &app.popups.memory_view else { return };
    let width = fit(100, 40, area.width.saturating_sub(4));
    let rows =
        view.plan.as_ref().map_or(view.lines.len(), |(plan, _)| crate::gateway::ontology::plan_lines(plan).len());
    let height = fit(rows as u16 + 7, 10, area.height.saturating_sub(2));
    let rect = centered_box(area, width, height);
    f.render_widget(Clear, rect);
    let room = usize::from(width).saturating_sub(4);
    let project = app.project().map(|p| p.name.to_uppercase()).unwrap_or_default();
    let database = view.database.as_ref().map(|d| format!(" · {d}")).unwrap_or_default();
    if let Some((why, file)) = &view.failed_edit {
        let lines = vec![
            Line::from(Span::styled(truncate(&format!(" {why}"), room), fg(t.warn))),
            Line::default(),
            Line::from(Span::styled(
                truncate(&format!(" {}", t!("memory.edit_kept", path = file.display())), room),
                fg(t.text),
            )),
            Line::default(),
            Line::from(Span::styled(format!(" {}", edits_hints(true)), dim())),
        ];
        let title = format!("{} · {project}{database}", t!("memory.edit_failed_title"));
        return f.render_widget(Paragraph::new(lines).block(popup(&title, t.warn)), rect);
    }
    if let Some((plan, _)) = &view.plan {
        let all = crate::gateway::ontology::plan_lines(plan);
        // The keys stay in sight: the changes scroll above them.
        let room_rows = usize::from(height.saturating_sub(5)).max(1);
        let first = view.plan_scroll.min(all.len().saturating_sub(room_rows));
        view.plan_shown.set(room_rows.min(all.len()));
        let more = first + room_rows < all.len();
        let mut lines: Vec<Line> = all
            .into_iter()
            .skip(first)
            .take(room_rows)
            .map(|(head, text)| {
                if head {
                    Line::from(Span::styled(format!(" {text}"), bold(t.text_bright)))
                } else {
                    Line::from(Span::styled(truncate(&format!("   {text}"), room), fg(t.text)))
                }
            })
            .collect();
        if more {
            lines.push(Line::from(Span::styled(format!(" {}", t!("memory.plan_more")), fg(t.warn))));
        } else {
            lines.push(Line::default());
        }
        lines.push(Line::from(Span::styled(format!(" {}", edits_hints(false)), dim())));
        let title = format!("{} · {project}{database}", t!("memory.plan_title"));
        return f.render_widget(Paragraph::new(lines).block(popup(&title, t.warn)), rect);
    }
    let ontology = view.database.is_some();
    let mut lines = Vec::new();
    if view.loading {
        lines.push(Line::from(Span::styled(format!(" {}", t!("navigator.loading_tables")), dim())));
    } else if view.lines.is_empty() {
        lines.push(Line::from(Span::styled(format!(" {}", t!("memory.none")), dim())));
    } else if ontology && !view.lines.iter().any(|l| l.fact().is_some()) {
        lines.push(Line::from(Span::styled(format!(" {}", t!("memory.ontology_none")), dim())));
    }
    let shown = usize::from(height.saturating_sub(6)).saturating_sub(lines.len());
    let first = view.selected.saturating_sub(shown.saturating_sub(1));
    for (i, line) in view.lines.iter().enumerate().skip(first).take(shown) {
        let mut line = match line {
            MemoryLine::Header { kind, subject } => header_line(*kind, subject, room),
            MemoryLine::Fact { fact, section } => fact_line(fact, *section, room),
        };
        if i == view.selected {
            line = line.style(Style::default().bg(t.active));
        }
        lines.push(line);
    }
    lines.push(Line::default());
    if let Some(input) = &view.adding {
        let (mark, help) =
            if view.editing.is_some() { (" ✎ ", t!("memory.edit_help")) } else { (" + ", t!("memory.add_help")) };
        lines.push(Line::from(
            [vec![Span::styled(mark, bold(t.accent))], input_spans(input, fg(t.text_bright))].concat(),
        ));
        lines.push(Line::from(Span::styled(format!(" {help}"), dim())));
    } else {
        lines.push(Line::from(Span::styled(format!(" {}", t!("memory.shown")), dim())));
        lines.push(Line::from(Span::styled(format!(" {}", list_hints(ontology)), dim())));
    }
    let name = if ontology { t!("memory.ontology_title") } else { t!("memory.title") };
    let title = format!("{name} · {project}{database}");
    f.render_widget(Paragraph::new(lines).block(popup(&title, t.accent)), rect);
}

/// A table's, column's or term's line in the ontology, or a group's (the
/// suggestions, the stale facts).
fn header_line(kind: SectionKind, subject: &str, room: usize) -> Line<'static> {
    let t = theme();
    let text = match kind {
        SectionKind::Suggested => format!(" {}", t!("memory.suggested")),
        SectionKind::Stale => format!(" {}", t!("memory.stale")),
        SectionKind::Column => format!("   {subject}"),
        _ => format!(" {} {subject}", kind.as_str()),
    };
    let style = match kind {
        SectionKind::Suggested | SectionKind::Stale => bold(t.warn),
        SectionKind::Column => fg(t.text_bright),
        _ => bold(t.text_bright),
    };
    Line::from(Span::styled(truncate(&text, room), style))
}

/// A fact's line: in an ontology, under its header (`relation value`, and
/// whether it's about every database); in the project's list, whole, with
/// who said it.
fn fact_line(fact: &Fact, section: Option<SectionKind>, room: usize) -> Line<'static> {
    let t = theme();
    let confirmed = fact.confirmed;
    let ontology = section.is_some();
    let grouped = section.is_some_and(|s| !matches!(s, SectionKind::Suggested | SectionKind::Stale));
    let text = if grouped {
        let indent = if section == Some(SectionKind::Column) { "       " } else { "     " };
        format!("{indent}{} {}", fact.relation, fact.value)
    } else {
        format!("{}{} {} {}", if ontology { "     " } else { " " }, fact.subject, fact.relation, fact.value)
    };
    // The fact comes first: a long source (a migrations folder's path)
    // gets what's left of the row (16 at least), its end kept.
    let every = ontology && fact.database.is_empty();
    let tail = if confirmed { String::new() } else { format!(", {}", t!("memory.not_confirmed")) };
    let scope = if every { format!(" · {}", t!("memory.every_database")) } else { String::new() };
    let left = room.saturating_sub(text.chars().count() + tail.len() + scope.len() + 4).max(16);
    let source = truncate_start(&fact.source, left);
    let who = format!("  · {source}{scope}{tail}");
    let text = truncate(&text, room.saturating_sub(who.chars().count()));
    let style = if confirmed { fg(t.text) } else { fg(t.warn) };
    Line::from(vec![Span::styled(text, style), Span::styled(who, dim())])
}
