use crate::app::*;
pub use crate::transfer::export::display_prefix;

pub const NULL_TEXT: &str = "NULL";
pub(in crate::app) const MAX_COL_WIDTH: usize = 40;

pub(in crate::app) fn column_widths(outcome: &QueryOutcome) -> Vec<u16> {
    let headers: Vec<u16> = (0..outcome.columns.len())
        // Room for the " ▲"/" ▼" sort marker next to the name.
        .map(|i| (outcome.columns[i].width() + 2).clamp(1, MAX_COL_WIDTH) as u16)
        .collect();
    widen_columns(headers, &outcome.rows)
}

/// Grows `widths` to fit `rows` (e.g. a newly streamed page), capped at
/// `MAX_COL_WIDTH`, without rescanning rows that were already measured.
pub(in crate::app) fn widen_columns(mut widths: Vec<u16>, rows: &[Vec<Option<String>>]) -> Vec<u16> {
    for row in rows {
        for (w, cell) in widths.iter_mut().zip(row) {
            // Past the cap the rest doesn't matter: measure only the start.
            let len = cell
                .as_deref()
                .map_or(NULL_TEXT.len(), |v| display_prefix(v, MAX_COL_WIDTH).width())
                .min(MAX_COL_WIDTH);
            *w = (*w).max(len as u16);
        }
    }
    widths
}

/// How many columns starting at `start` fit in `avail` cells (at least one).
pub(in crate::app) fn columns_fitting(widths: &[u16], start: usize, avail: u16) -> usize {
    let mut used = 0u32;
    let mut count = 0;
    for &w in &widths[start..] {
        let need = u32::from(w) + u32::from(count != 0);
        if used + need > u32::from(avail) && count > 0 {
            break;
        }
        used += need;
        count += 1;
    }
    count
}

/// The first visible column and how many are visible, scrolling `offset`
/// just enough to keep `selected` on screen.
pub fn visible_columns(widths: &[u16], offset: usize, selected: usize, avail: u16) -> (usize, usize) {
    if widths.is_empty() {
        return (0, 0);
    }
    let selected = selected.min(widths.len() - 1);
    let mut offset = offset.min(selected);
    while offset + columns_fitting(widths, offset, avail) <= selected {
        offset += 1;
    }
    (offset, columns_fitting(widths, offset, avail))
}

/// Rows to show, as indices into `outcome.rows`: those containing `filter`
/// (case-insensitive, any column), ordered by `sort` (column, descending).
/// Numbers sort numerically; NULLs go last.
pub(in crate::app) fn compute_view(outcome: &QueryOutcome, filter: &str, sort: Option<(usize, bool)>) -> Vec<usize> {
    let needle = filter.to_lowercase();
    // One buffer for every cell's lowercased copy, not an allocation each.
    let mut buf = String::new();
    let mut view: Vec<usize> = (0..outcome.rows.len())
        .filter(|&i| {
            needle.is_empty()
                || outcome.rows[i]
                    .iter()
                    .any(|c| contains_ignoring_case(c.as_deref().unwrap_or(NULL_TEXT), &needle, &mut buf))
        })
        .collect();
    if let Some((col, desc)) = sort {
        // Each cell's key once, not on every comparison.
        let mut keyed: Vec<(SortKey, usize)> =
            view.into_iter().map(|i| (SortKey::of(outcome.rows[i][col].as_deref()), i)).collect();
        // Stable, so equal cells keep their order.
        keyed.sort_by(|(a, _), (b, _)| a.cmp(b, desc));
        view = keyed.into_iter().map(|(_, i)| i).collect();
    }
    view
}

/// Where a cell goes when its column is sorted: numbers by value, then
/// text, then NULLs. Comparing numbers as numbers only when both cells are
/// numbers wasn't a consistent order in mixed columns (`2 < 10 < 1a < 2`),
/// and Rust's sort may panic on one.
enum SortKey<'a> {
    Number(f64),
    Text(&'a str),
    Null,
}

impl<'a> SortKey<'a> {
    fn of(cell: Option<&'a str>) -> Self {
        match cell {
            None => SortKey::Null,
            Some(text) => text.trim().parse::<f64>().map_or(SortKey::Text(text), SortKey::Number),
        }
    }

    /// Ascending or descending, with NULLs last either way.
    fn cmp(&self, other: &Self, desc: bool) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        let ord = match (self, other) {
            (SortKey::Null, SortKey::Null) => return Ordering::Equal,
            (SortKey::Null, _) => return Ordering::Greater,
            (_, SortKey::Null) => return Ordering::Less,
            (SortKey::Number(x), SortKey::Number(y)) => x.total_cmp(y),
            (SortKey::Number(_), SortKey::Text(_)) => Ordering::Less,
            (SortKey::Text(_), SortKey::Number(_)) => Ordering::Greater,
            (SortKey::Text(x), SortKey::Text(y)) => x.cmp(y),
        };
        if desc { ord.reverse() } else { ord }
    }
}

