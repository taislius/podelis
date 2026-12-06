//! `QUERY`: line-number gutter, underlined current line, syntax
//! colours, and an execution-controls bar; plus the autocomplete popup.

use std::cell::RefCell;
use std::ops::Range;

use crate::config::keys::Action;
use crate::db::Engine;
use crate::sql::analyze::HintSource;
use crate::text_editor::Pos;
use crate::ui::*;
use unicode_width::UnicodeWidthStr as _;

pub(in crate::ui) fn highlight_style(hl: Highlight) -> Style {
    let t = theme();
    match hl {
        Highlight::Plain => fg(t.text),
        Highlight::Keyword => fg(t.keyword),
        Highlight::Function => fg(t.function),
        Highlight::Table => fg(t.ident),
        Highlight::String => fg(t.string),
        Highlight::Number => fg(t.number),
        Highlight::Comment => fg(t.dim).add_modifier(Modifier::ITALIC),
    }
}

/// Draws the editor pane and returns the cursor's screen position.
pub(in crate::ui) fn draw_editor(f: &mut Frame, app: &mut App, area: Rect) -> Option<(u16, u16)> {
    let t = theme();
    let focused = app.focus == Focus::Editor;
    let info = [
        app.panes.zoomed.then_some(t!("pane.zoomed")),
        app.panes.statement_zoom.then_some(t!("editor.statement_alone")),
        app.vim_mode().map(crate::app::VimMode::label),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    // No line/column readout: the gutter already marks the current line.
    let mut block = pane(t!("editor.title"), &info, focused);
    if app.connection.mode == ConnectionMode::Production {
        block = block.border_style(fg(t.error));
    }
    let inner = block.inner(area);
    f.render_widget(block, area);
    let [tabs, code, controls] = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Min(0), Constraint::Length(1)])
        .areas(inner);
    // Run buttons on the right of the tab row; the tabs get the rest.
    let buttons = run_buttons(app, tabs.width);
    let buttons_w = buttons.iter().map(|(label, _)| label.chars().count() as u16).sum::<u16>();
    let [tabs, run] = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Min(0), Constraint::Length(buttons_w)])
        .areas(tabs);
    app.hits.run_buttons = draw_run_buttons(f, &buttons, run);
    let (tab_hits, tab_more, new_tab) = draw_tabs(f, app, tabs);
    app.hits.editor = area;
    app.hits.tabs = tab_hits;
    app.hits.tab_more = tab_more;
    app.hits.tabs_y = tabs.y;
    app.hits.new_tab = new_tab;

    let gutter_width = (app.tab.editor.lines().len().to_string().len() as u16 + 2).max(4);
    let [gutter, text_area] = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(gutter_width.min(code.width)), Constraint::Min(0)])
        .areas(code);
    // One column of padding between gutter and text.
    let text_area = Rect {
        x: text_area.x.saturating_add(1).min(text_area.right()),
        width: text_area.width.saturating_sub(1),
        ..text_area
    };

    app.hits.editor_text = text_area;
    app.tab.editor.scroll_to_cursor(text_area.height as usize, text_area.width as usize);
    app.panes.editor_height = text_area.height as usize;
    // Zoomed to a statement: only its rows, from its first.
    let rows = statement_rows(app);
    if let Some((first, last)) = rows {
        let height = text_area.height as usize;
        let ed = &mut app.tab.editor;
        // As much of it in sight as fits, the cursor always.
        let fits_from = (last + 1).saturating_sub(height).max(first);
        ed.scroll_row = ed.scroll_row.clamp(first, fits_from);
        if ed.cursor_row < ed.scroll_row {
            ed.scroll_row = ed.cursor_row;
        } else if ed.cursor_row >= ed.scroll_row + height {
            ed.scroll_row = ed.cursor_row + 1 - height;
        }
    }
    let (scroll_row, cursor_row) = (app.tab.editor.scroll_row, app.tab.editor.cursor_row);
    let shown_rows = rows.map_or(text_area.height as usize, |(_, last)| (last + 1).saturating_sub(scroll_row));

    // Gutter, with the current line's number picked out.
    let numbers: Vec<Line> = (scroll_row..app.tab.editor.lines().len())
        .take((gutter.height as usize).min(shown_rows))
        .map(|row| {
            let style = if row == cursor_row { bold(t.accent).bg(t.selected) } else { dim() };
            Line::from(Span::styled(format!("{:>w$} ", row + 1, w = gutter_width as usize - 1), style))
        })
        .collect();
    f.render_widget(Paragraph::new(numbers).style(Style::default().bg(t.inset)), gutter);

    let lines = editor_lines(app, scroll_row, (text_area.height as usize).min(shown_rows));
    f.render_widget(Paragraph::new(lines).scroll((0, app.tab.editor.scroll_col as u16)), text_area);

    // The current line: a faint underline across the pane, under the text
    // (cells already underlined, e.g. an error, keep theirs).
    if cursor_row >= scroll_row && ((cursor_row - scroll_row) as u16) < text_area.height {
        let y = text_area.y + (cursor_row - scroll_row) as u16;
        let buf = f.buffer_mut();
        for x in gutter.right()..code.right() {
            if let Some(cell) = buf.cell_mut((x, y))
                && !cell.modifier.contains(Modifier::UNDERLINED)
            {
                cell.modifier.insert(Modifier::UNDERLINED);
                cell.underline_color = t.line;
            }
        }
    }

    draw_controls(f, app, controls);

    // Scrolled away from the cursor (the wheel): no cursor on screen.
    if !focused
        || text_area.width == 0
        || text_area.height == 0
        || !app.tab.editor.cursor_in_view(text_area.height as usize)
    {
        return None;
    }
    let x = text_area.x + (app.tab.editor.cursor_display_col() - app.tab.editor.scroll_col) as u16;
    let y = text_area.y + (app.tab.editor.cursor_row - app.tab.editor.scroll_row) as u16;
    // Under a popup (the command menu, a confirmation…) the terminal's
    // cursor would blink through it; autocomplete is typed in the editor.
    let covered = app.help.visible || app.top_overlay().is_some_and(|o| o != crate::app::Overlay::Completion);
    if !covered {
        f.set_cursor_position((x, y));
    }
    Some((x, y))
}

