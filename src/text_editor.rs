use unicode_width::UnicodeWidthStr;

/// A position in the buffer: (line, char column).
pub type Pos = (usize, usize);

const UNDO_LIMIT: usize = 200;
/// Spaces in one indent (Tab, Shift+Tab).
const INDENT: usize = 4;
/// Undo keeps whole copies of the text: with a long script pasted, 200 of
/// them would take gigabytes. The oldest go once they add up to this (the
/// newest is always kept, so the last change can be undone).
const UNDO_BYTES: usize = 64 << 20;

#[derive(Clone)]
struct Snapshot {
    lines: Vec<String>,
    cursor: Pos,
}

impl Snapshot {
    fn bytes(&self) -> usize {
        self.lines.iter().map(|l| l.len() + std::mem::size_of::<String>()).sum()
    }
}

/// Undo or redo steps, newest last, within `UNDO_LIMIT` and `UNDO_BYTES`.
#[derive(Default)]
struct History {
    steps: std::collections::VecDeque<Snapshot>,
    bytes: usize,
}

impl History {
    fn push(&mut self, snap: Snapshot) {
        self.bytes += snap.bytes();
        self.steps.push_back(snap);
        while self.steps.len() > 1 && (self.steps.len() > UNDO_LIMIT || self.bytes > UNDO_BYTES) {
            let oldest = self.steps.pop_front().expect("more than one step");
            self.bytes -= oldest.bytes();
        }
    }

    fn pop(&mut self) -> Option<Snapshot> {
        let snap = self.steps.pop_back()?;
        self.bytes -= snap.bytes();
        Some(snap)
    }

