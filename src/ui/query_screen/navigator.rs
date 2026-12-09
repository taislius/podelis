//! `NAVIGATOR`: filter line, TABLES / VIEWS sections, tables
//! with row estimates, expanded columns with their types.

use crate::app::{SchemaPanel, SchemaSort};
use crate::ui::*;

pub(in crate::ui) fn draw_schema(f: &mut Frame, app: &mut App, area: Rect) {
    let t = theme();
    let focused = app.focus == Focus::Schema;
    let count = app.connection.schema.as_ref().map_or(0, |s| s.tables.len());
    let info = if app.connection.schema.as_ref().is_some_and(|s| s.loading) {
        t!("navigator.loading").to_string()
    } else {
        match app.connection.schema.as_ref().map_or(SchemaSort::Name, |s| s.sort) {
            SchemaSort::Name => t!("navigator.objects", count = count),
            sort => t!("navigator.objects_by", count = count, order = sort.label()),
        }
    };
    // " NAVIGATOR " plus the info must fit on the top border.
    let info = if area.width as usize >= 14 + info.chars().count() { info } else { String::new() };
    let info = if app.panes.zoomed { format!("{} · {info}", t!("pane.zoomed")) } else { info };
    let block = pane(t!("navigator.title"), &info, focused);
    let inner = block.inner(area);
    f.render_widget(block, area);
    let [filter, database, tree] = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Length(1), Constraint::Min(0)])
        .areas(inner);

    app.hits.schema_filter = filter;
    // Set where the tree's drawn: none drawn, none to click (or open a
    // menu at).
    app.hits.schema_list = Rect::default();
    draw_database_line(f, app, database, focused);

    // Filter line.
    let line = match &app.connection.schema {
        Some(s) if s.filter_editing => {
            Line::from([vec![Span::raw(" / ")], input_spans(&s.filter, fg(t.text_bright))].concat())
        }
        Some(s) if !s.filter.is_empty() => Line::styled(format!(" / {}", s.filter.text()), bold(t.accent)),
        _ => Line::styled(format!(" / {}", t!("navigator.filter")), dim()),
    };
    f.render_widget(Paragraph::new(line).style(Style::default().bg(t.inset)), filter);
    // A filter with text: `×` at its end clears it (a click, or Esc).
    let filtered = app.connection.schema.as_ref().is_some_and(|s| !s.filter.is_empty());
    let (clear, width) = (" Esc × ", 7);
    app.hits.schema_filter_clear = None;
    if filtered && filter.width > width + 12 {
        let at = Rect { x: filter.right() - width, width, ..filter };
        f.render_widget(Paragraph::new(Span::styled(clear, dim())).style(Style::default().bg(t.inset)), at);
        app.hits.schema_filter_clear = Some(at);
        // While it's typed: Tab stops typing, so d, s… act on the one picked.
        let typed = app.connection.schema.as_ref().map_or(0, |s| s.filter.text().chars().count());
        let tab = format!("{} ", t!("navigator.filter_tab"));
        let tab_w = tab.chars().count() as u16;
        let editing = app.connection.schema.as_ref().is_some_and(|s| s.filter_editing);
        if editing && filter.width > width + tab_w + typed as u16 + 6 {
            let at = Rect { x: at.x - tab_w, width: tab_w, ..filter };
            f.render_widget(Paragraph::new(Span::styled(tab, dim())).style(Style::default().bg(t.inset)), at);
        }
    }

    // Never a blank tree: where things stand, in words.
    let Some(panel) = &app.connection.schema else {
        let (said, style) = match app.tab_connection_failure() {
            Some((name, why)) => (t!("navigator.no_connection", name = name, e = why), fg(t.error)),
            None if app.connected() => (t!("navigator.loading_tables").to_string(), dim()),
            None if !app.reconnecting().is_empty() => (t!("bar.reconnecting").to_string(), dim()),
            None => (t!("navigator.not_connected").to_string(), dim()),
        };
        f.render_widget(Paragraph::new(format!(" {said}")).style(style).wrap(Wrap { trim: true }), tree);
        return;
    };
    if let Some(e) = &panel.error {
        let lines = vec![Line::styled(e.clone(), fg(t.error)), Line::styled(t!("navigator.retry").to_string(), dim())];
        f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), tree);
        return;
    }
    if panel.tables.is_empty() {
        let loading = match panel.loading_since.map(|s| s.elapsed().as_secs()) {
            Some(s) if s >= 2 => t!("navigator.loading_for", s = s),
            _ => t!("navigator.loading_tables").to_string(),
        };
        let msg = format!(" {}", if panel.loading { loading } else { t!("navigator.no_tables").to_string() });
        f.render_widget(Paragraph::new(msg).style(dim()), tree);
        return;
    }

    let width = tree.width as usize;
    let show_schema = app.engine().capabilities().schemas;
    // Only the rows on screen are built: a big database has tens of
    // thousands of tables.
    let nodes = panel.nodes();
    let height = tree.height as usize;
    let Some(panel) = &mut app.connection.schema else { return };
    let offset = panel.scroll_into_view(&nodes, height);
    let panel = &*panel;
    let items: Vec<ListItem> =
        nodes.into_iter().skip(offset).take(height).map(|node| schema_item(panel, node, width, show_schema)).collect();

    let highlight = if focused { bold(t.text_bright).bg(t.active) } else { Style::default().bg(t.inset) };
    let mut state = ListState::default().with_selected(panel.selected.checked_sub(offset));
    f.render_stateful_widget(List::new(items).highlight_style(highlight), tree, &mut state);
    app.hits.schema_list = tree;
    app.hits.schema_offset = offset;
}

