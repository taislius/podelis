//! The bars around the screens: the top bar (the badge, the connection,
//! its state) and the status bar (messages, the AI, the keys to press).

use super::splash::brand;
use super::*;
use crate::app::ConnState;
use crate::app::commands::{Command, Here, pane_key};
use crate::config::keys::Action;
use crate::config::settings::Hints;

/// A connection's name, or for an unsaved one its file or host/database.
pub(super) fn draw_app_bar(f: &mut Frame, app: &mut App, area: Rect) {
    let t = theme();
    f.render_widget(Block::default().style(Style::default().bg(t.panel)), area);

    // Identity and breadcrumb on the left.
    let mut left = brand();
    left.push(Span::styled("  │  ", fg(t.line)));
    let project = app.project().map(|p| p.name.clone());
    let crumbs: Vec<String> = match app.screen {
        Screen::Projects => vec![t!("bar.projects_and_connections").into()],
        Screen::Connections => vec![project.clone().unwrap_or_default(), t!("hint.connections").into()],
        Screen::Connect => vec![
            project.clone().unwrap_or_default(),
            if app.connection.form.original_name.is_some() {
                app.connection.form.name.clone()
            } else {
                t!("bar.new_connection").into()
            },
        ],
        // The status bar shows the connection.
        Screen::Query => vec![project.clone().unwrap_or_default()],
    };
    // No project (a connection opened from the command line): no crumb.
    let crumbs: Vec<String> = crumbs.into_iter().filter(|c| !c.is_empty()).collect();
    let last = crumbs.len().saturating_sub(1);
    app.hits.project = Rect::default();
    // The first crumb is the project (except on the project list itself).
    let named_project = project.is_some() && !matches!(app.screen, Screen::Projects);
    for (i, crumb) in crumbs.into_iter().enumerate() {
        if i > 0 {
            left.push(Span::styled(" / ", dim()));
        } else if named_project {
            left.push(Span::styled(format!("{}: ", t!("bar.project")), muted()));
        }
        // The project is a switch: clicking it shows the projects (on a
        // shade of its own, as a button).
        if named_project && i == 0 {
            let x = area.x + Line::from(left.clone()).width() as u16;
            let label = format!(" {crumb} ");
            app.hits.project = clickable(area, x, &label);
            left.push(Span::styled(label, muted().bg(t.inset)));
            continue;
        }
        left.push(if i == last { Span::styled(crumb, bold(t.text)) } else { Span::styled(crumb, muted()) });
    }
    // On the tabs, the tab's connection beside the project: a button too,
    // its list of connections.
    app.hits.conn_menu = Rect::default();
    if app.screen == Screen::Query && named_project {
        let name = if app.tabs[app.active_tab].conn.is_some() {
            app.connection.form.label()
        } else {
            t!("bar.no_connection").to_string()
        };
        left.push(Span::styled(format!(" · {}: ", t!("bar.connection")), muted()));
        let x = area.x + Line::from(left.clone()).width() as u16;
        let label = format!(" {name} ");
        app.hits.conn_menu = clickable(area, x, &label);
        left.push(Span::styled(label, muted().bg(t.inset)));
    }

    // Connecting from the form; on the query screen the status bar has
    // the connection.
    let right = if app.connection.form.connecting && !matches!(app.screen, Screen::Query) {
        vec![Span::styled(format!(" ◌ {} ", t!("bar.connecting")), bold(t.warn).bg(t.active)), Span::raw(" ")]
    } else {
        Vec::new()
    };
    let right_width = Line::from(right.clone()).width() as u16;
    let [l, r] = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Min(0), Constraint::Length(right_width.min(area.width))])
        .areas(area);
    f.render_widget(Paragraph::new(Line::from(left)), l);
    f.render_widget(Paragraph::new(Line::from(right)).alignment(Alignment::Right), r);
}

/// Where `label`, drawn at `x` in `bar`, can be clicked: as wide as it is
/// on the screen (wide characters count twice), and no further than the bar.
fn clickable(bar: Rect, x: u16, label: &str) -> Rect {
    let width = u16::try_from(Span::raw(label).width()).unwrap_or(u16::MAX).min(bar.right().saturating_sub(x));
    Rect { x, width, ..bar }
}