    fn clear(&mut self) {
        self.steps.clear();
        self.bytes = 0;
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EditKind {
    /// Typing a word; consecutive keystrokes undo together.
    Typing,
    Other,
}

/// A minimal multi-line text buffer used for the SQL query input.
/// Rolling a tiny editor here instead of pulling in `tui-textarea` avoids
/// that crate's ratatui version pin conflicting with ours.
pub struct TextEditor {
    /// Read with `lines()`; changed only through `lines_mut()`, which lets
    /// go of `starts`.
    lines: Vec<String>,
    /// Where each line starts in `text()` (bytes), worked out when first
    /// asked for after a change: offsets and positions without walking
    /// every line before them.
    starts: std::cell::RefCell<Option<Vec<usize>>>,
    pub cursor_row: usize,
    /// Cursor position in chars (not bytes, not display columns).
    pub cursor_col: usize,
    /// First visible line.
    pub scroll_row: usize,
    /// First visible display column.
    pub scroll_col: usize,
    /// Other end of the selection, if one is active.
    anchor: Option<Pos>,
    undo: History,
    redo: History,
    last_edit: Option<EditKind>,
    /// Changes with every edit (and differs between editors), so what's
    /// worked out from the text can be kept until it changes.
    version: u64,
    /// The view was scrolled (the mouse wheel) with the cursor here and
    /// the text at this version: it stays where it was put, not following
    /// the cursor, until either changes.
    scrolled_from: Option<(Pos, u64)>,
}

/// The next editor version: one counter for all, so a new editor never
/// reuses another's.
fn next_version() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

impl Default for TextEditor {
    fn default() -> Self {
        Self::new()
    }
}

impl TextEditor {
    pub fn new() -> Self {
        Self {
            lines: vec![String::new()],
            starts: std::cell::RefCell::new(None),
            cursor_row: 0,
            cursor_col: 0,
            scroll_row: 0,
            scroll_col: 0,
            anchor: None,
            undo: History::default(),
            redo: History::default(),
            last_edit: None,
            version: next_version(),
            scrolled_from: None,
        }
    }

    /// Changes whenever the text does.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// A fresh editor holding `text` (no undo history), cursor at the end.
    pub fn with_text(text: &str) -> Self {
        let mut e = Self::new();
        e.raw_insert_str(text);
        e
    }

    pub fn text(&self) -> String {
        self.lines.join("\n")
    }

    /// Whether the text is `other`, compared line by line (no copy made).
    pub fn has_text(&self, other: &str) -> bool {
        normalized(other).split('\n').eq(self.lines.iter().map(String::as_str))
    }

    /// Whether the text is only spaces and line breaks.
    pub fn is_blank(&self) -> bool {
        self.lines.iter().all(|l| l.trim().is_empty())
    }

    /// The text's lines (without their line breaks).
    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    /// The lines to change: what's worked out from them goes.
    fn lines_mut(&mut self) -> &mut Vec<String> {
        self.starts.get_mut().take();
        &mut self.lines
    }

    /// Where line `row` starts in `text()`, in bytes (past the last line:
    /// the text's length plus one).
    pub fn line_start(&self, row: usize) -> usize {
        let last = self.lines.last().map_or(0, String::len);
        self.with_starts(|starts| starts.get(row).copied().unwrap_or_else(|| starts.last().unwrap_or(&0) + last + 1))
    }

    fn with_starts<T>(&self, read: impl FnOnce(&[usize]) -> T) -> T {
        let mut starts = self.starts.borrow_mut();
        let starts = starts.get_or_insert_with(|| {
            let mut at = 0;
            self.lines
                .iter()
                .map(|l| {
                    let start = at;
                    at += l.len() + 1;
                    start
                })
                .collect()
        });
        read(starts)
    }

    pub fn is_empty(&self) -> bool {
        self.lines.len() == 1 && self.lines[0].is_empty()
    }

    pub fn cursor(&self) -> Pos {
        (self.cursor_row, self.cursor_col)
    }

    /// Moves the cursor, clamped to the text.
    pub fn set_cursor(&mut self, pos: Pos) {
        self.cursor_row = pos.0.min(self.lines.len() - 1);
        self.cursor_col = pos.1.min(self.line_len(self.cursor_row));
    }

    /// Length of a line in chars.
    pub fn line_len(&self, row: usize) -> usize {
        self.lines.get(row).map_or(0, |l| l.chars().count())
    }

    /// The char at a position, if any (not the line break).
    pub fn char_at_pos(&self, (row, col): Pos) -> Option<char> {
        self.lines.get(row)?.chars().nth(col)
    }

    /// Selects from `anchor` to the cursor (exclusive of the cursor).
    pub fn set_anchor(&mut self, anchor: Option<Pos>) {
        self.anchor = anchor;
    }

    pub fn anchor(&self) -> Option<Pos> {
        self.anchor
    }

    /// Byte offset of a position within `text()`.
    pub fn offset_of(&self, (row, col): Pos) -> usize {
        self.line_start(row) + char_to_byte_idx(&self.lines[row], col)
    }

    /// Byte offset of the cursor within `text()`.
    pub fn cursor_offset(&self) -> usize {
        self.offset_of(self.cursor())
    }

    /// The position of a byte offset within `text()` (clamped to the end).
    pub fn pos_of_offset(&self, offset: usize) -> Pos {
        // The last line starting at or before it.
        let row = self.with_starts(|starts| starts.partition_point(|&start| start <= offset).saturating_sub(1));
        let line = &self.lines[row];
        let within = offset - self.line_start(row);
        if within > line.len() {
            // Past the end of the text.
            let last = self.lines.len() - 1;
            return (last, self.lines[last].chars().count());
        }
        (row, line[..floor_char_boundary(line, within)].chars().count())
    }

    /// Display column of the cursor, accounting for wide characters.
    /// The char column at screen column `display` of `row` (for clicks).
    pub fn col_at_display(&self, row: usize, display: usize) -> usize {
        let Some(line) = self.lines.get(row) else { return 0 };
        let mut used = 0;
        for (i, c) in line.chars().enumerate() {
            let w = unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
            if used + w > display {
                return i;
            }
            used += w;
        }
        line.chars().count()
    }

    pub fn cursor_display_col(&self) -> usize {
        let line = &self.lines[self.cursor_row];
        line[..char_to_byte_idx(line, self.cursor_col)].width()
    }

    /// Puts the cursor at (row, column) and the view at `scroll`, clamped to
    /// the text (it may have changed since they were saved).
    pub fn restore_cursor(&mut self, (row, col): (usize, usize), scroll: usize) {
        self.cursor_row = row.min(self.lines.len() - 1);
        self.cursor_col = col.min(self.lines[self.cursor_row].chars().count());
        self.scroll_row = scroll.min(self.cursor_row);
    }

    /// Scrolls the view by `rows` (down if positive), leaving the cursor
    /// and the selection where they are; `height` rows are shown.
    pub fn scroll_view(&mut self, rows: isize, height: usize) {
        let last = self.lines.len().saturating_sub(height.max(1));
        self.scroll_row = self.scroll_row.saturating_add_signed(rows).min(last);
        self.scrolled_from = Some((self.cursor(), self.version));
    }

    /// Whether the cursor's row is in a view of `height` rows.
    pub fn cursor_in_view(&self, height: usize) -> bool {
        (self.scroll_row..self.scroll_row + height).contains(&self.cursor_row)
    }

    /// Adjusts scroll offsets so the cursor is inside a `height` x `width`
    /// viewport (not after `scroll_view`, until the cursor or text changes).
    pub fn scroll_to_cursor(&mut self, height: usize, width: usize) {
        if self.scrolled_from.is_some_and(|from| from == (self.cursor(), self.version)) {
            self.scroll_row = self.scroll_row.min(self.lines.len().saturating_sub(1));
        } else if height > 0 {
            self.scrolled_from = None;
            if self.cursor_row < self.scroll_row {
                self.scroll_row = self.cursor_row;
            } else if self.cursor_row >= self.scroll_row + height {
                self.scroll_row = self.cursor_row + 1 - height;
            }
        }
        if width > 0 {
            let col = self.cursor_display_col();
            if col < self.scroll_col {
                // Scroll back as far as possible while keeping the cursor
                // visible, so short lines aren't left looking empty.
                self.scroll_col = col.saturating_sub(width - 1);
            } else if col >= self.scroll_col + width {
                self.scroll_col = col + 1 - width;
            }
        }
    }

    // ----------------------------------------------------------- selection

    /// The selected range, ordered, or `None` if nothing is selected.
    pub fn selection(&self) -> Option<(Pos, Pos)> {
        let anchor = self.anchor?;
        let cursor = self.cursor();
        match anchor.cmp(&cursor) {
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Less => Some((anchor, cursor)),
            std::cmp::Ordering::Greater => Some((cursor, anchor)),
        }
    }

    /// Byte range of the selection within `text()`.
    pub fn selection_offsets(&self) -> Option<(usize, usize)> {
        self.selection().map(|(a, b)| (self.offset_of(a), self.offset_of(b)))
    }

    pub fn selected_text(&self) -> Option<String> {
        let (a, b) = self.selection_offsets()?;
        Some(self.text()[a..b].to_string())
    }

    /// Call before a cursor movement: `extend` (Shift held) starts or grows a
    /// selection; otherwise any selection is dropped.
    pub fn prepare_move(&mut self, extend: bool) {
        self.last_edit = None;
        if extend {
            self.anchor.get_or_insert(self.cursor());
        } else {
            self.anchor = None;
        }
    }

    pub fn select_all(&mut self) {
        self.anchor = Some((0, 0));
        let last = self.lines.len() - 1;
        self.set_cursor((last, self.lines[last].chars().count()));
    }

    pub fn clear_selection(&mut self) {
        self.anchor = None;
    }

    /// Removes the selected text. Returns false if nothing was selected.
    fn raw_delete_selection(&mut self) -> bool {
        let Some((start, end)) = self.selection() else {
            self.anchor = None;
            return false;
        };
        let tail = self.lines[end.0][char_to_byte_idx(&self.lines[end.0], end.1)..].to_string();
        let head_end = char_to_byte_idx(&self.lines[start.0], start.1);
        let lines = self.lines_mut();
        lines[start.0].truncate(head_end);
        lines[start.0].push_str(&tail);
        lines.drain(start.0 + 1..=end.0);
        self.set_cursor(start);
        self.anchor = None;
        true
    }

    /// Selects bytes `start..end` of the text, cursor at the end.
    pub fn select_offsets(&mut self, start: usize, end: usize) {
        let start = self.pos_of_offset(start);
        let end = self.pos_of_offset(end);
        self.set_cursor(end);
        self.anchor = (start != end).then_some(start);
    }

    /// Rows `rows` replaced by `new` (an empty range inserts before its
    /// start), the cursor then at `cursor` (row, column in chars): one
    /// undo takes it all back.
    pub fn replace_rows(&mut self, rows: std::ops::Range<usize>, new: Vec<String>, cursor: Pos) {
        let mut lines = self.lines.clone();
        let rows = rows.start.min(lines.len())..rows.end.min(lines.len());
        lines.splice(rows, new);
        if lines.is_empty() {
            lines.push(String::new());
        }
        let text = lines.join("\n");
        let row = cursor.0.min(lines.len() - 1);
        let before: usize = lines[..row].iter().map(|l| l.len() + 1).sum();
        let offset = before + char_to_byte_idx(&lines[row], cursor.1);
        self.replace_text(&text, offset.min(text.len()));
    }

    /// Replaces the whole text (undoable) and puts the cursor at byte
    /// `cursor` of the new text.
    pub fn replace_text(&mut self, text: &str, cursor: usize) {
        // `cursor` is in `text` as given: where it is once its line breaks
        // and tabs are as the editor keeps them.
        let mut cursor = cursor.min(text.len());
        while !text.is_char_boundary(cursor) {
            cursor -= 1;
        }
        let cursor = normalized(&text[..cursor]).len();
        let text = normalized(text);
        // The same text: only the cursor moves (no undo step, no new version).
        if !self.has_text(&text) {
            self.checkpoint(EditKind::Other);
            *self.lines_mut() = vec![String::new()];
            self.set_cursor((0, 0));
            self.raw_insert_str(&text);
        }
        // Typing after it is a step of its own, as after any change.
        self.last_edit = None;
        self.anchor = None;
        let pos = self.pos_of_offset(cursor);
        self.set_cursor(pos);
    }

    /// Comments out the selected lines (or the cursor's) with `-- `, or
    /// uncomments them if they all are.
    /// Selects the word at `pos`: what runs between spaces there, not a
    /// `,`, `;` or bracket around it (`users.email` in `users.email,`).
    /// False on a space.
    pub fn select_word_at(&mut self, pos: Pos) -> bool {
        let line: Vec<char> = self.lines[pos.0].chars().collect();
        let part = |c: char| !c.is_whitespace() && !matches!(c, ',' | ';' | '(' | ')');
        let at = pos.1.min(line.len());
        // On the word, or right after its end (a click past the last letter).
        let at = if line.get(at).is_some_and(|c| part(*c)) {
            at
        } else if at > 0 && part(line[at - 1]) {
            at - 1
        } else {
            return false;
        };
        let start = (0..at).rev().take_while(|&i| part(line[i])).last().unwrap_or(at);
        let end = (at..line.len()).take_while(|&i| part(line[i])).last().map_or(at, |i| i + 1);
        self.set_anchor(Some((pos.0, start)));
        self.set_cursor((pos.0, end));
        true
    }

    pub fn toggle_comment(&mut self) {
        let (first, last) = match self.selection() {
            // A selection ending at column 0 doesn't include that line.
            Some((a, b)) if b.1 == 0 && b.0 > a.0 => (a.0, b.0 - 1),
            Some((a, b)) => (a.0, b.0),
            None => (self.cursor_row, self.cursor_row),
        };
        let rows = first..=last;
        let code = |l: &String| !l.trim().is_empty();
        let all_commented =
            self.lines[rows.clone()].iter().filter(|l| code(l)).all(|l| l.trim_start().starts_with("--"));
        let indent = self.lines[rows.clone()]
            .iter()
            .filter(|l| code(l))
            .map(|l| l.chars().take_while(|c| *c == ' ').count())
            .min()
            .unwrap_or(0);
        self.checkpoint(EditKind::Other);
        let mut cursor_shift: isize = 0;
        let mut anchor_shift: isize = 0;
        let anchor_row = self.anchor.map(|a| a.0);
        for row in rows {
            let line = &mut self.lines_mut()[row];
            let delta: isize = if all_commented {
                let lead = line.len() - line.trim_start().len();
                if !line[lead..].starts_with("--") {
                    continue;
                }
                let n = if line[lead + 2..].starts_with(' ') { 3 } else { 2 };
                line.replace_range(lead..lead + n, "");
                -(n as isize)
            } else if code(line) {
                let at = char_to_byte_idx(line, indent);
                line.insert_str(at, "-- ");
                3
            } else {
                0
            };
            if row == self.cursor_row {
                cursor_shift = delta;
            }
            if Some(row) == anchor_row {
                anchor_shift = delta;
            }
        }
        let shift = |col: usize, d: isize| col.saturating_add_signed(d);
        self.cursor_col = shift(self.cursor_col, cursor_shift).min(self.lines[self.cursor_row].chars().count());
        if let Some((r, c)) = self.anchor {
            self.anchor = Some((r, shift(c, anchor_shift).min(self.lines[r].chars().count())));
        }
    }

    /// Tab: spaces up to the next stop of four, or, over a selection of
    /// several lines, those lines four spaces in.
    pub fn indent(&mut self) {
        if self.selection().is_some_and(|(a, b)| a.0 != b.0) {
            return self.shift_lines(true);
        }
        // What's selected goes first: the stop is counted from where the
        // spaces land. One step to undo.
        self.checkpoint(EditKind::Other);
        self.raw_delete_selection();
        let col = self.cursor_display_col();
        self.raw_insert_str(&" ".repeat(INDENT - col % INDENT));
    }

    /// Shift+Tab: the cursor's line (or the selected lines) up to four
    /// spaces out.
    pub fn outdent(&mut self) {
        self.shift_lines(false);
    }

    /// The selected lines (or the cursor's) four spaces in or out; the
    /// cursor and the selection's other end stay on their text.
    fn shift_lines(&mut self, inward: bool) {
        let (first, last) = match self.selection() {
            // A selection ending at column 0 doesn't include that line.
            Some((a, b)) if b.1 == 0 && b.0 > a.0 => (a.0, b.0 - 1),
            Some((a, b)) => (a.0, b.0),
            None => (self.cursor_row, self.cursor_row),
        };
        let deltas: Vec<isize> = self.lines[first..=last]
            .iter()
            .map(|l| {
                if inward {
                    if l.trim().is_empty() { 0 } else { INDENT as isize }
                } else {
                    -(l.chars().take(INDENT).take_while(|c| *c == ' ').count() as isize)
                }
            })
            .collect();
        if deltas.iter().all(|d| *d == 0) {
            return;
        }
        self.checkpoint(EditKind::Other);
        let anchor_row = self.anchor.map(|a| a.0);
        let (mut cursor_shift, mut anchor_shift) = (0, 0);
        for (row, delta) in (first..=last).zip(deltas) {
            let line = &mut self.lines_mut()[row];
            if delta > 0 {
                line.insert_str(0, &" ".repeat(INDENT));
            } else {
                line.replace_range(..delta.unsigned_abs(), "");
            }
            if row == self.cursor_row {
                cursor_shift = delta;
            }
            if Some(row) == anchor_row {
                anchor_shift = delta;
            }
        }
        self.last_edit = None;
        // A selection from a line's start keeps the whole line.
        let shift = |col: usize, d: isize| if d > 0 && col == 0 { 0 } else { col.saturating_add_signed(d) };
        self.cursor_col = shift(self.cursor_col, cursor_shift).min(self.lines[self.cursor_row].chars().count());
        if let Some((r, c)) = self.anchor {
            self.anchor = Some((r, shift(c, anchor_shift).min(self.lines[r].chars().count())));
        }
    }

    /// The bracket matching the one at or just before the cursor, as
    /// (that bracket, its match). Quotes aren't considered.
    pub fn matching_bracket(&self) -> Option<(Pos, Pos)> {
        let text = self.text();
        let at = self.cursor_offset();
        let is_bracket = |c: char| "()[]{}".contains(c);
        let here = text[at..].chars().next().filter(|c| is_bracket(*c)).map(|c| (at, c));
        let before = text[..at].chars().next_back().filter(|c| is_bracket(*c)).map(|c| (at - c.len_utf8(), c));
        let (pos, c) = here.or(before)?;
        let (open, close, forward) = match c {
            '(' => ('(', ')', true),
            '[' => ('[', ']', true),
            '{' => ('{', '}', true),
            ')' => ('(', ')', false),
            ']' => ('[', ']', false),
            _ => ('{', '}', false),
        };
        let mut depth = 0usize;
        let found = if forward {
            text[pos..].char_indices().find_map(|(i, ch)| {
                if ch == open {
                    depth += 1;
                } else if ch == close {
                    depth -= 1;
                    if depth == 0 {
                        return Some(pos + i);
                    }
                }
                None
            })
        } else {
            text[..=pos].char_indices().rev().find_map(|(i, ch)| {
                if ch == close {
                    depth += 1;
                } else if ch == open {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i);
                    }
                }
                None
            })
        }?;
        Some((self.pos_of_offset(pos), self.pos_of_offset(found)))
    }