/// The rows the statement zoom shows (first and last): the selected lines,
/// else the statement at the cursor's, and the cursor's row in any case
/// (it may sit in the blank between two statements).
fn statement_rows(app: &App) -> Option<(usize, usize)> {
    if !app.panes.statement_zoom {
        return None;
    }
    let ed = &app.tab.editor;
    let cursor = ed.cursor_row;
    let (first, last) = if let Some(((r0, _), (r1, _))) = ed.selection() {
        (r0, r1)
    } else {
        let text = ed.text();
        let range = crate::language::statement_range(&text, ed.cursor_offset(), app.engine());
        range.map_or((cursor, cursor), |r| (ed.pos_of_offset(r.start).0, ed.pos_of_offset(r.end).0))
    };
    Some((first.min(cursor), last.max(cursor)))
}

/// The visible rows of the editor's text (`count` from `first`) as styled
/// lines: syntax colours, then the error and hint underlines, find matches,
/// the bracket pair and the selection. Only the text up to the last visible
/// row is highlighted, so a long script costs little more than a short one.
fn editor_lines(app: &App, first: usize, count: usize) -> Vec<Line<'static>> {
    let t = theme();
    let text = app.tab.editor.text();
    let selection = app.tab.editor.selection();
    let selected = Style::default().bg(t.selection);
    let error =
        app.tab.error_marker.map(|(a, b)| (a, b, fg(t.error).add_modifier(Modifier::UNDERLINED | Modifier::BOLD)));
    // Underline the word the syntax hint points at.
    let hint = app.tab.syntax_hint.as_ref().and_then(|h| h.offset).map(|offset| {
        let start = offset.min(text.len());
        let word = text[start..].find(|c: char| c.is_whitespace()).unwrap_or(text.len() - start);
        let guessed = word.max(text[start..].chars().next().map_or(0, char::len_utf8));
        let end = (start + app.tab.syntax_hint.as_ref().and_then(|h| h.len).unwrap_or(guessed)).min(text.len());
        let color =
            if app.tab.syntax_hint.as_ref().is_some_and(|h| h.source == HintSource::Server) { t.error } else { t.warn };
        (
            app.tab.editor.pos_of_offset(start),
            app.tab.editor.pos_of_offset(end),
            fg(color).add_modifier(Modifier::UNDERLINED),
        )
    });
    // Find matches on screen (a common word can match tens of thousands of
    // times in a long script), and the bracket pair at the cursor.
    let found = Style::default().bg(t.selected).add_modifier(Modifier::UNDERLINED);
    let ed = &app.tab.editor;
    let shown_start = ed.line_start(first.min(ed.lines().len()));
    let shown_end = ed.line_start((first + count).min(ed.lines().len()));
    let matches = app.find_matches().0;
    let from = matches.partition_point(|m| m.end < shown_start);
    let to = matches.partition_point(|m| m.start <= shown_end);
    let marks: Vec<(Pos, Pos, Style)> = matches[from..to.max(from)]
        .iter()
        .map(|m| (app.tab.editor.pos_of_offset(m.start), app.tab.editor.pos_of_offset(m.end), found))
        .chain(app.tab.editor.matching_bracket().into_iter().flat_map(|(a, b)| {
            let style = bold(t.accent).bg(t.selected);
            [(a, (a.0, a.1 + 1), style), (b, (b.0, b.1 + 1), style)]
        }))
        .collect();
    // One row past the last visible one, so a name at the end of it can
    // still see a `(` on the next line (and be coloured as a function).
    let last = (first + count).min(app.tab.editor.lines().len());
    let end = app.tab.editor.line_start((last + 1).min(app.tab.editor.lines().len())).min(text.len());
    // Questions for the model (`-- ? …`): in the accent, not dim comments,
    // so they read as something Ctrl+K q acts on.
    let rows = highlighted_rows(&text, end, app.engine(), first, count);
    let questions = question_rows(&text, &rows, first);
    let lines: Vec<Line> = rows
        .into_iter()
        .enumerate()
        .map(|(i, frags)| {
            let row = first + i;
            let question = questions.get(i).copied().unwrap_or(false);
            let mut spans: Vec<Span<'static>> = frags
                .into_iter()
                .map(|(range, hl)| {
                    let style = if question && hl == Highlight::Comment { fg(t.accent) } else { highlight_style(hl) };
                    Span::styled(text[range].to_string(), style)
                })
                .collect();
            for ((r0, c0), (r1, c1), style) in [error, hint].into_iter().flatten().chain(marks.iter().copied()) {
                if (r0..=r1).contains(&row) {
                    let from = if row == r0 { c0 } else { 0 };
                    let to = if row == r1 { c1 } else { usize::MAX };
                    spans = overlay(spans, from, to, style);
                }
            }
            if let Some(((r0, c0), (r1, c1))) = selection
                && (r0..=r1).contains(&row)
            {
                let from = if row == r0 { c0 } else { 0 };
                let to = if row == r1 { c1 } else { usize::MAX };
                spans = overlay(spans, from, to, selected);
                if row < r1 {
                    // Show the selected line break.
                    spans.push(Span::styled(" ", selected));
                }
            }
            Line::from(spans)
        })
        .collect();
    lines
}

