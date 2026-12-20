//! Ctrl+K (its letters, which-key, the list of every command) and the
//! panes' menus.

use super::*;
use crate::app::commands::Command;

/// A pop-up menu: what can be done here, each with its key; what doesn't
/// apply dimmed.
pub(super) fn draw_menu(f: &mut Frame, app: &mut App, area: Rect) {
    let t = theme();
    let Some(menu) = &mut app.popups.menu else { return };
    let label_w = menu.items.iter().map(|i| i.label.chars().count()).max().unwrap_or(0);
    let keys_w = menu.items.iter().map(|i| i.keys.chars().count()).max().unwrap_or(0);
    let width = ((label_w + keys_w + 6) as u16).min(area.width);
    let rows = menu.rows(usize::from(area.height.saturating_sub(2)));
    let height = (rows.len() as u16 + 2).min(area.height);
    // Open at the pointer, kept on screen.
    let left = menu.at.0.min(area.right().saturating_sub(width));
    let top = menu.at.1.min(area.bottom().saturating_sub(height));
    let rect = Rect { x: left, y: top, width, height };
    // Too long for the screen: the selection stays in sight.
    let room = usize::from(height.saturating_sub(2)).max(1);
    let at = rows.iter().position(|r| *r == Some(menu.selected)).unwrap_or(0);
    if at < menu.scroll {
        menu.scroll = at;
    } else if at >= menu.scroll + room {
        menu.scroll = at + 1 - room;
    }
    menu.scroll = menu.scroll.min(rows.len().saturating_sub(room));
    let mut drawn = Vec::new();
    let lines: Vec<Line> = rows
        .iter()
        .enumerate()
        .skip(menu.scroll)
        .take(room)
        .map(|(row, entry)| {
            let Some(i) = *entry else {
                return Line::from(Span::styled("─".repeat(usize::from(width.saturating_sub(2))), dim()));
            };
            drawn.push((rect.y + 1 + (row - menu.scroll) as u16, i));
            let item = &menu.items[i];
            let selected = i == menu.selected;
            let style = match (selected, item.dimmed) {
                (true, true) => muted().bg(t.active),
                (true, false) => bold(t.text_bright).bg(t.active),
                (false, true) => dim(),
                (false, false) => fg(t.text),
            };
            let pad = label_w.saturating_sub(item.label.chars().count()) + 2;
            Line::from(vec![
                Span::styled(format!(" {}{}", item.label, " ".repeat(pad)), style),
                Span::styled(format!("{:>keys_w$} ", item.keys), if selected { muted().bg(t.active) } else { dim() }),
            ])
        })
        .collect();
    let title = if rows.len() > room {
        format!("{} {}/{}", menu.title, menu.selected + 1, menu.items.len())
    } else {
        menu.title.to_string()
    };
    let block = popup(&title, t.accent)
        .title_bottom(Line::from(Span::styled(format!(" {} ", t!("popup.choose_close")), dim())).right_aligned());
    f.render_widget(Clear, rect);
    f.render_widget(Paragraph::new(lines).block(block), rect);
    app.hits.menu = rect;
    app.hits.menu_rows = drawn;
}

/// The command palette: a search line, then matching commands and keys.
/// `(keys, what)` pairs in two columns of `width` cells each, keys in `key_style`.
fn two_columns(items: &[(String, String)], width: usize, key_style: Style) -> Vec<Line<'static>> {
    let key_w = items.iter().map(|(k, _)| k.chars().count()).max().unwrap_or(0).min(width / 2);
    let cell = |(key, what): &(String, String)| {
        let what_w = width.saturating_sub(key_w + 3);
        vec![
            Span::styled(format!(" {:<key_w$} ", truncate(key, key_w)), key_style),
            Span::styled(format!("{:<what_w$} ", truncate(what, what_w)), fg(theme().text)),
        ]
    };
    items.chunks(2).map(|pair| Line::from(pair.iter().flat_map(cell).collect::<Vec<_>>())).collect()
}

/// What a letter that opens a group says in Ctrl+K's menu.
fn leader_group_name(letter: char) -> &'static str {
    match letter {
        't' => t!("menu.group_tab"),
        'x' => t!("menu.group_transaction"),
        'c' => t!("menu.group_connection"),
        'p' => t!("menu.group_project"),
        'e' => t!("menu.group_editor"),
        'r' => t!("menu.group_results"),
        's' => t!("menu.group_server"),
        'y' => t!("menu.group_ai"),
        _ => t!("menu.group_other"),
    }
}