    // ---------------------------------------------------------------- undo

    fn checkpoint(&mut self, kind: EditKind) {
        self.version = next_version();
        if !(kind == EditKind::Typing && self.last_edit == Some(EditKind::Typing)) {
            self.undo.push(Snapshot { lines: self.lines.clone(), cursor: self.cursor() });
        }
        self.redo.clear();
        self.last_edit = Some(kind);
    }

    fn restore(&mut self, snap: Snapshot) {
        self.version = next_version();
        *self.lines_mut() = snap.lines;
        self.set_cursor(snap.cursor);
        self.anchor = None;
        self.last_edit = None;
    }

    pub fn undo(&mut self) -> bool {
        let Some(snap) = self.undo.pop() else { return false };
        self.redo.push(Snapshot { lines: self.lines.clone(), cursor: self.cursor() });
        self.restore(snap);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(snap) = self.redo.pop() else { return false };
        self.undo.push(Snapshot { lines: self.lines.clone(), cursor: self.cursor() });
        self.restore(snap);
        true
    }

    // ------------------------------------------------------------- editing

    /// Replaces the whole contents (undoable), cursor at the end.
    pub fn set_text(&mut self, text: &str) {
        let text = normalized(text);
        // The same text: only the cursor goes to the end.
        if self.has_text(&text) {
            // Typing after it is a step of its own, as after any change.
            self.last_edit = None;
            self.anchor = None;
            let last = self.lines.len() - 1;
            let end = (last, self.lines[last].chars().count());
            return self.set_cursor(end);
        }
        self.checkpoint(EditKind::Other);
        *self.lines_mut() = vec![String::new()];
        self.set_cursor((0, 0));
        self.anchor = None;
        self.raw_insert_str(&text);
    }