/// The database the tables belong to, like the design's tree root.
fn draw_database_line(f: &mut Frame, app: &mut App, database: Rect, focused: bool) {
    let t = theme();
    let form = &app.connection.form;
    let db_name = if form.engine.is_file_based() {
        std::path::Path::new(&form.host).file_name().map_or(form.host.clone(), |n| n.to_string_lossy().into_owned())
    } else if form.database.is_empty() {
        t!("navigator.default_database").to_string()
    } else {
        form.database.clone()
    };
    // The status bar shows the server and version. The databases to pick
    // from, where there are (a file has its one), said on the right.
    let width = database.width as usize;
    let hint = if form.engine.is_file_based() { String::new() } else { t!("navigator.pick_database").to_string() };
    let hint_width = hint.chars().count() + 1;
    let name = truncate(&db_name, width.saturating_sub(4));
    let mut spans =
        vec![Span::styled(" ▼ ", dim()), Span::styled(name.clone(), if focused { bold(t.ident) } else { muted() })];
    let used = 3 + name.chars().count();
    if !hint.is_empty() && used + hint_width <= width {
        spans.push(Span::raw(" ".repeat(width - used - hint_width + 1)));
        spans.push(Span::styled(hint, dim()));
    }
    f.render_widget(Paragraph::new(Line::from(spans)), database);
    app.hits.schema_database = database;
}

/// A function's or other object's mark before its name, and its kind
/// after it, short.
fn routine_marks(routine: &crate::db::RoutineInfo) -> (&'static str, String) {
    let kind = match routine.kind.as_str() {
        "procedure" => "proc",
        "function" => "fn",
        "sequence" => "seq",
        "aggregate" => "agg",
        other => other,
    };
    (if routine.is_function() { "  ƒ " } else { "  ◦ " }, kind.to_string())
}