/// Ctrl+K's menu: its letters by group (those not at hand here dimmed: they
/// say why instead), the open tabs by number.
fn which_key_lines(app: &App, inner: usize) -> Vec<Line<'static>> {
    use crate::app::commands::{ACTION_GROUPS, Group};
    use crate::config::keys::Action;
    let t = theme();
    let col = inner / 2;
    let dimmed = |a: Action| {
        (app.focus == Focus::Schema && a == Action::TxMode)
            || matches!(app.can(crate::app::commands::Command::Action(a)), crate::app::commands::Can::No { .. })
    };
    let group_open = app.popups.palette.as_ref().and_then(crate::app::query_screen::palette::Palette::group);
    let letters = app.keymap.leader_keys();
    // Its key, its few words, and whether it's dimmed.
    type Item = (String, String, bool);
    let mut groups_shown: Vec<char> = Vec::new();
    let groups: Vec<(Group, Vec<Item>)> = ACTION_GROUPS
        .iter()
        .map(|(group, actions)| {
            let mut items: Vec<Item> = Vec::new();
            for (keys, a) in actions.iter().flat_map(|&a| letters.iter().filter(move |(_, x)| *x == a)) {
                match (group_open, keys.as_slice()) {
                    (None, [' ']) => items.push(("Space".to_string(), a.brief().to_string(), dimmed(*a))),
                    (None, [c]) => items.push((c.to_string(), a.brief().to_string(), dimmed(*a))),
                    // A group's letter once, where the first of it would be.
                    // (Not one a letter of its own has taken over.)
                    (None, [c, _])
                        if !groups_shown.contains(c)
                            && app.keymap.leader_step(&[*c]) == crate::config::keys::LeaderStep::Group =>
                    {
                        groups_shown.push(*c);
                        items.push((c.to_string(), format!("{} ►", leader_group_name(*c)), false));
                    }
                    (Some(open), [c, second]) if open == *c => {
                        items.push((second.to_string(), a.brief().to_string(), dimmed(*a)));
                    }
                    _ => {}
                }
            }
            if *group == Group::App && group_open.is_none() {
                items.push(("F1".to_string(), t!("menu.all_keys").to_string(), false));
            }
            (*group, items)
        })
        .filter(|(_, items)| !items.is_empty())
        .collect();
    let title_w = groups.iter().map(|(g, _)| g.title().chars().count()).max().unwrap_or(0);
    let mut lines = vec![Line::from(Span::styled(format!(" {}", t!("menu.then_press")), bold(t.accent)))];
    for (group, items) in &groups {
        let mut spans = vec![Span::styled(format!(" {:<title_w$}  ", group.title().to_uppercase()), bold(t.text))];
        let mut used = title_w + 3;
        for (key, brief, dim_it) in items {
            // The letter as a key cap, apart from its words in any theme.
            let wide = key.chars().count() + brief.chars().count() + 5;
            if used + wide > inner && used > title_w + 3 {
                lines.push(Line::from(std::mem::take(&mut spans)));
                spans.push(Span::raw(" ".repeat(title_w + 3)));
                used = title_w + 3;
            }
            let (key_style, what_style) =
                if *dim_it { (dim(), dim()) } else { (bold(t.on_accent).bg(t.accent), fg(t.text)) };
            spans.push(Span::styled(format!(" {key} "), key_style));
            spans.push(Span::styled(format!(" {brief}  "), what_style));
            used += wide;
        }
        lines.push(Line::from(spans));
    }
    lines.push(Line::default());
    if app.tabs.len() > 1 && group_open.is_none() {
        // The open tabs by number: Ctrl+K 2 goes to the second.
        let tabs: Vec<(String, String)> = app
            .tabs
            .iter()
            .enumerate()
            .take(9)
            .map(|(i, tab)| {
                let here = if i == app.active_tab { format!(" ({})", t!("menu.this_one")) } else { String::new() };
                ((i + 1).to_string(), format!("{}{here}", tab.name))
            })
            .collect();
        let more = app.tabs.len().saturating_sub(9);
        let title = if more > 0 {
            format!(" {} ({})", t!("menu.tabs"), t!("menu.more_tabs", more = more))
        } else {
            format!(" {}", t!("menu.tabs"))
        };
        // Its first key spelled out, as the menu's others are (none: no hint).
        let close = app.keymap.first_label(crate::config::keys::Action::CloseTab);
        let hint =
            if close.is_empty() { String::new() } else { format!("  {}", t!("menu.close_this_tab", key = close)) };
        lines.push(Line::from(vec![Span::styled(title, bold(t.accent)), Span::styled(hint, dim())]));
        lines.extend(two_columns(&tabs, col, bold(t.accent)));
        lines.push(Line::default());
    }
    let help = if group_open.is_some() { t!("menu.group_help") } else { t!("menu.search") };
    lines.push(Line::from(Span::styled(format!(" {help}"), dim())));
    lines
}