    pub fn insert_char(&mut self, c: char) {
        let kind = if self.selection().is_some() || c.is_whitespace() { EditKind::Other } else { EditKind::Typing };
        self.checkpoint(kind);
        self.raw_delete_selection();
        let (row, col) = (self.cursor_row, self.cursor_col);
        let line = &mut self.lines_mut()[row];
        let byte_idx = char_to_byte_idx(line, col);
        line.insert(byte_idx, c);
        self.cursor_col += 1;
        if c.is_whitespace() {
            self.last_edit = None;
        }
    }

    /// Inserts pasted text, normalising line endings and expanding tabs.
    pub fn insert_str(&mut self, text: &str) {
        // Nothing pasted over nothing selected changes nothing.
        if text.is_empty() && self.selection().is_none() {
            return;
        }
        self.checkpoint(EditKind::Other);
        self.raw_delete_selection();
        self.raw_insert_str(text);
    }

    fn raw_insert_str(&mut self, text: &str) {
        let text = normalized(text);
        for (i, part) in text.split('\n').enumerate() {
            if i > 0 {
                self.raw_newline();
            }
            let (row, col) = (self.cursor_row, self.cursor_col);
            let line = &mut self.lines_mut()[row];
            let byte_idx = char_to_byte_idx(line, col);
            line.insert_str(byte_idx, part);
            self.cursor_col += part.chars().count();
        }
    }