/// Highlighted text, kept between frames: most frames (cursor moves,
/// scrolling, redraws) don't change the text, and an edit only changes the
/// lines from it on. Highlighting the start of a long script again on every
/// frame made typing lag.
struct Highlighted {
    engine: Engine,
    /// The text that was highlighted: the editor's, up to some row.
    text: String,
    /// Each line's fragments, as byte ranges into `text`.
    lines: Vec<Vec<(Range<usize>, Highlight)>>,
    /// Each line's start offset, and whether it's outside any comment,
    /// string or quoted name (so highlighting can restart there).
    starts: Vec<(usize, bool)>,
}

thread_local! {
    static HIGHLIGHTED: RefCell<Option<Highlighted>> = const { RefCell::new(None) };
}

/// Which of the rows drawn (`rows`, from `first`) are (in) questions for
/// the model, from their comments as highlighting found them: no second
/// pass over the text. A comment that goes on from above (a block's later
/// line) is read from its `/*`.
fn question_rows(text: &str, rows: &[Vec<(Range<usize>, Highlight)>], first: usize) -> Vec<bool> {
    let continues = |row: usize, at: usize| {
        HIGHLIGHTED.with_borrow(|c| {
            c.as_ref().and_then(|c| c.starts.get(row)).is_some_and(|&(start, clean)| start == at && !clean)
        })
    };
    rows.iter()
        .enumerate()
        .map(|(i, frags)| {
            frags.iter().filter(|(_, hl)| *hl == Highlight::Comment).any(|(range, _)| {
                let opened =
                    if continues(first + i, range.start) { text[..range.start].rfind("/*") } else { Some(range.start) };
                let Some(at) = opened else { return false };
                let rest = &text[at..];
                let comment = if let Some(inner) = rest.strip_prefix("/*") {
                    inner.find("*/").map_or(rest, |e| &rest[..e + 4])
                } else {
                    rest.split('\n').next().unwrap_or(rest)
                };
                let line_start = text[..at].rfind('\n').map_or(0, |n| n + 1);
                crate::app::query_screen::ask::asked(comment, text[line_start..at].trim().is_empty()).is_some()
            })
        })
        .collect()
}

/// Lines of context re-highlighted before an edit: enough for a table name
/// to see the FROM before it.
const CONTEXT_LINES: usize = 20;

/// Rows `first..first + count` of `text[..end]`, highlighted, reusing the
/// last frame's result for the lines before any change.
fn highlighted_rows(
    text: &str,
    end: usize,
    engine: Engine,
    first: usize,
    count: usize,
) -> Vec<Vec<(Range<usize>, Highlight)>> {
    HIGHLIGHTED.with_borrow_mut(|cache| {
        let cached = cache.take().filter(|c| c.engine == engine);
        let unchanged =
            cached.as_ref().is_some_and(|c| c.text.len() >= end && text.as_bytes().starts_with(c.text.as_bytes()));
        let fresh = if unchanged { cached.expect("checked above") } else { rehighlight(cached, text, end, engine) };
        let rows = fresh.lines.iter().skip(first).take(count).cloned().collect();
        *cache = Some(fresh);
        rows
    })
}

/// Highlights `text[..end]`, keeping `old`'s lines before the first change
/// (less one: a name there may see a `(` on the changed line) and redoing
/// the rest from a clean line start `CONTEXT_LINES` earlier.
fn rehighlight(old: Option<Highlighted>, text: &str, end: usize, engine: Engine) -> Highlighted {
    let (mut lines, mut starts, restart) = match old {
        Some(old) => {
            let same = common_prefix(old.text.as_bytes(), &text.as_bytes()[..end]);
            // The line the first change is on, then the one before it.
            let changed = old.starts.partition_point(|&(offset, _)| offset <= same).saturating_sub(1);
            let keep = changed.saturating_sub(1);
            let restart = (0..=keep.saturating_sub(CONTEXT_LINES)).rev().find(|&r| old.starts[r].1).unwrap_or(0);
            let (mut lines, mut starts) = (old.lines, old.starts);
            lines.truncate(keep);
            starts.truncate(keep);
            (lines, starts, restart)
        }
        None => (Vec::new(), Vec::new(), 0),
    };
    let from = starts.get(restart).map_or(0, |&(offset, _)| offset);
    let part = &text[from..end];
    let base = part.as_ptr() as usize;
    let (new_lines, clean) = crate::language::highlight_lines_and_starts(part, engine);
    // Line starts of the re-highlighted part, as offsets into `text`.
    let mut offset = from;
    let new_starts: Vec<(usize, bool)> = part
        .split('\n')
        .zip(clean)
        .map(|(line, clean)| {
            let start = offset;
            offset += line.len() + 1;
            (start, clean)
        })
        .collect();
    let skip = lines.len() - restart;
    lines.extend(new_lines.into_iter().skip(skip).map(|frags| {
        frags
            .into_iter()
            .map(|(s, hl)| {
                let start = from + (s.as_ptr() as usize - base);
                (start..start + s.len(), hl)
            })
            .collect()
    }));
    starts.extend(new_starts.into_iter().skip(skip));
    Highlighted { engine, text: text[..end].to_string(), lines, starts }
}