/// Whether `haystack` contains `needle` (already lowercase), ignoring case.
/// An ASCII needle, the usual case, only needs ASCII lowercased, in `buf`,
/// even in UTF-8 text: its bytes can't match inside another character.
/// Then the standard library's fast search does the rest.
pub(in crate::app) fn contains_ignoring_case(haystack: &str, needle: &str, buf: &mut String) -> bool {
    lowered_for(haystack, needle, buf).is_some_and(|h| h.contains(needle))
}

/// `haystack` lowercased (in `buf`) as far as finding `needle` in it needs;
/// `None` when it can't hold it. What [`contains_ignoring_case`] searches.
pub(in crate::app) fn lowered_for<'b>(haystack: &str, needle: &str, buf: &'b mut String) -> Option<&'b str> {
    buf.clear();
    if needle.is_ascii() {
        buf.push_str(haystack);
        buf.make_ascii_lowercase();
    } else if haystack.is_ascii() {
        // A non-ASCII letter only comes from lowercasing a non-ASCII one.
        return None;
    } else {
        // As the needle was lowercased (a final sigma is `ς`, not `σ`).
        buf.push_str(&haystack.to_lowercase());
    }
    Some(buf)
}

/// The full value of a cell for the detail view: JSON is pretty-printed.
pub(in crate::app) fn pretty_value(value: &str) -> String {
    let trimmed = value.trim_start();
    if (trimmed.starts_with('{') || trimmed.starts_with('['))
        && let Ok(json) = serde_json::from_str::<serde_json::Value>(value)
    {
        return serde_json::to_string_pretty(&json).unwrap_or_else(|_| value.to_string());
    }
    value.to_string()
}

/// The most of one value a window shows (a cell's `Enter`, a row's `x`, a
/// followed key's `f`): wrapping and measuring more on every frame would
/// hold up the screen. A longer value is cut there, saying so; copying and
/// exporting take it whole.
pub(in crate::app) const VALUE_SHOWN: usize = 64 * 1024;

/// The most of a row's values (`x`, `f`) a window shows together: many
/// columns of long values would be as much as one huge value.
pub(in crate::app) const ROW_SHOWN: usize = 4 * VALUE_SHOWN;

/// What a value still gets once a row's room is used up: its start.
const VALUE_GLIMPSE: usize = 256;

/// A value as a window shows it: [`pretty_value`]'s, cut past
/// [`VALUE_SHOWN`] with a line saying how long it is.
pub(in crate::app) fn shown_value(value: &str) -> String {
    shown_within(value, VALUE_SHOWN)
}

/// A value shown in at most `room` bytes: laid out if that fits (else as
/// it is), cut if the value itself doesn't, saying how long it is (what
/// `y` copies).
fn shown_within(value: &str, room: usize) -> String {
    if value.len() <= room {
        let pretty = pretty_value(value);
        return if pretty.len() <= room { pretty } else { value.to_string() };
    }
    let end = boundary_within(value, room);
    format!("{}\n\n… {}", &value[..end], cut_note(end, value.len()))
}

/// The last char boundary in `text` at or before `at`.
fn boundary_within(text: &str, at: usize) -> usize {
    let mut end = at.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    end
}

/// What a cut value says: how much of how much is shown.
fn cut_note(shown: usize, whole: usize) -> String {
    let (shown, whole) = (crate::db::human_bytes(shown as u64), crate::db::human_bytes(whole as u64));
    t!("cell_view.cut", shown = shown, whole = whole)
}

/// Rows as `column  value` lines (each row under a heading when there's
/// more than one), a value's further lines lined up with its first. `cut`:
/// as a window shows them, each value as [`shown_value`] does and all of
/// them within [`ROW_SHOWN`]; else whole, as `y` copies them.
pub(in crate::app) fn rows_text(columns: &[String], rows: &[&[Option<String>]], cut: bool) -> String {
    let name_w = columns.iter().map(|c| c.chars().count()).max().unwrap_or(0).min(30);
    let mut text = String::new();
    for (i, row) in rows.iter().enumerate() {
        if rows.len() > 1 {
            let _ = writeln!(text, "{}— {} —", if i > 0 { "\n" } else { "" }, t!("follow.row", n = i + 1));
        }
        let pad = format!("\n{:name_w$}  ", "");
        for (name, cell) in columns.iter().zip(row.iter()) {
            let value = match cell.as_deref() {
                None => NULL_TEXT.to_string(),
                Some(v) if cut => {
                    let room = VALUE_SHOWN.min(ROW_SHOWN.saturating_sub(text.len())).max(VALUE_GLIMPSE);
                    // The room is for the value as shown, its lines lined
                    // up: many short lines grow by their indent.
                    let indented = shown_within(v, room).replace('\n', &pad);
                    if indented.len() <= room {
                        indented
                    } else {
                        let end = boundary_within(&indented, room);
                        let kept = &indented[..end];
                        let of_value = end.saturating_sub(kept.matches('\n').count() * (pad.len() - 1));
                        format!("{kept}{pad}{pad}… {}", cut_note(of_value, v.len()))
                    }
                }
                Some(v) => pretty_value(v).replace('\n', &pad),
            };
            let _ = writeln!(text, "{name:<name_w$}  {value}");
        }
    }
    text
}