/// The tabs along the window's top, the shown one marked; when they don't
/// all fit, the others are shortened.
/// The tab row, and each tab's columns in it (from the row's start).
fn window_tab_row(
    shown: crate::app::query_screen::window::WinTab,
    inner: usize,
) -> (Line<'static>, Vec<(u16, u16, crate::app::query_screen::window::WinTab)>) {
    use crate::app::query_screen::window::WinTab;
    let t = theme();
    let titles: Vec<(WinTab, &str)> = WinTab::ALL.iter().map(|tab| (*tab, tab.title())).collect();
    let full: usize = titles.iter().map(|(_, title)| title.chars().count() + 2).sum::<usize>() + 1;
    let others = titles.len().saturating_sub(1);
    let shown_w = titles.iter().find(|(tab, _)| *tab == shown).map_or(0, |(_, title)| title.chars().count() + 2);
    // Too wide: each other tab gets an even share (at least 3 letters).
    let share = if full > inner && others > 0 {
        (inner.saturating_sub(shown_w + 1) / others).saturating_sub(2).max(3)
    } else {
        usize::MAX
    };
    let mut spans = vec![Span::raw(" ")];
    let mut at = 1u16;
    let mut columns = Vec::new();
    for (tab, title) in titles {
        let span = if tab == shown {
            Span::styled(format!(" {title} "), bold(t.on_accent).bg(t.accent))
        } else {
            Span::styled(format!(" {} ", truncate(title, share)), muted())
        };
        let w = span.content.chars().count() as u16;
        columns.push((at, at + w, tab));
        at += w;
        spans.push(span);
    }
    (Line::from(spans), columns)
}

/// `text` in lines of at most `width` characters, broken between words
/// (a word longer than a line is cut into pieces).
fn wrap_words(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let mut word: Vec<char> = word.chars().collect();
        loop {
            let line = lines.last_mut().expect("a line");
            let used = line.chars().count();
            let gap = usize::from(used > 0);
            if used + gap + word.len() <= width {
                if gap == 1 {
                    line.push(' ');
                }
                line.extend(word.iter());
                break;
            }
            if used == 0 {
                line.extend(word.drain(..width));
                lines.push(String::new());
            } else {
                lines.push(String::new());
            }
        }
    }
    lines.retain(|l| !l.is_empty());
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

/// One item's line: its Ctrl+K letter, its words, its other key.
fn window_item_line(
    item: &crate::app::query_screen::window::WinItem,
    width: usize,
    letter_w: usize,
    selected: bool,
) -> Line<'static> {
    let t = theme();
    let bg = |style: Style| if selected { style.bg(t.active) } else { style };
    let (letter_style, label_style, key_style) = match (item.dimmed, selected) {
        (true, _) => (dim(), dim(), dim()),
        (false, true) => (bold(t.accent), bold(t.text_bright), muted()),
        (false, false) => (bold(t.accent), fg(t.text), muted()),
    };
    let letter = format!(" {:<letter_w$} ", item.letter);
    let keys_w = item.keys.chars().count();
    let label = truncate(&item.label, width.saturating_sub(letter.chars().count() + keys_w + 3));
    let pad = width.saturating_sub(letter.chars().count() + label.chars().count() + keys_w + 1);
    Line::from(vec![
        Span::styled(letter, bg(letter_style)),
        Span::styled(format!("{label}{}", " ".repeat(pad)), bg(label_style)),
        Span::styled(format!("{} ", item.keys), bg(key_style)),
    ])
}