/// Where the connection goes: `user@host:port` (and the SSH host), or the
/// SQLite file.
fn endpoint(form: &crate::app::ConnectForm) -> String {
    if form.engine.is_file_based() {
        return home_short(&form.host);
    }
    let user = if form.user.is_empty() { String::new() } else { format!("{}@", form.user) };
    let via = if form.ssh.trim().is_empty() { String::new() } else { format!(" via {}", form.ssh.trim()) };
    format!("{user}{}:{}{via}", form.host, form.port)
}

/// `path` with the home folder written `~`.
fn home_short(path: &str) -> String {
    match std::env::var("HOME").ok().filter(|h| h.len() > 1).and_then(|h| path.strip_prefix(&h).map(str::to_string)) {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("~{rest}"),
        _ => path.to_string(),
    }
}

/// The status bar's connection: state, name, where it goes, the server,
/// latency and mode. All of it, once, in one place.
fn connection_status(app: &App, room: usize) -> Vec<Span<'static>> {
    let t = theme();
    if !app.connected() {
        // Its connection couldn't be reopened: said in words, in the
        // error's colour, until it opens.
        if let Some((name, _)) = app.tab_connection_failure() {
            return vec![Span::styled(format!("× {}  ", t!("bar.not_reconnected", name = name)), bold(t.error))];
        }
        return if app.reconnecting().is_empty() {
            let key = app.keymap.short_label(Action::OpenConnection);
            vec![
                Span::styled(format!("○ {}", t!("bar.not_connected")), muted()),
                Span::styled(format!(" · {key} {}  ", t!("hint.connect")), dim()),
            ]
        } else {
            vec![Span::styled(format!("◌ {}  ", t!("bar.reconnecting")), bold(t.warn))]
        };
    }
    // Where it stands, in words where it isn't simply working: a dot's
    // colour alone doesn't say what's wrong.
    let state = &app.connection.state;
    let (dot, name_style) = match state {
        ConnState::Lost { .. } => (fg(t.error), bold(t.error)),
        ConnState::Degraded { .. } => (fg(t.warn), bold(t.warn)),
        ConnState::Ready { verified: false } => (fg(t.warn), bold(t.ok)),
        _ => (fg(t.ok), bold(t.ok)),
    };
    let indicator = match state {
        ConnState::Lost { .. } => "× ",
        ConnState::Ready { verified: false } => "◌ ",
        _ if app.settings.keepalive > 0 => "♥ ",
        _ => "● ",
    };
    let mut spans = vec![Span::styled(indicator, dot), Span::styled(app.connection.form.short_name(), name_style)];
    match state {
        ConnState::Lost { .. } => {
            spans.push(Span::styled(format!(" · {}", t!("bar.connection_lost")), bold(t.error)));
            // When it's tried again (each wait longer, up to a minute), as
            // its supervisor said; paused after a few tries, until `r`.
            let health = app.connection.health.as_ref();
            let paused = health.is_some_and(|h| matches!(h.state, crate::db::HealthState::Paused(_)));
            let next = match health.and_then(|h| h.next_check) {
                _ if paused => app.paused_said(),
                Some(at) => match at.saturating_duration_since(std::time::Instant::now()).as_secs() {
                    0 => t!("bar.checking").to_string(),
                    s => t!("bar.next_check", s = s),
                },
                None => t!("bar.checking").to_string(),
            };
            spans.push(Span::styled(format!(" · {next}"), muted()));
            // Its key, from anywhere, where there's room (the paused words
            // say it already; a message beside it comes first).
            let used: usize = spans.iter().map(|s| s.content.chars().count()).sum();
            if !paused && room >= used + 60 {
                let key = app.keymap.short_label(Action::CheckConnection);
                spans.push(Span::styled(format!(" · {key} {}", t!("bar.reconnect_now")), dim()));
            }
        }
        ConnState::Degraded { .. } => spans.push(Span::styled(format!(" · {}", t!("bar.no_tables")), bold(t.warn))),
        ConnState::Ready { verified: false } => spans.push(Span::styled(format!(" · {}", t!("bar.checking")), muted())),
        _ => {}
    }
    match app.connection.mode {
        ConnectionMode::Production => spans.extend([Span::raw(" "), badge(t!("bar.production"), t.on_accent, t.error)]),
        ConnectionMode::ReadOnly => spans.extend([Span::raw(" "), badge(t!("bar.read_only"), t.on_accent, t.ok)]),
        ConnectionMode::Normal => {}
    }
    let engine = app.connection.form.engine.label();
    let version = app.connection.database.as_ref().map(|d| d.version().to_string()).unwrap_or_default();
    let mut rest = format!(" · {engine} {version}");
    if let Some(latency) = app.connection.latency {
        rest = format!("{} · {} ms", rest.trim_end(), latency.as_millis());
    }
    // Long paths and hosts give way to the messages in the middle: a
    // file's path from its end (the file's name stays), a host from its.
    let used: usize = spans.iter().map(Span::width).sum();
    let room = room.saturating_sub(used + 4);
    let at = endpoint(&app.connection.form);
    let details = if app.connection.form.engine.is_file_based() {
        // The engine beside it, whole, while the path keeps 12 of its own;
        // past that both cut (the path to 12, the engine after it), then
        // the path alone where even that leaves the engine no room.
        let rest = rest.trim_end();
        let rest_w = cells(rest);
        if room >= rest_w + 12 {
            format!("{}{rest}", truncate_start_cols(&at, room - rest_w))
        } else {
            let path = truncate_start_cols(&at, room.min(12));
            let left = room.saturating_sub(cells(&path));
            if left >= 6 { format!("{path}{}", truncate_cols(rest, left)) } else { truncate_start_cols(&at, room) }
        }
    } else {
        truncate_cols(&format!("{at}{}", rest.trim_end()), room)
    };
    spans.push(Span::styled(format!("  {details}  "), muted()));
    spans
}