    pub fn insert_newline(&mut self) {
        self.checkpoint(EditKind::Other);
        self.raw_delete_selection();
        self.raw_newline();
    }

    fn raw_newline(&mut self) {
        let (row, col) = (self.cursor_row, self.cursor_col);
        let lines = self.lines_mut();
        let byte_idx = char_to_byte_idx(&lines[row], col);
        let rest = lines[row].split_off(byte_idx);
        lines.insert(row + 1, rest);
        self.cursor_row += 1;
        self.cursor_col = 0;
    }

    /// Deletes the selection, if any. Returns its text.
    pub fn cut(&mut self) -> Option<String> {
        let text = self.selected_text()?;
        self.checkpoint(EditKind::Other);
        self.raw_delete_selection();
        Some(text)
    }

    pub fn backspace(&mut self) {
        // At the very start with nothing selected: nothing to change (and
        // so no undo step, and the text's version stays).
        if self.selection().is_none() && self.cursor() == (0, 0) {
            return;
        }
        self.checkpoint(EditKind::Other);
        if self.raw_delete_selection() {
            return;
        }
        let (row, col) = (self.cursor_row, self.cursor_col);
        if col > 0 {
            let line = &mut self.lines_mut()[row];
            let byte_idx = char_to_byte_idx(line, col - 1);
            line.remove(byte_idx);
            self.cursor_col -= 1;
        } else if row > 0 {
            let prev_len = self.lines[row - 1].chars().count();
            let lines = self.lines_mut();
            let current = lines.remove(row);
            lines[row - 1].push_str(&current);
            self.cursor_row -= 1;
            self.cursor_col = prev_len;
        }
    }

    pub fn delete(&mut self) {
        let last = self.lines.len() - 1;
        if self.selection().is_none() && self.cursor() == (last, self.line_len(last)) {
            return;
        }
        self.checkpoint(EditKind::Other);
        if self.raw_delete_selection() {
            return;
        }
        let (row, col) = (self.cursor_row, self.cursor_col);
        let line_len = self.lines[row].chars().count();
        if col < line_len {
            let line = &mut self.lines_mut()[row];
            let byte_idx = char_to_byte_idx(line, col);
            line.remove(byte_idx);
        } else if row + 1 < self.lines.len() {
            let lines = self.lines_mut();
            let next = lines.remove(row + 1);
            lines[row].push_str(&next);
        }
    }

    /// Replaces the `len` chars before the cursor on the current line with
    /// `text` (used by autocomplete).
    pub fn replace_before_cursor(&mut self, len: usize, text: &str) {
        if len == 0 && text.is_empty() {
            return;
        }
        self.checkpoint(EditKind::Other);
        self.anchor = None;
        let (row, col) = (self.cursor_row, self.cursor_col);
        let line = &mut self.lines_mut()[row];
        let start = char_to_byte_idx(line, col.saturating_sub(len));
        let end = char_to_byte_idx(line, col);
        line.replace_range(start..end, "");
        self.cursor_col = col.saturating_sub(len);
        // As typed: a snippet of several lines is several lines.
        self.raw_insert_str(text);
    }

    // ------------------------------------------------------------ movement

    pub fn move_left(&mut self) {
        if self.cursor_col > 0 {
            self.cursor_col -= 1;
        } else if self.cursor_row > 0 {
            self.cursor_row -= 1;
            self.cursor_col = self.lines[self.cursor_row].chars().count();
        }
    }

    pub fn move_right(&mut self) {
        let line_len = self.lines[self.cursor_row].chars().count();
        if self.cursor_col < line_len {
            self.cursor_col += 1;
        } else if self.cursor_row + 1 < self.lines.len() {
            self.cursor_row += 1;
            self.cursor_col = 0;
        }
    }

    pub fn move_up(&mut self) {
        if self.cursor_row > 0 {
            self.cursor_row -= 1;
            self.cursor_col = self.cursor_col.min(self.lines[self.cursor_row].chars().count());
        }
    }

    pub fn move_down(&mut self) {
        if self.cursor_row + 1 < self.lines.len() {
            self.cursor_row += 1;
            self.cursor_col = self.cursor_col.min(self.lines[self.cursor_row].chars().count());
        }
    }

    pub fn page_up(&mut self, lines: usize) {
        for _ in 0..lines.max(1) {
            self.move_up();
        }
    }

    pub fn page_down(&mut self, lines: usize) {
        for _ in 0..lines.max(1) {
            self.move_down();
        }
    }

    pub fn move_home(&mut self) {
        self.cursor_col = 0;
    }

    pub fn move_end(&mut self) {
        self.cursor_col = self.lines[self.cursor_row].chars().count();
    }

    pub fn move_doc_start(&mut self) {
        self.set_cursor((0, 0));
    }

    pub fn move_doc_end(&mut self) {
        let last = self.lines.len() - 1;
        self.set_cursor((last, self.lines[last].chars().count()));
    }

    fn char_before(&self) -> Option<char> {
        let line = &self.lines[self.cursor_row];
        if self.cursor_col == 0 {
            return (self.cursor_row > 0).then_some('\n');
        }
        line.chars().nth(self.cursor_col - 1)
    }

    fn char_at(&self) -> Option<char> {
        let line = &self.lines[self.cursor_row];
        match line.chars().nth(self.cursor_col) {
            Some(c) => Some(c),
            None => (self.cursor_row + 1 < self.lines.len()).then_some('\n'),
        }
    }

    /// Moves to the start of the previous word.
    pub fn move_word_left(&mut self) {
        while self.char_before().is_some_and(|c| !is_word_char(c)) {
            self.move_left();
        }
        while self.char_before().is_some_and(is_word_char) {
            self.move_left();
        }
    }