/// How many leading bytes `a` and `b` share, comparing in chunks.
fn common_prefix(a: &[u8], b: &[u8]) -> usize {
    const CHUNK: usize = 4096;
    let chunks = a.chunks(CHUNK).zip(b.chunks(CHUNK)).take_while(|(x, y)| x == y).count();
    let at = chunks * CHUNK;
    at + a[at.min(a.len())..].iter().zip(&b[at.min(b.len())..]).take_while(|(x, y)| x == y).count()
}

/// ` Find: foo█ │ Replace: bar   3/12 · ↵ next …` in place of the controls.
fn draw_find_bar(f: &mut Frame, app: &App, bar: &crate::app::FindBar, area: Rect) {
    let t = theme();
    let (matches, current) = app.find_matches();
    let field = |label: &str, input: &LineInput, active: bool| -> Vec<Span<'static>> {
        let mut spans =
            vec![Span::styled(format!(" {label} "), if active { bold(t.on_accent).bg(t.accent) } else { muted() })];
        spans.push(Span::raw(" "));
        if active {
            spans.extend(
                input_spans(input, fg(t.text_bright))
                    .into_iter()
                    .map(|s| Span::styled(s.content.into_owned(), s.style)),
            );
        } else {
            spans.push(Span::styled(input.text().to_string(), fg(t.text)));
        }
        spans.push(Span::raw(" "));
        spans
    };
    let count = match (matches.len(), current) {
        (0, _) if !bar.query.is_empty() => t!("find.no_matches").to_string(),
        (0, _) => String::new(),
        (n, Some(i)) => format!("{}/{n}", i + 1),
        (n, None) => t!("find.found", n = n),
    };
    let mut spans = field(t!("find.find"), &bar.query, !bar.in_replace);
    spans.extend(field(t!("find.replace"), &bar.replacement, bar.in_replace));
    spans.push(Span::styled(format!(" {count} "), bold(t.accent)));
    let help = if bar.in_replace { t!("find.replace_keys") } else { t!("find.find_keys") };
    spans.push(Span::styled(format!(" {help}"), dim()));
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

/// The tab strip: ` SQL name ● │ SQL other │ + `, the active tab
/// highlighted; names shrink when many tabs are open.
/// Each tab's x range and index, for clicks.
type TabHits = Vec<(u16, u16, usize)>;
/// An x range in the tab row.
type Cols = (u16, u16);

/// Whether the tabs are on more than one connection (each then says its).
fn tabs_on_several_connections(app: &App) -> bool {
    let mut conns = app.tabs.iter().filter_map(|t| t.conn);
    conns.next().is_some_and(|first| conns.any(|c| c != first))
}

/// Tab `i`'s spans with its name cut to `cols` screen columns: " SQL ", its
/// name, its connection's (with `connections`, when they're several) and
/// " …" (running while hidden).
fn tab_spans(app: &App, i: usize, cols: usize, connections: bool) -> Vec<Span<'static>> {
    let t = theme();
    let tab = &app.tabs[i];
    let active = i == app.active_tab;
    // No background: the thick line and the brighter name mark the active tab.
    let bg = t.inset;
    // Orange warns that the tab isn't in the library; saved tabs stay quiet.
    let saved_marker = if tab.saved_id.is_some() { muted() } else { fg(t.warn) };
    let mut name_style = if active { fg(t.text_bright) } else { muted() };
    if tab.saved_id.is_some() && app.tab_dirty(i) {
        name_style = name_style.add_modifier(Modifier::UNDERLINED).underline_color(t.warn);
    }
    let mut spans = vec![
        Span::styled(" SQL ", saved_marker.bg(bg)),
        Span::styled(truncate_cols(&tab.name, cols), name_style.bg(bg)),
    ];
    if connections && let Some(name) = tab.conn.and_then(|id| app.conn_name(id)) {
        spans.push(Span::styled(format!(" · {}", truncate_cols(&name, 14)), dim().bg(bg)));
    }
    if !active && app.tab_running(i) {
        spans.push(Span::styled(" …", fg(t.accent).bg(bg)));
    }
    spans.push(Span::styled(" ", Style::default().bg(bg)));
    spans
}