/// Vim's mode, the connection, then a status message or key hints, then
/// metrics.
pub(super) fn draw_status_bar(f: &mut Frame, app: &mut App, area: Rect) {
    let t = theme();
    f.render_widget(Block::default().style(Style::default().bg(t.inset)), area);

    // The focused pane's border shows where you are; only vim's mode needs
    // saying.
    let vim = matches!(app.screen, Screen::Query) && app.focus == Focus::Editor;
    let mut left = match app.vim_mode().filter(|_| vim) {
        Some(mode) => vec![Span::styled(format!(" {} ", mode.label()), bold(t.on_accent).bg(t.accent)), Span::raw(" ")],
        None => Vec::new(),
    };
    left.push(Span::raw(" "));
    let mode_w = Line::from(left.clone()).width() as u16;
    let mut connection_w = 0;
    let in_results = app.notes.status_in_results && app.hits.results.width > 0;
    let quiet = app.notes.status.is_empty() || in_results;
    app.hits.tx_mode = Rect::default();
    if matches!(app.screen, Screen::Query) {
        // Leave the middle for messages: up to half the bar for the
        // connection, down to a third while a long message needs the room.
        // The session's transaction, after the connection it's of: seen
        // whatever pane is shown or zoomed. An open or failed one always;
        // the idle mode where it fits: from 80 columns (F1 keeps its
        // place), and beside a message only if both are whole. Labelled
        // from 100 while nothing's said.
        let width = area.width as usize;
        let (mut tx, mut idle) = tx_status(app, quiet && width >= 100);
        if idle {
            let mode_w = Line::from(tx.clone()).width();
            let fits = if quiet {
                // Beside the connection (at most half the bar), AI's state
                // and F1, all whole.
                let connection = Line::from(connection_status(app, width / 2)).width();
                let ai = Line::from(ai_status(app)).width();
                let f1: usize = chip("F1", t!("hint.all_keys"), false).iter().map(Span::width).sum();
                width >= 80 && connection + mode_w + ai + f1 <= width
            } else {
                let whole = Line::from(connection_status(app, width)).width() + mode_w;
                whole + app.notes.status.chars().count() + 4 <= width
            };
            if !fits {
                (tx, idle) = (Vec::new(), false);
            }
        }
        let tx_w = Line::from(tx.clone()).width() as u16;
        let message = app.notes.status.chars().count() + 6 + usize::from(tx_w);
        let room = width.saturating_sub(message).clamp(width / 3, width / 2).max(24);
        left.extend(connection_status(app, room));
        connection_w = Line::from(left.clone()).width() as u16 - mode_w;
        let x = area.x + mode_w + connection_w;
        if idle && x + tx_w <= area.right() {
            // A click on the mode: the picker (its key is with the hints).
            app.hits.tx_mode = Rect { x, y: area.y, width: tx_w, height: 1 };
        }
        left.extend(tx);
    }

    // Rows and timing are in the results pane. What agents did that's worth
    // a look since the agent window was last open (a click opens it).
    let mut right: Vec<Span> = Vec::new();
    if let Some(note) = app.agent_note().filter(|_| matches!(app.screen, Screen::Query)) {
        right.push(Span::styled(format!(" {note} "), bold(t.warn)));
    }
    // While no message needs the room: whether AI is on, beside the
    // connection's badges (READ-ONLY…). Not Ctrl+K: the one key to learn,
    // it needs no reminder.
    if matches!(app.screen, Screen::Query) && quiet {
        left.extend(ai_status(app));
    }

    let left_w = Line::from(left.clone()).width() as u16;
    let right_w = Line::from(right.clone()).width() as u16;
    let [l, mid, r] = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(left_w.min(area.width)),
            Constraint::Min(0),
            Constraint::Length(right_w.min(area.width)),
        ])
        .areas(area);
    f.render_widget(Paragraph::new(Line::from(left)), l);
    f.render_widget(Paragraph::new(Line::from(right)).alignment(Alignment::Right), r);
    // Clicking the connection opens the connection info.
    app.hits.connection = Rect { x: l.x + mode_w, width: connection_w.min(l.width.saturating_sub(mode_w)), ..l };
    app.hits.agent_note = if right_w > 0 { r } else { Rect::default() };

    // A message takes the middle; otherwise key hints, at the right. A
    // run's outcome is in the results pane, unless that's hidden
    // (another pane zoomed).
    app.hits.footer_hints.clear();
    app.hits.footer_more = Rect::default();
    app.hits.footer_hidden.clear();
    let middle = if quiet {
        // Right-aligned: placed from where they start, to click.
        let hints = key_hints(app, mid.width);
        let used = Line::from(hints.spans.clone()).width() as u16;
        let x0 = mid.right().saturating_sub(used);
        let at = |(from, to): (u16, u16)| Rect { x: x0 + from, y: mid.y, width: to - from, height: 1 };
        app.hits.footer_hints = hints.places.iter().map(|&(from, to, c)| (at((from, to)), c)).collect();
        if let Some(place) = hints.more {
            app.hits.footer_more = at(place);
            app.hits.footer_hidden = hints.hidden;
        }
        Line::from(hints.spans).alignment(Alignment::Right)
    } else {
        Line::from(Span::styled(
            truncate(&one_line(&app.notes.status), mid.width as usize),
            if app.notes.status_is_error { bold(t.error) } else { fg(t.text) },
        ))
    };
    f.render_widget(Paragraph::new(middle), mid);
}