    /// Moves to the end of the next word.
    pub fn move_word_right(&mut self) {
        while self.char_at().is_some_and(|c| !is_word_char(c)) {
            self.move_right();
        }
        while self.char_at().is_some_and(is_word_char) {
            self.move_right();
        }
    }
}

pub use crate::language::is_word_char;

fn char_to_byte_idx(s: &str, char_idx: usize) -> usize {
    s.char_indices().nth(char_idx).map_or(s.len(), |(b, _)| b)
}

fn floor_char_boundary(s: &str, mut idx: usize) -> usize {
    while !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

/// `text` as the editor keeps it: `\n` line breaks, a tab as 4 spaces.
fn normalized(text: &str) -> std::borrow::Cow<'_, str> {
    if text.contains(['\r', '\t']) {
        text.replace("\r\n", "\n").replace('\r', "\n").replace('\t', "    ").into()
    } else {
        text.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest::proptest! {
    // Cases that failed once are kept in tests/ (proptest's default would
    // be a folder at the crate's root) and tried again first.
    #![proptest_config(ProptestConfig {
        failure_persistence: Some(Box::new(proptest::test_runner::FileFailurePersistence::Direct(
            "tests/proptest-regressions/editor.txt",
        ))),
        ..ProptestConfig::with_cases(400)
    })]

        /// Random editing keeps the cursor inside the text and never panics.
        #[test]
        fn editor_survives_random_edits(ops in prop::collection::vec((0u8..21, any::<char>(), "[a-zž\n ]{0,4}"), 0..60)) {
            let mut ed = TextEditor::new();
            for (op, ch, s) in ops {
                match op {
                    0 => ed.insert_char(if ch.is_control() { 'x' } else { ch }),
                    1 => ed.insert_str(&s),
                    2 => ed.insert_newline(),
                    3 => ed.backspace(),
                    4 => ed.delete(),
                    5 => { ed.prepare_move(ch.is_alphabetic()); ed.move_left(); }
                    6 => { ed.prepare_move(ch.is_alphabetic()); ed.move_right(); }
                    7 => { ed.prepare_move(ch.is_alphabetic()); ed.move_up(); }
                    8 => { ed.prepare_move(ch.is_alphabetic()); ed.move_down(); }
                    9 => { ed.prepare_move(false); ed.move_word_left(); }
                    10 => { ed.prepare_move(false); ed.move_word_right(); }
                    11 => { ed.undo(); }
                    12 => { ed.redo(); }
                    13 => ed.select_all(),
                    14 => { ed.cut(); }
                    15 => ed.replace_before_cursor(s.chars().count() % 3, &s),
                    16 => ed.set_text(&s),
                    17 => ed.indent(),
                    18 => ed.outdent(),
                    19 => { let row = ch as usize % ed.lines.len(); ed.set_anchor(Some((row, 0))); }
                    _ => ed.scroll_to_cursor(5, 10),
                }
                prop_assert!(ed.cursor_row < ed.lines.len());
                prop_assert!(ed.cursor_col <= ed.lines[ed.cursor_row].chars().count());
                if let Some((r, c)) = ed.anchor {
                    prop_assert!(r < ed.lines.len() && c <= ed.lines[r].chars().count());
                }
                let offset = ed.cursor_offset();
                prop_assert!(offset <= ed.text().len());
                prop_assert_eq!(ed.pos_of_offset(offset), (ed.cursor_row, ed.cursor_col));
                // The kept line starts are the text's, after every change.
                let text = ed.text();
                let mut start = 0;
                for (row, line) in ed.lines.iter().enumerate() {
                    prop_assert_eq!(ed.line_start(row), start);
                    for (col, (at, _)) in line.char_indices().chain([(line.len(), ' ')]).enumerate() {
                        prop_assert_eq!(ed.pos_of_offset(start + at), (row, col));
                        prop_assert_eq!(ed.offset_of((row, col)), start + at);
                    }
                    start += line.len() + 1;
                }
                let last = ed.lines.len() - 1;
                prop_assert_eq!(ed.pos_of_offset(text.len() + 5), (last, ed.lines[last].chars().count()));
                prop_assert!(ed.has_text(&text));
                let (longer, more_lines) = (format!("{text}x"), format!("{text}\n"));
                prop_assert!(!ed.has_text(&longer) && !ed.has_text(&more_lines));
                prop_assert_eq!(ed.is_blank(), text.trim().is_empty());
            }
        }
    }

    fn editor(text: &str) -> TextEditor {
        TextEditor::with_text(text)
    }

    #[test]
    fn insert_and_backspace_across_lines() {
        let mut e = TextEditor::new();
        e.insert_str("ab");
        e.insert_newline();
        e.insert_char('c');
        assert_eq!(e.text(), "ab\nc");
        e.backspace();
        e.backspace();
        assert_eq!(e.text(), "ab");
        assert_eq!((e.cursor_row, e.cursor_col), (0, 2));
    }

    #[test]
    fn paste_normalises_line_endings() {
        let e = editor("a\r\nb\rc\td");
        assert_eq!(e.text(), "a\nb\nc    d");
        assert_eq!((e.cursor_row, e.cursor_col), (2, 6));
    }

    #[test]
    fn paste_in_middle_of_line() {
        let mut e = editor("ad");
        e.move_left();
        e.insert_str("b\nc");
        assert_eq!(e.text(), "ab\ncd");
        assert_eq!((e.cursor_row, e.cursor_col), (1, 1));
    }

    #[test]
    fn delete_joins_lines() {
        let mut e = editor("a\nb");
        e.move_up();
        e.move_end();
        e.delete();
        assert_eq!(e.text(), "ab");
    }

    #[test]
    fn multibyte_chars() {
        let mut e = editor("ąčę");
        e.move_left();
        e.backspace();
        assert_eq!(e.text(), "ąę");
        assert_eq!(e.cursor_offset(), "ą".len());
    }

    #[test]
    fn offsets_round_trip() {
        let e = editor("ab\nčd\n");
        for offset in [0, 1, 2, 3, 3 + "č".len(), 6, 7] {
            assert_eq!(e.offset_of(e.pos_of_offset(offset)), offset, "offset {offset}");
        }
        assert_eq!(e.pos_of_offset(999), (2, 0));
    }

    #[test]
    fn display_col_accounts_for_wide_chars() {
        let e = editor("日本x");
        assert_eq!(e.cursor_col, 3);
        assert_eq!(e.cursor_display_col(), 5);
    }

    /// A double click (or Alt+W): what runs between spaces, without a
    /// comma or bracket around it.
    #[test]
    fn a_word_is_what_runs_between_spaces() {
        let mut e = editor("select users.email, count(id) from t");
        assert!(e.select_word_at((0, 10)));
        assert_eq!(e.selected_text().as_deref(), Some("users.email"));
        assert!(e.select_word_at((0, 26)));
        assert_eq!(e.selected_text().as_deref(), Some("id"));
        assert!(e.select_word_at((0, 6)), "right after a word: that word");
        assert_eq!(e.selected_text().as_deref(), Some("select"));
        let mut e = editor("a  b");
        assert!(!e.select_word_at((0, 2)), "between spaces: nothing");
    }

    #[test]
    fn scrolls_to_keep_cursor_visible() {
        let mut e = editor("1\n2\n3\n4\n5\n6\n7");
        e.scroll_to_cursor(3, 10);
        assert_eq!(e.scroll_row, 4);
        e.page_up(6);
        e.scroll_to_cursor(3, 10);
        assert_eq!(e.scroll_row, 0);

        let mut e = editor(&"x".repeat(30));
        e.scroll_to_cursor(1, 10);
        assert_eq!(e.scroll_col, 21);
        e.move_home();
        e.scroll_to_cursor(1, 10);
        assert_eq!(e.scroll_col, 0);
    }

    #[test]
    fn the_wheel_scrolls_the_view_and_keeps_the_cursor_and_selection() {
        let mut e = editor("1\n2\n3\n4\n5\n6\n7");
        e.select_offsets(0, 13);
        e.scroll_to_cursor(3, 10);
        assert_eq!(e.scroll_row, 4);
        e.scroll_view(-3, 3);
        e.scroll_to_cursor(3, 10);
        assert_eq!(e.scroll_row, 1, "stays where it was put");
        assert!(!e.cursor_in_view(3) && e.selection().is_some());
        e.scroll_view(-9, 3);
        assert_eq!(e.scroll_row, 0);
        e.scroll_view(9, 3);
        assert_eq!(e.scroll_row, 4, "not past the end");
        // Typing (or moving) brings the cursor back into view.
        e.scroll_view(-4, 3);
        e.insert_char('x');
        e.scroll_to_cursor(3, 10);
        assert!(e.cursor_in_view(3));
    }

    #[test]
    fn undo_keeps_within_its_memory_budget() {
        let mut e = TextEditor::new();
        let big = "x".repeat(10 << 20);
        for _ in 0..20 {
            e.set_text(&big);
        }
        assert!(e.undo.bytes <= UNDO_BYTES && e.undo.steps.len() < 20);
        assert_eq!(e.undo.bytes, e.undo.steps.iter().map(Snapshot::bytes).sum::<usize>());
        // A single step bigger than the budget is still kept.
        let mut e = TextEditor::new();
        e.set_text(&"y".repeat(UNDO_BYTES + 1));
        e.set_text("small");
        assert!(e.undo() && e.text().starts_with('y'));
        // The step before it no longer fits.
        assert!(!e.undo());
        assert!(e.redo() && e.text() == "small");
    }

    #[test]
    fn undo_groups_typing_by_word() {
        let mut e = TextEditor::new();
        for c in "select 1".chars() {
            e.insert_char(c);
        }
        assert!(e.undo());
        assert_eq!(e.text(), "select ");
        assert!(e.undo());
        assert_eq!(e.text(), "select");
        assert!(e.undo());
        assert_eq!(e.text(), "");
        assert!(!e.undo());
        assert!(e.redo());
        assert!(e.redo());
        assert_eq!(e.text(), "select ");
    }

    #[test]
    fn moving_the_cursor_ends_a_typing_group() {
        let mut e = TextEditor::new();
        e.insert_char('a');
        e.prepare_move(false);
        e.move_left();
        e.insert_char('b');
        e.undo();
        assert_eq!(e.text(), "a");
    }

    #[test]
    fn new_edit_clears_redo() {
        let mut e = editor("x");
        e.insert_char('y');
        e.undo();
        e.insert_char('z');
        assert!(!e.redo());
        assert_eq!(e.text(), "xz");
    }

    #[test]
    fn set_text_is_undoable() {
        let mut e = editor("old");
        e.set_text("new");
        e.undo();
        assert_eq!(e.text(), "old");
    }

    #[test]
    fn shift_selection_and_replace() {
        let mut e = editor("hello world");
        e.prepare_move(true);
        e.move_word_left();
        assert_eq!(e.selected_text().as_deref(), Some("world"));
        e.insert_char('X');
        assert_eq!(e.text(), "hello X");
        e.undo();
        assert_eq!(e.text(), "hello world");
    }

    #[test]
    fn multiline_selection_cut_and_select_all() {
        let mut e = editor("ab\ncd\nef");
        e.move_doc_start();
        e.move_right();
        e.prepare_move(true);
        e.move_down();
        e.move_down();
        assert_eq!(e.selected_text().as_deref(), Some("b\ncd\ne"));
        assert_eq!(e.cut().as_deref(), Some("b\ncd\ne"));
        assert_eq!(e.text(), "af");
        e.select_all();
        assert_eq!(e.selected_text().as_deref(), Some("af"));
        e.backspace();
        assert!(e.is_empty());
    }

    #[test]
    fn plain_move_clears_selection() {
        let mut e = editor("abc");
        e.prepare_move(true);
        e.move_left();
        assert!(e.selection().is_some());
        e.prepare_move(false);
        e.move_left();
        assert!(e.selection().is_none());
    }

    #[test]
    fn word_movement() {
        let mut e = editor("select a.b,  c\nfrom");
        e.move_doc_start();
        e.move_word_right();
        assert_eq!(e.cursor_col, 6);
        e.move_word_right();
        assert_eq!(e.cursor_col, 8);
        e.move_word_right();
        assert_eq!(e.cursor_col, 10);
        e.move_word_right();
        e.move_word_right();
        assert_eq!((e.cursor_row, e.cursor_col), (1, 4));
        e.move_word_left();
        assert_eq!((e.cursor_row, e.cursor_col), (1, 0));
        e.move_word_left();
        assert_eq!((e.cursor_row, e.cursor_col), (0, 13));
    }

    #[test]
    fn a_key_that_changes_nothing_leaves_the_version_and_undo_alone() {
        let mut e = editor("ab");
        e.set_cursor((0, 0));
        let version = e.version();
        e.backspace();
        e.set_cursor((0, 2));
        e.delete();
        // An empty paste, the same text set again, nothing replaced by nothing.
        e.insert_str("");
        e.set_text("ab");
        e.replace_text("ab", 1);
        e.replace_rows(0..1, vec!["ab".into()], (0, 0));
        e.replace_before_cursor(0, "");
        assert_eq!(e.version(), version);
        assert!(!e.undo(), "no empty undo steps");
        assert_eq!(e.cursor(), (0, 0), "the cursor still goes where it's asked");
        e.set_text("ab");
        assert_eq!(e.cursor(), (0, 2), "set_text: at the end, as with new text");
        // Typing before and after it stays two undo steps.
        let mut e = editor("");
        e.insert_char('a');
        e.set_text("a");
        e.insert_char('b');
        e.undo();
        assert_eq!(e.text(), "a", "only what was typed after it");
        // Text with a tab or CRLF is the same as the editor keeps it, and
        // the cursor is placed after the tab as given.
        let mut e = editor("");
        e.set_text("a\tb\r\nc");
        let version = e.version();
        e.set_text("a\tb\r\nc");
        e.replace_text("a\tb\r\nc", 2);
        assert_eq!(e.version(), version);
        assert_eq!(e.cursor(), (0, 5), "after the tab's 4 spaces");
    }

    #[test]
    fn replace_before_cursor() {
        let mut e = editor("select us");
        e.replace_before_cursor(2, "users");
        assert_eq!(e.text(), "select users");
        assert_eq!(e.cursor_col, 12);
        // A snippet of several lines (completion's) is several lines.
        let mut e = editor("-- x\ntop");
        e.replace_before_cursor(3, "select *\nfrom t");
        assert_eq!(e.lines(), ["-- x", "select *", "from t"]);
        assert_eq!(e.cursor(), (2, 6));
    }

    #[test]
    fn toggles_line_comments() {
        let mut ed = TextEditor::with_text("select 1\n  from t\n\nwhere x");
        ed.select_all();
        ed.toggle_comment();
        assert_eq!(ed.text(), "-- select 1\n--   from t\n\n-- where x");
        ed.toggle_comment();
        assert_eq!(ed.text(), "select 1\n  from t\n\nwhere x");
        ed.clear_selection();
        ed.set_cursor((1, 4));
        ed.toggle_comment();
        assert_eq!((ed.text().lines().nth(1).unwrap(), ed.cursor_col), ("  -- from t", 7));
        assert!(ed.undo());
        assert_eq!(ed.text(), "select 1\n  from t\n\nwhere x");
    }

    #[test]
    fn finds_matching_brackets() {
        let mut ed = TextEditor::with_text("f(a, (b), [c])");
        ed.set_cursor((0, 1));
        assert_eq!(ed.matching_bracket(), Some(((0, 1), (0, 13))));
        ed.set_cursor((0, 8));
        assert_eq!(ed.matching_bracket(), Some(((0, 7), (0, 5))));
        ed.set_cursor((0, 3));
        assert_eq!(ed.matching_bracket(), None);
    }

    #[test]
    fn indent_goes_to_the_next_stop_and_outdent_takes_what_is_there() {
        let mut ed = TextEditor::new();
        // No selection: spaces to the next stop of four, by the columns
        // shown (a wide character takes two).
        ed.set_text("ab");
        ed.set_cursor((0, 2));
        ed.indent();
        assert_eq!((ed.text(), ed.cursor()), ("ab  ".to_string(), (0, 4)));
        ed.indent();
        assert_eq!(ed.text(), "ab      ");
        ed.set_text("日");
        ed.set_cursor((0, 1));
        ed.indent();
        assert_eq!(ed.text(), "日  ");

        // Shift+Tab takes up to four spaces from the line's start, wherever
        // the cursor is; none there changes nothing, not even the undo.
        ed.set_text("      x");
        ed.set_cursor((0, 7));
        ed.outdent();
        assert_eq!((ed.text(), ed.cursor()), ("  x".to_string(), (0, 3)));
        ed.outdent();
        assert_eq!(ed.text(), "x");
        let mut plain = TextEditor::new();
        plain.insert_char('x');
        let before = plain.undo.steps.len();
        plain.outdent();
        assert_eq!((plain.text(), plain.undo.steps.len()), ("x".to_string(), before));

        // Lines selected: blank ones stay blank, and a selection ending at
        // a line's start leaves that line.
        ed.set_text("a\n\nb\nc");
        ed.set_anchor(Some((0, 0)));
        ed.set_cursor((3, 0));
        ed.indent();
        assert_eq!(ed.text(), "    a\n\n    b\nc");
        assert_eq!(ed.selected_text().as_deref(), Some("    a\n\n    b\n"));
        ed.outdent();
        assert_eq!(ed.text(), "a\n\nb\nc");

        // A selection inside one line is replaced by the indent, as typing.
        ed.set_text("abcd");
        ed.set_anchor(Some((0, 1)));
        ed.set_cursor((0, 3));
        ed.indent();
        assert_eq!(ed.text(), "a   d");
        assert!(ed.undo());
        assert_eq!(ed.text(), "abcd");
    }
}