pub(in crate::app) fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn format_elapsed(d: Duration) -> String {
    if d.as_millis() < 1000 { format!("{} ms", d.as_millis()) } else { format!("{:.2} s", d.as_secs_f64()) }
}

/// The inline "SET column = …" prompt for editing a result cell.
pub struct CellEdit {
    /// Index into `results.rows` and the column.
    pub row: usize,
    pub col: usize,
    pub column: String,
    /// Quoted, possibly schema-qualified table name.
    pub table: String,
    /// Primary key column names and this row's values, as literals.
    pub key: Vec<(String, String)>,
    /// The column's type, as the result names it.
    pub column_type: String,
    pub nullable: bool,
    /// The value shown when the edit began: the UPDATE changes the row only
    /// if it still has it (another client's newer value isn't overwritten),
    /// where it can be compared (`guarded`).
    pub shown: Option<String>,
    pub guarded: bool,
    pub text: LineInput,
}

impl App {
    #[cfg(test)]
    pub fn set_status_for_tests(&mut self, status: &str) {
        self.set_status(status.to_string(), false);
    }

    #[cfg(test)]
    pub fn show_results_for_tests(&mut self, outcome: QueryOutcome) {
        self.show_results(outcome);
    }

    /// A run of the editor's `range` starting, as `run_now` would: its
    /// own result, kept.
    #[cfg(test)]
    pub fn open_run_for_tests(&mut self, range: std::ops::Range<usize>) {
        let text = self.tab.editor.text();
        self.open_run(Some((&text[range.clone()], range.start)));
    }

    #[cfg(test)]
    pub fn show_plan_for_tests(&mut self, outcome: QueryOutcome) {
        self.show_plan(outcome);
    }

    pub(in crate::app) fn show_results(&mut self, outcome: QueryOutcome) {
        self.close_cell_popups();
        let added = std::mem::take(&mut self.tab.run.extra.added_statements);
        let sets = self.tab.grid.show(outcome);
        self.tab.grid.from = self.connection.database.as_ref().map(crate::db::Database::identity);
        let Some(outcome) = &self.tab.grid.results else { return };

        let elapsed = format_elapsed(outcome.elapsed);
        let mut status = if outcome.statements == 0 {
            t!("run.nothing").to_string()
        } else if !outcome.columns.is_empty() {
            if outcome.truncated() {
                t!("run.showing_first", shown = outcome.rows.len(), total = outcome.total_rows, time = elapsed)
            } else {
                tn!("run.rows_in", outcome.rows.len(), time = elapsed)
            }
        } else {
            tn!("run.affected_in", outcome.rows_affected.unwrap_or(0), time = elapsed)
        };
        let statements = outcome.statements.saturating_sub(added);
        if statements > 1 {
            let _ = write!(status, " · {}", tn!("run.statements", statements));
        }
        if sets > 1 {
            let _ = write!(status, " · {}", tn!("run.result_sets", sets));
        }
        self.set_status(status, false);
    }

    /// The popups about one cell of the old result.
    pub(in crate::app) fn close_cell_popups(&mut self) {
        self.popups.cell_view = None;
        self.cell_edit = None;
    }

    /// Shows result set `index` of a script's results.
    pub(in crate::app) fn show_result_set(&mut self, index: usize) {
        if !self.tab.grid.select_set(index) {
            return;
        }
        self.close_cell_popups();
        let Some(next) = &self.tab.grid.results else { return };
        let from = if next.statement > 0 {
            format!(", {}", t!("run.from_statement", n = next.statement))
        } else {
            String::new()
        };
        let status = t!(
            "run.result_set",
            n = index + 1,
            of = self.tab.grid.result_sets.len(),
            from = from,
            rows = tn!("rows.rows", next.total_rows)
        );
        self.set_status(status, false);
        self.set_result_tab(ResultTab::Rows);
    }

    /// The next (or previous) result set, wrapping around.
    pub(in crate::app) fn step_result_set(&mut self, forward: bool) {
        match self.tab.grid.step_set(forward) {
            Some(index) => self.show_result_set(index),
            None => {
                self.set_status(t!("run.one_result_set").into(), false);
            }
        }
    }
}