/// The transaction after the connection: the mode while none is open (in
/// orange when not the usual auto-commit; the picker's key, `Ctrl+K x`, is
/// with the key hints); an open or failed one in full, with what to do.
/// Nothing on a read-only connection: its badge says so. And whether it's
/// the mode, to click. `labelled`:
/// "Transaction:" before the mode, where there's room (in Lithuanian the
/// mode agrees with it).
fn tx_status(app: &App, labelled: bool) -> (Vec<Span<'static>>, bool) {
    let t = theme();
    if !app.connected() {
        return (Vec::new(), false);
    }
    let key = |a: Action| app.keymap.short_label(a);
    let spans = match app.connection.txn {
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
        TxnState::Idle if app.connection.mode == ConnectionMode::ReadOnly => return (Vec::new(), false),
        // Only the current one: the picker (a click, or its key) lists and
        // explains them all. Auto-commit is the usual, said plainly; the
        // others in orange, to be noticed.
        TxnState::Idle => {
            let mode = app.connection.tx_mode;
            let style = if mode == TxMode::AutoCommit { fg(t.text) } else { bold(t.warn) };
            let mut spans = Vec::new();
            if labelled {
                spans.push(Span::styled(format!("{} ", t!("tx.label")), muted()));
            }
            spans.push(Span::styled(mode.short().to_string(), style));
            spans.push(Span::raw("  "));
            return (spans, true);
        }
    };
    (spans.into_iter().chain([Span::raw("  ")]).collect(), false)
}