/// One row of the tree: a name on the left, details right-aligned.
fn schema_item(panel: &SchemaPanel, node: SchemaNode, width: usize, show_schema: bool) -> ListItem<'static> {
    let t = theme();
    let row = |left, right, right_style| row(left, right, right_style, width);
    match node {
        SchemaNode::Section(section) => {
            let title = format!(
                " {}",
                match section {
                    SchemaSection::Tables => t!("navigator.tables"),
                    SchemaSection::Views => t!("navigator.views"),
                    SchemaSection::System => t!("navigator.system"),
                    SchemaSection::Routines => t!("navigator.functions"),
                    SchemaSection::Objects => t!("navigator.other_objects"),
                }
            );
            let n = match section {
                SchemaSection::Routines => panel.routines.iter().filter(|r| r.is_function()).count(),
                SchemaSection::Objects => panel.routines.iter().filter(|r| !r.is_function()).count(),
                _ => panel.tables.iter().filter(|t| section.holds(&t.info)).count(),
            };
            ListItem::new(row(vec![Span::styled(title, bold(t.muted))], n.to_string(), dim()))
                .style(Style::default().bg(t.inset))
        }
        SchemaNode::Table(i) => {
            let table = &panel.tables[i];
            // System tables can share a name with the user's (MySQL's
            // information_schema.tables), so they always show their schema.
            let qualify = table.info.schema != "main" && (table.info.system || show_schema);
            let name = if qualify && table.info.schema != "public" {
                format!("{}.{}", table.info.schema, table.info.name)
            } else {
                table.info.name.clone()
            };
            // A table: `+` closed, `−` open (so one with no columns shown,
            // or still loading them, reads as open too).
            let (icon, name_style) = match (table.info.is_view, table.info.system) {
                (true, false) => ("◇ ", fg(t.ident)),
                (true, true) => ("◇ ", muted()),
                (false, system) => {
                    (if table.expanded { "− " } else { "+ " }, if system { muted() } else { fg(t.text) })
                }
            };
            let right = if table.info.is_view {
                t!("navigator.view").to_string()
            } else if panel.sort == SchemaSort::Size {
                table.info.bytes.map(human_bytes).unwrap_or_default()
            } else {
                table.info.rows.map(human_count).unwrap_or_default()
            };
            let name = truncate(&name, width.saturating_sub(right.chars().count() + 6));
            ListItem::new(row(
                vec![Span::styled(format!("  {icon}"), dim()), Span::styled(name, name_style)],
                right,
                dim(),
            ))
        }
        SchemaNode::Column(i, c) => {
            let table = &panel.tables[i];
            let col = &table.columns[c];
            let mut right = col.data_type.to_lowercase();
            if let Some(kept) = &col.generated {
                right.push(' ');
                right.push_str(kept);
            }
            if col.primary_key {
                right.push_str(" PK");
            }
            if let Some(target) = table.foreign_key(&col.name) {
                right = truncate(&format!("→ {target}"), width / 2);
            }
            let name = truncate(&col.name, width.saturating_sub(right.chars().count() + 9));
            let name_style = if col.primary_key { bold(t.number) } else { fg(t.text) };
            ListItem::new(row(
                vec![Span::styled("      ◇ ", dim()), Span::styled(name, name_style)],
                right,
                if col.primary_key { fg(t.accent) } else { dim() },
            ))
        }
        SchemaNode::Index(i, x) => index_item(panel, i, x, width),
        SchemaNode::Routine(r) => {
            let routine = &panel.routines[r];
            let (icon, right) = routine_marks(routine);
            let name = if show_schema && routine.schema != "public" {
                format!("{}.{}", routine.schema, routine.name)
            } else {
                routine.name.clone()
            };
            let name = truncate(&name, width.saturating_sub(right.chars().count() + 6));
            ListItem::new(row(vec![Span::styled(icon, dim()), Span::styled(name, fg(t.ident))], right, dim()))
        }
    }
}

/// A row of the tree `width` wide: `left`, then `right` at its end.
fn row(left: Vec<Span<'static>>, right: String, right_style: Style, width: usize) -> Line<'static> {
    let used: usize = left.iter().map(|s| cells(&s.content)).sum::<usize>() + cells(&right) + 1;
    let mut spans = left;
    spans.push(Span::raw(" ".repeat(width.saturating_sub(used).max(1))));
    spans.push(Span::styled(right, right_style));
    Line::from(spans)
}

/// An index's row under its table: its name first, then whether it's
/// unique, then its columns, as far as they fit.
fn index_item(panel: &SchemaPanel, i: usize, x: usize, width: usize) -> ListItem<'static> {
    let ix = &panel.tables[i].details.as_ref().expect("index rows come from details").indexes[x];
    let kind = if ix.primary {
        " PK".to_string()
    } else if ix.unique {
        format!(" {}", t!("navigator.unique"))
    } else {
        String::new()
    };
    // Its name first; then whether it's primary or unique, which stays
    // (the name gives way to it, down to a few letters), then its columns,
    // as far as they fit beside it.
    let room = width.saturating_sub(9);
    let after_name = room.saturating_sub(cells(&ix.name) + 1);
    let full = format!("({}){kind}", ix.columns);
    let right = if cells(&full) <= after_name {
        full
    } else if !kind.is_empty() && room >= cells(kind.trim()) + 1 + 4 {
        kind.trim().to_string()
    } else {
        String::new()
    };
    let name = truncate_cols(&ix.name, room.saturating_sub(cells(&right) + usize::from(!right.is_empty())));
    ListItem::new(row(vec![Span::styled("      ≡ ", dim()), Span::styled(name, muted())], right, dim(), width))
}