/// Returns where each tab, and the `+`, ended up.
fn draw_tabs(f: &mut Frame, app: &App, area: Rect) -> (TabHits, Vec<Cols>, Option<Cols>) {
    let t = theme();
    f.render_widget(Block::default().style(Style::default().bg(t.inset)), area);
    let tab_count = app.tabs.len();
    let bar = if app.connection.mode == ConnectionMode::Production {
        t.error
    } else if app.focus == Focus::Editor {
        t.accent
    } else {
        t.line
    };
    // The active tab's left line, drawn thick and joined to the pane's top
    // border above it; for the first tab it's the pane's own left border.
    let mark_line = |f: &mut Frame, x: u16, corner: bool| {
        if area.y == 0 || area.height == 0 || x >= f.area().right() {
            return;
        }
        for (y, symbol) in [(area.y - 1, if corner { "┎" } else { "┰" }), (area.y, "┃")] {
            let cell = &mut f.buffer_mut()[(x, y)];
            cell.set_symbol(symbol);
            cell.set_fg(bar);
        }
    };
    let width = |spans: &[Span]| spans.iter().map(Span::width).sum::<usize>();
    let several_connections = tabs_on_several_connections(app);
    let tab_spans = |i: usize, cols: usize| tab_spans(app, i, cols, several_connections);
    if tab_count == 0 {
        f.render_widget(Paragraph::new(Span::styled(" + ", dim())), area);
        return (Vec::new(), Vec::new(), Some((area.x, area.x + 3)));
    }
    let active = app.active_tab.min(tab_count - 1);
    let row = usize::from(area.width);
    // "‹N " / "›N ": how many tabs don't fit on that side.
    let marker = |n: usize| if n == 0 { 0 } else { format!("‹{n} ").width() };
    // The active tab's name: whole up to 40 columns, less in a narrow row,
    // where alone it still leaves room for its markers, its lines either
    // side and the `+`. What's beside the name is measured, not assumed.
    let name_width = app.tabs[active].name.width();
    let around = width(&tab_spans(active, name_width)) - name_width;
    let alone = marker(active) + marker(tab_count - 1 - active) + usize::from(active > 0) + around + 1 + 3;
    let active_cols = name_width.min(40).min(row.saturating_sub(alone)).max(1);
    // The others share what's left beside it and the `+`, 4 to 24 columns
    // of name each.
    let others = tab_count.saturating_sub(1).max(1);
    let each = row.saturating_sub(around + active_cols + 1 + 3) / others;
    let other_cols = each.saturating_sub(around + 1).clamp(4, 24);
    let tabs: Vec<Vec<Span>> =
        (0..tab_count).map(|i| tab_spans(i, if i == active { active_cols } else { other_cols })).collect();
    // Tabs that don't fit go, the active one always staying: from the
    // start ("‹N"), then from the end ("›N"), with room kept for the `+`.
    // Every column drawn is counted: a tab and the line after it, the
    // active tab's left line when it's first after "‹N".
    let widths: Vec<usize> = tabs.iter().map(|t| width(t) + 1).collect();
    let fits = |first: usize, last: usize| {
        let left_line = usize::from(first == active && first > 0);
        marker(first) + left_line + widths[first..=last].iter().sum::<usize>() + marker(tab_count - 1 - last) + 3 <= row
    };
    let first = (0..=active).find(|&first| fits(first, active)).unwrap_or(active);
    let last = (active..tab_count).take_while(|&last| fits(first, last)).last().unwrap_or(active);
    // Screen columns, for positions in the row.
    let cols = |spans: &[Span]| u16::try_from(width(spans)).unwrap_or(u16::MAX);
    let mut spans = Vec::new();
    // The tabs, and "‹N" / "›N" (a click on one lists every tab).
    let (mut hits, mut more) = (Vec::new(), Vec::new());
    if first > 0 {
        spans.push(Span::styled(format!("‹{first} "), dim()));
        more.push((area.x, area.x + cols(&spans)));
        // The active tab first in sight: its left line, drawn thick.
        if first == active {
            mark_line(f, area.x + cols(&spans), false);
            spans.push(Span::styled("┃", fg(bar)));
        }
    } else if active == 0 && area.x > 0 {
        mark_line(f, area.x - 1, true);
    }
    for (i, tab) in tabs.into_iter().enumerate().take(last + 1).skip(first) {
        let start = area.x + cols(&spans);
        spans.extend(tab);
        hits.push((start, area.x + cols(&spans), i));
        // The lines either side of the active tab are drawn thick, the colour
        // of the pane's border.
        if i + 1 == active || i == active {
            let x = area.x + cols(&spans);
            if x < area.right() {
                mark_line(f, x, false);
            }
            spans.push(Span::styled("┃", fg(bar)));
        } else {
            spans.push(Span::styled("│", fg(t.line)));
        }
    }
    if last + 1 < tab_count {
        let start = area.x + cols(&spans);
        spans.push(Span::styled(format!("›{} ", tab_count - 1 - last), dim()));
        more.push((start, area.x + cols(&spans)));
    }
    let plus = area.x + cols(&spans);
    spans.push(Span::styled(" + ", dim()));
    let new_tab = Some((plus, plus + 3)).filter(|(x0, _)| *x0 < area.right());
    // Key hints are in the status bar, not here.
    f.render_widget(Paragraph::new(Line::from(spans)), area);
    (hits, more, new_tab)
}

/// The run buttons that fit next to the tabs (`width`: the whole row),
/// Run always; Explain, then Statement, give way first.
fn run_buttons(app: &App, width: u16) -> Vec<(String, Action)> {
    let key = |a: Action| app.keymap.short_label(a);
    let mut buttons = vec![
        (format!("  {} {} ", key(Action::Run), t!("editor.run")), Action::Run),
        (format!("  {} {} ", key(Action::RunStatement), t!("editor.statement")), Action::RunStatement),
        (format!("  {} {} ", key(Action::Explain), t!("editor.explain")), Action::Explain),
    ];
    // Leave the tabs room for at least one tab and the `+`.
    let room = (width as usize).saturating_sub(24);
    while buttons.len() > 1 && buttons.iter().map(|(l, _)| l.width()).sum::<usize>() > room {
        buttons.pop();
    }
    if buttons.iter().map(|(l, _)| l.width()).sum::<usize>() > width as usize {
        buttons.clear();
    }
    buttons
}