/// Ctrl+K's window: the tabs, then the shown one (Keys: every letter; the
/// others: their groups), what the selected item does, and an open group's
/// letters beside it.
/// The window's width: as wide as its tab's longest line, up to the
/// screen's.
fn window_width(app: &App, tab: crate::app::query_screen::window::WinTab, area: Rect) -> u16 {
    let widest = if tab == crate::app::query_screen::window::WinTab::Keys {
        0
    } else {
        let items = app.win_items(tab);
        let letter_w = items.iter().map(|i| i.letter.chars().count()).max().unwrap_or(0).max(2) + 1;
        items.iter().map(|i| letter_w + i.label.chars().count() + i.keys.chars().count() + 8).max().unwrap_or(0)
    };
    fit(u16::try_from(widest).unwrap_or(u16::MAX).max(84), 30, area.width)
}

fn draw_window(f: &mut Frame, app: &App, area: Rect) -> crate::app::WindowHits {
    use crate::app::query_screen::window::{Row, WinTab};
    use crate::config::keys::Action;
    let t = theme();
    let mut hits = crate::app::WindowHits::default();
    let Some(palette) = &app.popups.palette else { return hits };
    let win = palette.win;
    let group_open = palette.group();
    hits.drawn = Some((win.tab, group_open));
    let width = window_width(app, win.tab, area);
    let inner = usize::from(width.saturating_sub(2));
    let (tab_row, tab_columns) = window_tab_row(win.tab, inner);
    let mut lines = vec![tab_row, Line::default()];
    let mut item_rows: Vec<(usize, usize)> = Vec::new();
    // Not all in sight: where the selection is, in the title.
    let mut place = String::new();
    let room = usize::from(area.height.saturating_sub(4)).max(3);
    if win.tab == WinTab::Keys {
        lines.extend(which_key_lines(app, inner));
    } else {
        let (rows, items) = app.win_layout(win.tab);
        let letter_w = items.iter().map(|i| i.letter.chars().count()).max().unwrap_or(0).max(2) + 1;
        let at = rows.iter().position(|r| matches!(r, Row::Item(i) if *i == win.selected)).unwrap_or(0);
        // The line under the list says the selected one whole, wrapped: as
        // many lines as the tab's longest needs, so the window doesn't jump.
        let hint_w = inner.saturating_sub(2);
        let sub_items = group_open.map(|g| app.group_items(g)).unwrap_or_default();
        let hint_rows = items.iter().chain(&sub_items).map(|i| wrap_words(&i.hint, hint_w).len()).max().unwrap_or(1);
        // The body's own room: the tab row, the hint and the help under it.
        let body = room.saturating_sub(4 + hint_rows).max(1);
        let first = at.saturating_sub(body.saturating_sub(1));
        if rows.len() > body {
            place = format!("  {}/{}", win.selected + 1, items.len());
        }
        for row in rows.iter().skip(first).take(body) {
            lines.push(match row {
                Row::Heading(title) => Line::from(Span::styled(format!(" {title}"), dim())),
                Row::Gap => Line::default(),
                Row::Item(i) => {
                    item_rows.push((lines.len(), *i));
                    let selected = win.picked && *i == win.selected && group_open.is_none();
                    window_item_line(&items[*i], inner, letter_w, selected)
                }
            });
        }
        let hint = match group_open {
            Some(_) => sub_items.get(win.sub_selected).map(|i| i.hint.clone()),
            None => items.get(win.selected).filter(|_| win.picked).map(|i| i.hint.clone()),
        };
        lines.push(Line::default());
        let mut parts = wrap_words(&hint.unwrap_or_default(), hint_w);
        parts.resize(hint_rows.max(parts.len()), String::new());
        for part in parts {
            lines.push(Line::from(Span::styled(format!(" {part}"), fg(t.text))));
        }
        let help = if group_open.is_some() { t!("window.group_help") } else { t!("window.help") };
        lines.push(Line::from(Span::styled(format!(" {}", truncate(help, inner.saturating_sub(2))), dim())));
    }
    let height = (lines.len() as u16 + 2).min(area.height);
    let rect = Rect { y: area.y + area.height.saturating_sub(height).min(2), ..centered_box(area, width, height) };
    f.render_widget(Clear, rect);
    let leader = app.keymap.first_label(Action::Palette).to_uppercase();
    let title = group_open.map_or(leader.clone(), |c| format!("{leader} {}", c.to_uppercase())) + &place;
    f.render_widget(Paragraph::new(lines).block(popup(&title, t.accent)), rect);
    hits.rect = rect;
    hits.tabs_y = rect.y + 1;
    hits.tabs = tab_columns.into_iter().map(|(a, b, tab)| (rect.x + 1 + a, rect.x + 1 + b, tab)).collect();
    hits.rows = item_rows.iter().map(|(line, i)| (rect.y + 1 + *line as u16, *i)).collect();
    // An open group's letters beside the item that opened it.
    if let (Some(g), true) = (group_open, win.tab != WinTab::Keys) {
        let items = app.group_items(g);
        let widest = items.iter().map(|i| i.label.chars().count() + i.keys.chars().count()).max().unwrap_or(0);
        let sub_w = (widest + 10).min(usize::from(area.width)) as u16;
        let sub_h = (items.len() as u16 + 2).min(area.height);
        let row = item_rows.iter().find(|(_, i)| {
            app.win_items(win.tab)
                .get(*i)
                .is_some_and(|it| it.entry == crate::app::query_screen::window::Entry::Group(g))
        });
        let y = row.map_or(rect.y + 3, |(line, _)| rect.y + 1 + *line as u16);
        let sub = Rect {
            // Over the window's right edge, as a submenu hangs off its item.
            x: rect.right().saturating_sub(6).min(area.right().saturating_sub(sub_w)),
            y: y.min(area.bottom().saturating_sub(sub_h)),
            width: sub_w,
            height: sub_h,
        };
        let sub_inner = usize::from(sub_w.saturating_sub(2));
        let sub_lines: Vec<Line> = items
            .iter()
            .enumerate()
            .map(|(i, item)| window_item_line(item, sub_inner, 2, i == win.sub_selected))
            .collect();
        f.render_widget(Clear, sub);
        let name = crate::app::query_screen::window::group_name(g);
        f.render_widget(Paragraph::new(sub_lines).block(popup(name, t.accent)), sub);
        hits.sub = sub;
        hits.sub_rows = (0..items.len())
            .map(|i| (sub.y + 1 + i as u16, i))
            .take_while(|(y, _)| *y < sub.bottom().saturating_sub(1))
            .collect();
    }
    hits
}