/// Whether AI is on, and with which model (`Ctrl+K q` asks it).
fn ai_status(app: &App) -> Vec<Span<'static>> {
    match app.ai_state() {
        crate::app::AiState::Off => vec![Span::styled(format!(" {} ", t!("bar.ai_off")), dim())],
        crate::app::AiState::On { model, asks_to_share } => {
            let mut spans =
                vec![Span::styled(format!(" {} ", t!("bar.ai")), muted()), Span::styled(model, fg(theme().text))];
            if asks_to_share {
                spans.push(Span::styled(format!(" · {}", t!("bar.ai_asks_to_share")), muted()));
            }
            spans.push(Span::raw(" "));
            spans
        }
    }
}

/// Two keys for back and forward, together: `Alt+↑↓` for `Alt+Up` and
/// `Alt+Down`, else both as they are.
fn pair_label(back: &str, forward: &str) -> String {
    match (back.strip_suffix("Up"), forward.strip_suffix("Down")) {
        (Some(a), Some(b)) if a == b => format!("{a}↑↓"),
        _ => format!("{back} {forward}"),
    }
}

fn owned<'a>(hints: &[(&str, &'a str)]) -> Vec<(String, &'a str)> {
    hints.iter().map(|(k, l)| ((*k).to_string(), *l)).collect()
}

/// The projects and connections screens' hints, their keys from the
/// screens' tables.
fn manager_hints(screen: Screen) -> Vec<(String, &'static str)> {
    match screen {
        Screen::Projects => {
            use crate::app::manager_keys::{PROJECTS_KEYS as K, ProjectsKey as P, first_key};
            vec![
                (first_key(K, P::Open), t!("hint.open")),
                (first_key(K, P::New), t!("hint.new")),
                (first_key(K, P::Rename), t!("hint.rename")),
                (first_key(K, P::Delete), t!("hint.delete")),
                (first_key(K, P::NextPane), t!("hint.connections")),
                (first_key(K, P::Back), t!("hint.back")),
                ("F1".to_string(), t!("hint.keys")),
            ]
        }
        Screen::Connections => {
            use crate::app::manager_keys::{CONNECTIONS_KEYS as K, ConnectionsKey as C, first_key};
            vec![
                (first_key(K, C::Connect), t!("hint.connect")),
                (first_key(K, C::NewTab), t!("hint.new_tab")),
                (first_key(K, C::Edit), t!("hint.edit")),
                (first_key(K, C::New), t!("hint.new")),
                (first_key(K, C::Move), t!("hint.move")),
                (first_key(K, C::Delete), t!("hint.delete")),
                (first_key(K, C::Containers), t!("hint.containers")),
                (first_key(K, C::Projects), t!("hint.projects")),
                (first_key(K, C::Back), t!("hint.back")),
            ]
        }
        _ => Vec::new(),
    }
}