/// Draws the run buttons; returns each one's x range and action, for clicks.
fn draw_run_buttons(f: &mut Frame, buttons: &[(String, Action)], area: Rect) -> Vec<(u16, u16, Action)> {
    let t = theme();
    let mut x = area.x;
    let mut hits = Vec::new();
    let mut spans = Vec::new();
    for (label, action) in buttons {
        let w = u16::try_from(label.width()).unwrap_or(u16::MAX);
        // Quiet like the rest of the chrome; Run, the main one, in bold.
        let style = if *action == Action::Run { bold(t.text).bg(t.inset) } else { muted().bg(t.inset) };
        spans.push(Span::styled(label.clone(), style));
        hits.push((x, x + w, *action));
        x += w;
    }
    f.render_widget(Paragraph::new(Line::from(spans)).style(Style::default().bg(t.inset)), area);
    hits
}

/// Notes about typing (completions, the syntax hint) on the left, the write
/// modes on the right.
fn draw_controls(f: &mut Frame, app: &mut App, area: Rect) {
    let t = theme();
    f.render_widget(Block::default().style(Style::default().bg(t.inset)), area);
    app.hits.tx_mode = Rect::default();
    app.hits.tx_help = Rect::default();
    app.hits.editor_note = Rect::default();
    app.hits.syntax_hint = Rect::default();
    if let Some(bar) = &app.editing.find {
        return draw_find_bar(f, app, bar, area);
    }
    // The cursor's statement, worked out once for the frame: which one F6
    // runs, and whether a problem is in it.
    let (position, here) = with_statements(app, |s, cursor| Some((s.position(cursor), s.at(cursor)))).unzip();
    let (position, here) = (position.flatten(), here.flatten());
    // A hint at `offset` is said in the footer only if it's in the cursor's
    // statement (one with no place is about the whole text): it mustn't
    // seem to be about what just ran. The others keep their marks in the
    // text, and `Ctrl+K w` goes to each.
    let hint_is_here =
        |offset: Option<usize>| offset.is_none_or(|o| here.as_ref().is_none_or(|r| r.contains(&o) || o == r.end));
    // What the left says, decided once: the editor's own message first
    // (what was done here, or why not), else the cursor's statement's
    // problem. Something to say: the write mode gives it room, said
    // without its label where the footer's narrow.
    let note = app.notes.editor_note.as_ref();
    let hint = app.tab.syntax_hint.as_ref().filter(|h| note.is_none() && hint_is_here(h.offset));
    let saying = note.is_some() || hint.is_some();
    let right = Line::from(tx_status(app, area.width, saying));
    let right_w = right.width() as u16;
    // Which statement F6 runs, when there's more than one and no selection.
    let position = position
        .filter(|&(_, total)| total > 1 && area.width >= 60 && app.tab.editor.selection().is_none())
        .map(|(nth, total)| format!("{}   ", t!("editor.statement_of", nth = nth, total = total)))
        .unwrap_or_default();
    let [l, middle, r] = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Min(0),
            Constraint::Length(position.chars().count() as u16),
            Constraint::Length(right_w.min(area.width)),
        ])
        .areas(area);
    f.render_widget(Paragraph::new(Span::styled(position, muted())), middle);
    // In the room the write modes leave; a click or Ctrl+K Space shows the
    // message whole.
    let left = if let Some(note) = note {
        let style = if app.notes.editor_note_is_error { bold(t.error) } else { fg(t.text) };
        let room = usize::from(l.width.saturating_sub(1));
        Line::from(Span::styled(format!(" {}", truncate_cols(&one_line(note), room)), style))
    } else if let Some(hint) = hint {
        let (label, color, rule) = match hint.source {
            HintSource::Server => (t!("hint.server"), t.error, ""),
            HintSource::Parser => (t!("hint.parser"), t.warn, ""),
            HintSource::Lint(rule) => (t!("hint.lint"), t.warn, rule),
        };
        // "LINT 2/3" when there are several; Ctrl+K w goes to the next.
        let label = match hint.nth {
            Some((nth, total)) if total > 1 => format!("{label} {nth}/{total}"),
            _ => label.to_string(),
        };
        // Which line it's about: often not the one being edited.
        let label = match hint.offset {
            Some(offset) => t!("hint.at_line", label = label, line = app.tab.editor.pos_of_offset(offset).0 + 1),
            None => label,
        };
        let message = one_line(&hint.message);
        let room = (l.width as usize).saturating_sub(label.chars().count() + 4);
        // The rule's name, so it's clear which check fired, when the message fits beside it.
        let rule = Some(format!(" · {rule}"))
            .filter(|r| !rule.is_empty() && message.chars().count() + r.chars().count() <= room)
            .unwrap_or_default();
        Line::from(vec![
            Span::styled(format!(" {label} "), bold(t.on_accent).bg(color)),
            Span::styled(format!(" {}", truncate(&message, room)), fg(color)),
            Span::styled(rule, dim()),
        ])
    } else {
        // The run keys are buttons in the tab row.
        Line::default()
    };
    f.render_widget(Paragraph::new(left), l);
    f.render_widget(Paragraph::new(right).alignment(Alignment::Right), r);
    if app.notes.editor_note.is_some() {
        app.hits.editor_note = l;
    }
    // Clicking a hint goes to where it points.
    if app.notes.editor_note.is_none()
        && app.tab.syntax_hint.as_ref().is_some_and(|h| h.offset.is_some() && hint_is_here(h.offset))
    {
        app.hits.syntax_hint = l;
    }
    // Clicking the write modes cycles them; the picker's key at their end
    // opens it, explaining them.
    if app.connection.txn == TxnState::Idle {
        app.hits.tx_mode = r;
        let help_w = tx_help_width(app);
        if app.connection.mode != ConnectionMode::ReadOnly && r.width >= help_w {
            let [modes, help] = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Min(0), Constraint::Length(help_w)])
                .areas(r);
            app.hits.tx_mode = modes;
            app.hits.tx_help = help;
        }
    }
}