/// The list's title: what it lists.
fn palette_title(palette: &crate::app::query_screen::palette::Palette) -> &'static str {
    use crate::app::query_screen::palette::PaletteMode;
    match palette.mode {
        PaletteMode::Connections(_) => t!("conn_list.title"),
        PaletteMode::Tabs(_) => t!("tab_list.title"),
        PaletteMode::Databases(_) => t!("palette.databases_title"),
        PaletteMode::Projects => t!("palette.projects_title"),
        PaletteMode::Saved => t!("palette.connections_title"),
        PaletteMode::Leader { .. } | PaletteMode::Commands => t!("palette.title"),
    }
}

/// The keys under the tab list or the connections list: Ctrl+D closes the
/// one selected in either.
fn list_help(palette: &crate::app::query_screen::palette::Palette) -> String {
    if !palette.tabs_only() {
        return t!("conn_list.help").to_string();
    }
    t!("tab_list.help", close = "Ctrl+D")
}

/// What an empty list says. The connection drop-down of a project with none
/// saved: where they're made (it lists only them).
fn empty_list(app: &App, palette: &crate::app::query_screen::palette::Palette) -> String {
    match palette.mode {
        crate::app::query_screen::palette::PaletteMode::Saved if app.profiles().is_empty() => {
            match app.keymap.first_label(crate::config::keys::Action::OpenConnection) {
                "" => t!("palette.no_saved_keyless").to_string(),
                key => t!("palette.no_saved", key = key),
            }
        }
        _ => t!("palette.none").to_string(),
    }
}

/// In the list of every command, where `cmd` is in Ctrl+K's window (its
/// tab, and group there), when there's room.
fn search_place(
    app: &App,
    palette: &crate::app::query_screen::palette::Palette,
    cmd: Command,
    width: usize,
) -> Option<String> {
    if !matches!(palette.mode, crate::app::query_screen::palette::PaletteMode::Commands) || width < 64 {
        return None;
    }
    app.command_place(cmd).map(|(tab, group)| match group {
        Some(g) => format!("{} › {}", tab.title(), crate::app::query_screen::window::group_name(g)),
        None => tab.title().to_string(),
    })
}