/// As many key hints as fit in `width` cells, most important first.
/// A hint as said: its key, what it does, and the command it runs.
type Said = (String, &'static str, Option<Command>);

/// A key hint on the bar: its chip, and on the query screen the command it
/// stands for (a click runs it).
type Hint = (Vec<Span<'static>>, Option<Command>);

/// The key hints that fit `width`: their spans, where each one that runs a
/// command is (from the start of the spans), and, when some don't fit, the
/// `⋯ +N` chip's place and the commands it lists (a click shows them).
pub(super) struct KeyHints {
    pub spans: Vec<Span<'static>>,
    pub places: Vec<(u16, u16, Command)>,
    pub more: Option<(u16, u16)>,
    pub hidden: Vec<Command>,
}

fn key_hints(app: &App, width: u16) -> KeyHints {
    let keys = &app.keymap;
    let query = matches!(app.screen, Screen::Query);
    // In the editor its own bar shows the run keys (F5, F6, F7) when they
    // fit there: not again here.
    let on_editor =
        |a: Action| query && app.focus == Focus::Editor && app.hits.run_buttons.iter().any(|(_, _, b)| *b == a);
    let action = |a: Action, label: &'static str| (keys.short_label(a), label, Some(Command::Action(a)));
    // Tab to the next pane, as Ctrl+K, is the key to learn: never said.
    let editor_hints: Vec<(Option<Action>, Said)> = vec![
        (Some(Action::RunStatement), action(Action::RunStatement, t!("hint.statement"))),
        (None, action(Action::NewTab, t!("hint.new_tab"))),
        (None, action(Action::SaveTab, t!("hint.save"))),
        (None, action(Action::Library, t!("hint.library"))),
        (
            None,
            (
                pair_label(&keys.short_label(Action::HistoryPrev), &keys.short_label(Action::HistoryNext)),
                t!("hint.history"),
                Some(Command::Action(Action::HistoryPrev)),
            ),
        ),
        (Some(Action::Explain), action(Action::Explain, t!("hint.explain"))),
    ];
    let plain = |hints: Vec<(String, &'static str)>| hints.into_iter().map(|(k, l)| (k, l, None)).collect();
    let hints: Vec<Said> = match app.screen {
        Screen::Projects | Screen::Connections => plain(manager_hints(app.screen)),
        Screen::Connect => plain(owned(&[
            ("↵", t!("hint.connect")),
            (&crate::app::key_table::ctrl_label(crate::app::SAVE_KEY), t!("hint.save")),
            (&crate::app::key_table::ctrl_label(crate::app::TEST_KEY), t!("hint.test")),
            ("↑↓", t!("hint.field")),
            ("←→", t!("hint.option")),
            ("Tab", t!("hint.next_pane")),
        ])),
        Screen::Query => match app.focus {
            Focus::Results => {
                let key = |c, label| (pane_key(Here::Rows, c), label, Some(c));
                vec![
                    key(Command::FullValue, t!("hint.view")),
                    key(Command::Sort, t!("hint.sort")),
                    key(Command::FilterRows, t!("hint.filter")),
                    key(Command::EditCell, t!("hint.edit")),
                    key(Command::ExportMenu, t!("hint.export")),
                    ("[ ]".to_string(), t!("hint.tabs"), None),
                ]
            }
            Focus::Schema => {
                let key = |c, label| (pane_key(Here::Navigator, c), label, Some(c));
                vec![
                    key(Command::Expand, t!("hint.expand")),
                    key(Command::SelectFrom, t!("hint.select")),
                    key(Command::Definition, t!("hint.definition")),
                    key(Command::FilterNames, t!("hint.filter")),
                    key(Command::OrderNames, t!("hint.order")),
                    key(Command::RefreshSchema, t!("hint.refresh")),
                ]
            }
            Focus::Editor => {
                editor_hints.into_iter().filter(|(a, _)| !a.is_some_and(on_editor)).map(|(_, hint)| hint).collect()
            }
        },
    };
    // Commands only on the query screen (the others' keys are their own).
    let command = |c: Option<Command>| c.filter(|_| query);
    let mut chips: Vec<Hint> = Vec::new();
    // The way back out of a zoom first: on a narrow bar it mustn't be cut.
    if query && app.panes.zoomed {
        let back = if app.focus == Focus::Editor { keys.short_label(Action::Zoom) } else { "z".to_string() };
        chips.push((chip(&back, t!("hint.unzoom"), true), Some(Command::Action(Action::Zoom))));
    }
    if app.settings.hints == Hints::Full {
        // Run works only from the editor: its key, there, when its bar
        // doesn't already show it.
        if query && app.focus == Focus::Editor && !on_editor(Action::Run) {
            chips
                .push((chip(&keys.short_label(Action::Run), t!("hint.run"), true), Some(Command::Action(Action::Run))));
        }
        chips.extend(hints.iter().map(|(key, label, c)| (chip(key, label, false), command(*c))));
    } else {
        // The main key of the screen (the editor shows the run keys), then
        // where the rest are.
        if !query {
            chips.extend(hints.iter().take(1).map(|(key, label, c)| (chip(key, label, false), command(*c))));
        }
        // Every key: one key shown in every pane, F1, which is never typed.
        // Full hints don't: Ctrl+K, the key to learn, isn't said either.
        chips.push((chip("F1", t!("hint.all_keys"), false), command(Some(Command::Help))));
    }
    // The transaction modes' picker, while one can be picked, before F1;
    // the first to go where the bar's short.
    let pickable = query
        && app.connected()
        && app.connection.txn == TxnState::Idle
        && app.connection.mode != ConnectionMode::ReadOnly;
    if pickable {
        let tx = chip(&keys.short_label(Action::TxMode), t!("hint.transaction"), false);
        let all: usize = chips.iter().flat_map(|(c, _)| c).map(Span::width).sum();
        if all + tx.iter().map(Span::width).sum::<usize>() <= width as usize {
            let at = chips.len().saturating_sub(1);
            chips.insert(at, (tx, Some(Command::Action(Action::TxMode))));
        }
    }
    let pinned = usize::from(query && app.panes.zoomed);
    fit_hints(chips, width as usize, pinned)
}

/// As many hints as fit, in order; when some don't, the last ones give
/// way to `⋯ +N`, which lists those that run a command (on the query
/// screen; elsewhere they're only cut).
fn fit_hints(chips: Vec<Hint>, width: usize, pinned: usize) -> KeyHints {
    let back = Command::Action(Action::HistoryPrev);
    let forward = Command::Action(Action::HistoryNext);
    let w = |c: &Hint| c.0.iter().map(Span::width).sum::<usize>();
    let more_w = |n: usize| more_chip(n).iter().map(Span::width).sum::<usize>();
    // How many hints are kept: the most whose widths, with the `⋯ +N` of
    // the commands cut after them (if any), fit. The history's chip is two
    // commands.
    let listed = |from: usize| {
        chips[from..].iter().map(|c| if c.1 == Some(back) { 2 } else { usize::from(c.1.is_some()) }).sum()
    };
    let used = |k: usize| chips[..k].iter().map(w).sum::<usize>();
    let fits = |k: usize| {
        let rest = listed(k);
        used(k) + if rest > 0 { more_w(rest) } else { 0 } <= width
    };
    // The first `pinned` (the way back out of a zoom) stay before `⋯` does.
    let pinned = pinned.min(chips.len());
    let (kept, more) = match (pinned..=chips.len()).rev().find(|&k| fits(k)) {
        Some(k) => (k, Some(listed(k)).filter(|&n| n > 0)),
        None if used(pinned) <= width => (pinned, None),
        None => (0, None),
    };
    let mut out = KeyHints { spans: Vec::new(), places: Vec::new(), more: None, hidden: Vec::new() };
    let mut x = 0u16;
    for (i, (spans, command)) in chips.into_iter().enumerate() {
        let cw = spans.iter().map(Span::width).sum::<usize>() as u16;
        if i < kept {
            // The history's pair of keys: a click on its second key goes
            // forward; elsewhere on it (the word too), back.
            if command == Some(back) {
                let key_w = spans.first().map_or(0, |key| key.width() as u16);
                let split = spans.first().map_or(0, |key| forward_at(&key.content)).min(key_w);
                out.places.push((x + split, x + key_w, forward));
                out.places.push((x, x + cw, back));
            } else if let Some(c) = command {
                out.places.push((x, x + cw, c));
            }
            out.spans.extend(spans);
            x += cw;
        } else if let Some(c) = command {
            out.hidden.push(c);
            if c == back {
                out.hidden.push(forward);
            }
        }
    }
    if let Some(n) = more {
        let spans = more_chip(n);
        let cw = spans.iter().map(Span::width).sum::<usize>() as u16;
        out.more = Some((x, x + cw));
        out.spans.extend(spans);
    } else {
        out.hidden.clear();
    }
    out
}

/// Where the forward key starts in the history's key chip (` ⌥↑↓ ` at the
/// `↓`, ` Ctrl+P Ctrl+N ` at the second key), in cells.
fn forward_at(key: &str) -> u16 {
    let at = key.find('↓').or_else(|| key.trim_end().rfind(' ').map(|i| i + 1)).unwrap_or(key.len());
    Line::from(&key[..at]).width() as u16
}

/// What stands for the hints that didn't fit: `⋯ +N`, a click lists them.
fn more_chip(n: usize) -> Vec<Span<'static>> {
    chip("⋯", &format!("+{n}"), false)
}

#[cfg(test)]
mod pair_tests {
    /// Back and forward on arrows share their modifier, Alt or ⌥ alike;
    /// other keys are given both.
    #[test]
    fn arrow_pairs_share_the_modifier() {
        assert_eq!(super::pair_label("Alt+Up", "Alt+Down"), "Alt+↑↓");
        assert_eq!(super::pair_label("⌥ Up", "⌥ Down"), "⌥ ↑↓");
        assert_eq!(super::pair_label("^P", "^N"), "^P ^N");
    }
}

#[cfg(test)]
mod fit_tests {
    use super::*;

    /// At every width each command is on the bar or behind `⋯ +N`, which
    /// counts them; the bar is never wider than it may be.
    #[test]
    fn every_cut_command_is_listed_at_every_width() {
        let commands = [Action::NewTab, Action::SaveTab, Action::Library, Action::Explain, Action::Zoom];
        // Chips of several widths, ten more commands than fit in `⋯ +9`,
        // and one that runs nothing.
        let mut chips: Vec<Hint> = (0..12)
            .map(|i| {
                let label = "x".repeat(1 + i % 5);
                (chip(&format!("k{i}"), &label, false), Some(Command::Action(commands[i % commands.len()])))
            })
            .collect();
        chips.insert(3, (chip("[ ]", "tabs", false), None));
        let total: usize = chips.iter().flat_map(|c| &c.0).map(Span::width).sum();
        let all = chips.iter().filter(|c| c.1.is_some()).count();
        for width in 0..=total + 2 {
            let hints = fit_hints(chips.clone(), width, 0);
            assert!(Line::from(hints.spans.clone()).width() <= width, "too wide at {width}");
            if hints.more.is_some() {
                let said = Line::from(hints.spans.clone()).to_string();
                assert!(said.ends_with(&format!("+{}  ", hints.hidden.len())), "{width}: {said}");
                assert_eq!(hints.places.len() + hints.hidden.len(), all, "at {width}");
            } else {
                // No `⋯`: all of them shown, or no room even for it.
                let least = more_chip(all).iter().map(Span::width).sum::<usize>();
                assert!(hints.places.len() == all || width < least, "lost at {width}");
            }
        }
    }

    /// The way back out of a zoom stays when the bar has room for it but
    /// not for it and `⋯` too.
    #[test]
    fn the_way_out_of_a_zoom_stays_before_more_does() {
        let zoom = (chip("z", "unzoom", true), Some(Command::Action(Action::Zoom)));
        let other = |k: &str| (chip(k, "something", false), Some(Command::Action(Action::NewTab)));
        let chips = vec![zoom.clone(), other("a"), other("b")];
        let width = zoom.0.iter().map(Span::width).sum::<usize>() + 2;
        let hints = fit_hints(chips, width, 1);
        assert_eq!(hints.places.iter().map(|p| p.2).collect::<Vec<_>>(), [Command::Action(Action::Zoom)]);
    }

    /// The history's chip: a click on its second key goes forward, the rest
    /// of it back; behind `⋯` it's both.
    #[test]
    fn the_historys_two_keys_are_clicked_apart() {
        let back = Command::Action(Action::HistoryPrev);
        let forward = Command::Action(Action::HistoryNext);
        let hints = fit_hints(vec![(chip("⌥↑↓", "history", false), Some(back))], 80, 0);
        // ` ⌥↑↓ `: the `↓` is the fourth cell; the word goes back too.
        assert_eq!(hints.places, [(3, 5, forward), (0, 15, back)]);
        let pair = fit_hints(vec![(chip("Ctrl+P Ctrl+N", "history", false), Some(back))], 80, 0);
        assert_eq!(pair.places[0].0, 8, "at the second key");
        let filler = (chip("F1", "all keys and more", false), Some(Command::Help));
        let filler_w: usize = filler.0.iter().map(Span::width).sum();
        let cut = fit_hints(vec![filler, (chip("⌥↑↓", "history", false), Some(back))], filler_w + 8, 0);
        assert_eq!(cut.hidden, [back, forward]);
        assert!(Line::from(cut.spans).to_string().ends_with("+2  "));
    }
}