/// The editor's statements, kept while the text doesn't change: a long
/// script takes a few milliseconds to split, too much for every frame.
struct CachedStatements {
    engine: Engine,
    text: String,
    statements: crate::language::Statements,
}

thread_local! {
    static STATEMENTS: RefCell<Option<CachedStatements>> = const { RefCell::new(None) };
}

/// The text's statements (worked out again only when it's changed), and the
/// cursor's place in it: once a frame (the text is copied to compare).
fn with_statements<T>(app: &App, ask: impl FnOnce(&crate::language::Statements, usize) -> Option<T>) -> Option<T> {
    let text = app.tab.editor.text();
    let engine = app.engine();
    STATEMENTS.with_borrow_mut(|cache| {
        if !cache.as_ref().is_some_and(|c| c.engine == engine && c.text == text) {
            let statements = crate::language::Statements::of(&text, engine);
            *cache = Some(CachedStatements { engine, text, statements });
        }
        let cached = cache.as_ref()?;
        ask(&cached.statements, app.tab.editor.cursor_offset())
    })
}

/// What follows the modes: the key of the picker that explains them
/// (`Ctrl+K x`), a click there opening it too.
fn tx_help(app: &App) -> String {
    format!(" {}", app.keymap.short_label(Action::TxMode))
}

/// The picker's key and the room around it, to click.
fn tx_help_width(app: &App) -> u16 {
    tx_help(app).chars().count() as u16 + 1
}

/// The footer's right: the transaction modes to pick from, or, while a
/// transaction is open, what to do about it (the status bar shows the
/// connection's production or read-only mode). `saying`: the footer's left
/// says something (a note, a problem it shows): every mode isn't listed
/// then, and under 100 columns an idle one's is said without its label (an
/// open or failed transaction is said whole: it's what matters most).
fn tx_status(app: &App, width: u16, saying: bool) -> Vec<Span<'static>> {
    let compact = saying && width < 100;
    let t = theme();
    let key = |a: Action| app.keymap.short_label(a);
    let mut spans = match app.connection.txn {
        // A sandbox: its steps, in orange, and how to see and end it.
        TxnState::Open if app.connection.sandbox.is_some() => {
            let steps = app.connection.sandbox.as_ref().map_or(0, |s| s.steps.len());
            vec![Span::styled(format!("● {}", tn!("tx.sandbox_steps", steps, key = key(Action::TxMode))), bold(t.warn))]
        }
        TxnState::Open => vec![Span::styled(
            format!("● {}", t!("tx.uncommitted", commit = key(Action::Commit), rollback = key(Action::Rollback))),
            bold(t.warn),
        )],
        TxnState::Aborted => {
            vec![Span::styled(format!("✕ {}", t!("tx.failed", rollback = key(Action::Rollback))), bold(t.error))]
        }
        TxnState::Idle if app.connection.mode == ConnectionMode::ReadOnly => {
            vec![Span::styled(t!("tx.label"), muted()), Span::styled(format!(" {}", t!("tx.read_only")), dim())]
        }
        // All four modes when there's room next to the run key, else the current one.
        TxnState::Idle => {
            let mut spans = if compact { Vec::new() } else { vec![Span::styled(t!("tx.label"), muted())] };
            let all = width >= 100 && !saying;
            for mode in TxMode::ALL {
                if mode == app.connection.tx_mode {
                    spans.push(Span::raw(" "));
                    // The current mode in bold orange, without a filled background.
                    spans.push(Span::styled(format!(" {} ", mode.short()), bold(t.warn)));
                } else if all {
                    spans.push(Span::styled(format!("  {} ", mode.short()), dim()));
                }
            }
            spans.push(Span::styled(tx_help(app), muted()));
            spans
        }
    };
    spans.push(Span::raw(" "));
    spans
}