pub(super) fn draw_palette(f: &mut Frame, app: &mut App, area: Rect) {
    let t = theme();
    app.hits.window = crate::app::WindowHits::default();
    let Some(palette) = &app.popups.palette else { return };
    if !palette.searching() {
        // Until the menu is due, only the status bar says Ctrl+K is waiting.
        if let Some(group) = palette.prefix_menu() {
            draw_group_keys(f, app, area, group);
        } else if palette.menu_shown() {
            app.hits.window = draw_window(f, app, area);
            app.hits.window_box = app.hits.window.rect;
        }
        return;
    }
    if palette.searched_in_window() {
        return draw_search_in_window(f, app, area);
    }
    let app = &*app;
    let items = app.palette_items();
    let width = if palette.anchor.is_some() { fit(52, 30, area.width) } else { fit(76, 30, area.width) };
    // The connections and tabs lists say their keys under them (Ctrl+D
    // closes).
    let help = u16::from(palette.conns_only() || palette.tabs_only()) * 2;
    let rows = (area.height.saturating_sub(6 + help) as usize).clamp(1, 14).min(items.len().max(1));
    let height = (rows as u16 + 4 + help).min(area.height.saturating_sub(2));
    let rect = match palette.anchor {
        // A drop-down: under what was clicked, kept on the screen.
        Some((x, y)) => Rect {
            x: x.min(area.right().saturating_sub(width)),
            y: y.min(area.bottom().saturating_sub(height)),
            width,
            height,
        },
        // Two rows down from the top: no taller than what's left below that.
        None => Rect { y: area.y + 2, ..centered_box(area, width, height) },
    };
    f.render_widget(Clear, rect);
    let block = popup(palette_title(palette), t.accent);
    let inner = block.inner(rect);
    f.render_widget(block, rect);
    let [search, list, keys] = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(2), Constraint::Min(0), Constraint::Length(help)])
        .areas(inner);
    if help > 0 {
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(format!(" {}", list_help(palette)), dim()))),
            Rect { y: keys.y + 1, height: 1, ..keys },
        );
    }
    f.render_widget(
        Paragraph::new(Line::from(
            [vec![Span::styled(" › ", bold(t.accent))], input_spans(&palette.query, fg(t.text_bright))].concat(),
        )),
        search,
    );
    let lines = palette_lines(app, palette, &items, rows, list.width as usize);
    f.render_widget(Paragraph::new(lines), list);
}

/// The search opened from Ctrl+K's window, in it: its box where it was,
/// its tabs on top, the filter under them, then every command matching.
fn draw_search_in_window(f: &mut Frame, app: &App, area: Rect) {
    let t = theme();
    let Some(palette) = &app.popups.palette else { return };
    let items = app.palette_items();
    let shown = app.hits.window_box;
    let width = if shown.width > 0 { shown.width.min(area.width) } else { window_width(app, palette.win.tab, area) };
    // As tall as the window was, so it doesn't jump; at least room for a few.
    let height = if shown.height > 0 { shown.height.max(10) } else { 20 }.min(area.height);
    let rect = Rect { y: area.y + area.height.saturating_sub(height).min(2), ..centered_box(area, width, height) };
    f.render_widget(Clear, rect);
    let leader = app.keymap.first_label(crate::config::keys::Action::Palette).to_uppercase();
    let block = popup(&leader, t.accent);
    let inner = block.inner(rect);
    f.render_widget(block, rect);
    let [tabs, search, list, help] = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(2), Constraint::Length(2), Constraint::Min(0), Constraint::Length(2)])
        .areas(inner);
    f.render_widget(Paragraph::new(window_tab_row(palette.win.tab, usize::from(inner.width)).0), tabs);
    let room = usize::from(search.width).saturating_sub(4);
    f.render_widget(
        Paragraph::new(Line::from(
            [vec![Span::styled(" / ", bold(t.accent))], input_window(&palette.query, room, fg(t.text_bright))].concat(),
        )),
        search,
    );
    let lines = palette_lines(app, palette, &items, usize::from(list.height).max(1), list.width as usize);
    f.render_widget(Paragraph::new(lines), list);
    let said = truncate(t!("window.search_help"), usize::from(help.width).saturating_sub(2));
    f.render_widget(Paragraph::new(Span::styled(format!(" {said}"), dim())), Rect { y: help.y + 1, height: 1, ..help });
}