/// The autocomplete list, just below the cursor (or above it when there's
/// no room).
pub(in crate::ui) fn draw_completion(f: &mut Frame, app: &App, (cx, cy): (u16, u16), area: Rect) {
    let t = theme();
    let Some(popup_state) = &app.popups.completion else { return };
    const MAX_ROWS: usize = 8;
    let rows = popup_state.items.len().min(MAX_ROWS);
    let first = popup_state.selected.saturating_sub(MAX_ROWS - 1).min(popup_state.items.len() - rows);
    let label_w = popup_state.items.iter().map(|i| i.label.chars().count()).max().unwrap_or(0);
    let detail_w = popup_state.items.iter().map(|i| i.detail.chars().count()).max().unwrap_or(0);
    let width = fit((label_w + detail_w + 5) as u16, 16, area.width);
    let height = rows as u16 + 2;
    let x = cx.saturating_sub(popup_state.prefix_len as u16).min(area.right().saturating_sub(width));
    let y = if cy + 1 + height <= area.bottom() { cy + 1 } else { cy.saturating_sub(height) };
    let rect = Rect { x, y, width, height: height.min(area.height) };

    let items: Vec<ListItem> = popup_state.items[first..first + rows]
        .iter()
        .map(|item| {
            let pad = label_w.saturating_sub(item.label.chars().count()) + 2;
            ListItem::new(Line::from(vec![
                Span::styled(format!("{}{}", item.label, " ".repeat(pad)), fg(t.text)),
                Span::styled(item.detail.clone(), dim()),
            ]))
        })
        .collect();
    let mut state = ListState::default().with_selected(Some(popup_state.selected - first));
    let more = if popup_state.items.len() > MAX_ROWS {
        format!(" {}/{} ", popup_state.selected + 1, popup_state.items.len())
    } else {
        String::new()
    };
    f.render_widget(Clear, rect);
    f.render_stateful_widget(
        List::new(items)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(fg(t.accent))
                    .style(Style::default().bg(t.panel))
                    .title_bottom(Line::from(Span::styled(more, dim())).right_aligned()),
            )
            .highlight_style(bold(t.text_bright).bg(t.selected)),
        rect,
        &mut state,
    );
}

/// Patches `style` onto chars `from..to` (char indices) of a line's spans.
pub(in crate::ui) fn overlay(spans: Vec<Span<'static>>, from: usize, to: usize, style: Style) -> Vec<Span<'static>> {
    let mut out = Vec::with_capacity(spans.len() + 2);
    let mut pos = 0;
    for span in spans {
        let len = span.content.chars().count();
        let (start, end) = (from.clamp(pos, pos + len), to.clamp(pos, pos + len));
        if start == end {
            out.push(span);
        } else {
            let chars: Vec<char> = span.content.chars().collect();
            let piece = |a: usize, b: usize| chars[a - pos..b - pos].iter().collect::<String>();
            if start > pos {
                out.push(Span::styled(piece(pos, start), span.style));
            }
            out.push(Span::styled(piece(start, end), span.style.patch(style)));
            if end < pos + len {
                out.push(Span::styled(piece(end, pos + len), span.style));
            }
        }
        pos += len;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every row of `text`, highlighted from scratch.
    fn full(text: &str) -> Vec<Vec<(Range<usize>, Highlight)>> {
        HIGHLIGHTED.with_borrow_mut(|cache| *cache = None);
        highlighted_rows(text, text.len(), Engine::Postgres, 0, usize::MAX)
    }

    #[test]
    fn edits_rehighlight_from_just_before_them_and_match_a_full_pass() {
        let mut text: String = (0..300)
            .map(|i| {
                // Most lines end with a bare name, so a `(` at the start of
                // the next one makes it a function call.
                if i % 3 == 0 {
                    format!("select a{i}, count(*) from t{i} where note = 'x{i}'; -- row {i}\n")
                } else {
                    format!("select a{i} from\n t{i} where b = fn{i}\n")
                }
            })
            .collect();
        let row = |text: &str, n: usize| text.match_indices('\n').nth(n - 1).map_or(0, |(i, _)| i + 1);
        type Edit<'a> = Box<dyn Fn(&mut String) + 'a>;
        let edits: Vec<Edit<'_>> = vec![
            // Typing near the end.
            Box::new(|t| t.insert(row(t, 290) + 7, 'x')),
            // Opening a block comment far up colours everything after it.
            Box::new(|t| t.insert_str(row(t, 100), "/* ")),
            // Closing it again.
            Box::new(|t| t.insert_str(row(t, 150), " */")),
            // A `(` after a name on the line before the edit.
            Box::new(|t| t.insert(row(t, 200), '(')),
            // Deleting lines.
            Box::new(|t| t.replace_range(row(t, 50)..row(t, 60), "")),
            // A string that runs across lines.
            Box::new(|t| t.insert_str(row(t, 250) + 3, "'open\nstill ")),
        ];
        // Seed the cache, then edit, comparing each time.
        let _ = highlighted_rows(&text, text.len(), Engine::Postgres, 280, 40);
        for (n, edit) in edits.iter().enumerate() {
            edit(&mut text);
            let incremental = highlighted_rows(&text, text.len(), Engine::Postgres, 0, usize::MAX);
            assert_eq!(incremental, full(&text), "edit {n} differs from a full highlight");
            // Leave the cache from the incremental pass for the next edit.
            let _ = highlighted_rows(&text, text.len(), Engine::Postgres, 0, usize::MAX);
        }
        // Scrolling past the cached part extends it.
        let half = row(&text, 150);
        let _ = full(&text[..half]);
        let rows = highlighted_rows(&text, text.len(), Engine::Postgres, 0, usize::MAX);
        assert_eq!(rows, full(&text));
    }
}