/// The search's rows: `rows` of `items` around the selected one, in `w`
/// columns; what an empty list says when there are none.
fn palette_lines(
    app: &App,
    palette: &crate::app::query_screen::palette::Palette,
    items: &[Command],
    rows: usize,
    w: usize,
) -> Vec<Line<'static>> {
    let t = theme();
    let first = palette.selected.saturating_sub(rows.saturating_sub(1));
    // The tabs and the connections as a table: each entry's parts (split
    // at `  · `) in columns as wide as their widest.
    let texts: Vec<String> = items.iter().map(|c| c.text(app)).collect();
    let texts = if palette.tabs_only() || palette.conns_only() { as_columns(&texts) } else { texts };
    // The keys in a column, after the places.
    let keys_w = items.iter().skip(first).take(rows).map(|c| c.keys(app).chars().count()).max().unwrap_or(0);
    let lines: Vec<Line> = items
        .iter()
        .enumerate()
        .skip(first)
        .take(rows)
        .map(|(i, cmd)| {
            let keys = match search_place(app, palette, *cmd, w) {
                Some(place) => format!("{place}  {:>width$}", cmd.keys(app), width = keys_w),
                None => cmd.keys(app),
            };
            let name = truncate(&texts[i], w.saturating_sub(keys.chars().count() + 4));
            let pad = w.saturating_sub(name.chars().count() + keys.chars().count() + 2);
            let style = if i == palette.selected { bold(t.text_bright).bg(t.active) } else { fg(t.text) };
            let mut spans = Vec::new();
            let edited = if palette.tabs_only() {
                match *cmd {
                    Command::SwitchTab(tab) if app.tabs[tab].saved_id.is_some() && app.tab_dirty(tab) => {
                        Some(t!("tab_list.edited").to_string())
                    }
                    _ => None,
                }
            } else {
                None
            };
            if let Some(label) = edited.as_deref().and_then(|label| name.find(label).map(|at| (at, label))) {
                let (at, label) = label;
                spans.push(Span::styled(format!(" {}", &name[..at]), style));
                let amber = if i == palette.selected { fg(t.warn).bg(t.active) } else { fg(t.warn) };
                spans.push(Span::styled(label.to_string(), amber));
                spans.push(Span::styled(format!("{}{}", &name[at + label.len()..], " ".repeat(pad)), style));
            } else {
                // Run lately (the history of commands, newest first): marked.
                let lately = matches!(palette.mode, crate::app::query_screen::palette::PaletteMode::Commands)
                    && app.ran_lately(*cmd);
                let mark = if i == palette.selected { muted().bg(t.active) } else { dim() };
                spans.push(Span::styled(if lately { "↺" } else { " " }, if lately { mark } else { style }));
                spans.push(Span::styled(format!("{name}{}", " ".repeat(pad)), style));
            }
            spans.push(Span::styled(
                format!("{keys} "),
                if i == palette.selected { muted().bg(t.active) } else { dim() },
            ));
            Line::from(spans)
        })
        .collect();
    if lines.is_empty() {
        let none = empty_list(app, palette);
        vec![Line::from(Span::styled(format!(" {none}"), dim()))]
    } else {
        lines
    }
}

/// Entries made of parts joined by `  · ` (a tab: its name, connection and
/// state), as rows of a table: each column padded to its widest.
fn as_columns(texts: &[String]) -> Vec<String> {
    let rows: Vec<Vec<&str>> = texts.iter().map(|t| t.split("  · ").collect()).collect();
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let widths: Vec<usize> = (0..columns)
        .map(|c| rows.iter().filter_map(|r| r.get(c)).map(|p| p.chars().count()).max().unwrap_or(0))
        .collect();
    rows.iter()
        .map(|parts| {
            let last = parts.len().saturating_sub(1);
            let cells = parts
                .iter()
                .enumerate()
                .map(|(c, p)| if c == last { (*p).to_string() } else { format!("{p:<w$}", w = widths[c]) });
            cells.collect::<Vec<_>>().join("   ")
        })
        .collect()
}

/// One line of a prefix menu: its heading, then each key with its few
/// words and whether it can run here.
type PrefixRow = (String, Vec<(char, String, bool)>);

/// A prefix menu: the keys that can come after a prefix (Ctrl+W, a Ctrl+K
/// group), each as a key cap with its few words, by row, in a small box
/// above the status bar; the panes stay in sight.
fn draw_prefix_menu(f: &mut Frame, area: Rect, title: &str, rows: &[PrefixRow], help: &str) {
    let t = theme();
    let inner = usize::from(area.width.saturating_sub(2)).min(72);
    let title_w = rows.iter().map(|(heading, _)| heading.chars().count()).max().unwrap_or(0);
    let mut lines = Vec::new();
    for (heading, keys) in rows.iter().filter(|(_, keys)| !keys.is_empty()) {
        let mut spans = vec![Span::styled(format!(" {heading:<title_w$}  "), dim())];
        let mut used = title_w + 3;
        for (c, brief, dimmed) in keys {
            let wide = brief.chars().count() + 6;
            if used + wide > inner && used > title_w + 3 {
                lines.push(Line::from(std::mem::take(&mut spans)));
                spans.push(Span::raw(" ".repeat(title_w + 3)));
                used = title_w + 3;
            }
            let (key_style, what_style) =
                if *dimmed { (dim(), dim()) } else { (bold(t.on_accent).bg(t.accent), fg(t.text)) };
            spans.push(Span::styled(format!(" {c} "), key_style));
            spans.push(Span::styled(format!(" {brief}  "), what_style));
            used += wide;
        }
        lines.push(Line::from(spans));
    }
    lines.push(Line::from(Span::styled(format!(" {help}"), dim())));
    let width = lines.iter().map(Line::width).max().unwrap_or(0).saturating_add(3).min(usize::from(area.width)) as u16;
    let height = (lines.len() as u16 + 2).min(area.height);
    // Above the status bar, in the middle.
    let rect = Rect {
        x: area.x + area.width.saturating_sub(width) / 2,
        y: area.bottom().saturating_sub(height + 1).max(area.y),
        width,
        height,
    };
    f.render_widget(Clear, rect);
    f.render_widget(Paragraph::new(lines).block(popup(title, t.accent)), rect);
}

/// Ctrl+W's prefix menu while its next key is awaited: by what the keys
/// do (moving, sizing, the rest).
pub(super) fn draw_window_keys(f: &mut Frame, app: &App, area: Rect) {
    use crate::config::keys::Action;
    if !app.panes.window_prefix {
        return;
    }
    let keys = app.keymap.window_keys();
    let moves = |a: Action| {
        matches!(
            a,
            Action::PaneNext
                | Action::PanePrev
                | Action::PaneLeft
                | Action::PaneDown
                | Action::PaneUp
                | Action::PaneRight
                | Action::PaneLast
        )
    };
    let sizes = |a: Action| {
        matches!(
            a,
            Action::PaneTaller | Action::PaneShorter | Action::PaneWider | Action::PaneNarrower | Action::PaneReset
        )
    };
    let row = |heading: &str, keep: &dyn Fn(Action) -> bool| -> PrefixRow {
        let keys = keys.iter().filter(|(_, a)| keep(*a)).map(|(c, a)| (*c, a.brief().to_string(), false)).collect();
        (heading.to_string(), keys)
    };
    let rows = [
        row(t!("window_keys.move"), &moves),
        row(t!("window_keys.size"), &sizes),
        row(t!("window_keys.other"), &|a| !moves(a) && !sizes(a)),
    ];
    let title = app.keymap.first_label(Action::Window).to_uppercase();
    draw_prefix_menu(f, area, &title, &rows, t!("window_keys.help"));
}

/// A Ctrl+K group's prefix menu: its letters (those that can't run here
/// dimmed), under the group's name.
fn draw_group_keys(f: &mut Frame, app: &App, area: Rect, group: char) {
    use crate::config::keys::Action;
    let keys: Vec<(char, String, bool)> = app
        .keymap
        .leader_keys()
        .into_iter()
        .filter(|(letters, _)| letters.len() == 2 && letters[0] == group)
        .map(|(letters, a)| {
            let no = matches!(app.can(Command::Action(a)), crate::app::commands::Can::No { .. });
            (letters[1], a.brief().to_string(), no)
        })
        .collect();
    let rows = [(leader_group_name(group).to_string(), keys)];
    let title = format!("{} {}", app.keymap.first_label(Action::Palette), group).to_uppercase();
    let help = t!("menu.prefix_help");
    draw_prefix_menu(f, area, &title, &rows, help);
}

#[cfg(test)]
mod tests {
    #[test]
    fn tabs_line_up_as_a_table() {
        let texts = ["orders  · shop  · running 0:03".to_string(), "a  · warehouse".to_string()];
        assert_eq!(super::as_columns(&texts), ["orders   shop        running 0:03", "a        warehouse"]);
    }
}
