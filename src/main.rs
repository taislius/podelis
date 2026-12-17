// Built with fewer database engines than all of them (Cargo features), code
// only the others use goes unused, and with one engine its own pool can't
// be another's: that's expected there. `every_engine` comes from the core's
// build script, which finds the engines (build.rs here), so no list of them.
#![cfg_attr(
    not(every_engine),
    allow(
        dead_code,
        unused_imports,
        irrefutable_let_patterns,
        clippy::allow_attributes,
        reason = "which of these fire depends on the engines built, so not `expect`"
    )
)]

#[macro_use]
extern crate podelis_core;

mod agents;
mod app;
mod chart;
mod cli;
mod config;
#[cfg(test)]
mod database_cases;
mod gateway;
#[cfg(test)]
mod i18n_keys;
mod related;
mod system;
mod text_editor;
mod transfer;
mod ui;

// The lower layers, under the names the code has always used.
use podelis_core::{db, i18n, language, sql};

use std::io::{Write as _, stdout};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::Result;
use crossterm::clipboard::{ClipboardSelection, ClipboardType, CopyToClipboard};
use crossterm::cursor::SetCursorStyle;
use crossterm::event::{
    self, DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste, EnableFocusChange,
    EnableMouseCapture, Event, KeyEventKind, KeyboardEnhancementFlags, PopKeyboardEnhancementFlags,
    PushKeyboardEnhancementFlags,
};
use crossterm::execute;
use crossterm::terminal::supports_keyboard_enhancement;
use ratatui::DefaultTerminal;
use tokio::signal::unix::{Signal, SignalKind, signal};
use tokio::sync::mpsc;

use app::App;
use config::store::ConnectionStore;

#[tokio::main]
async fn main() -> Result<()> {
    // The real keychain, even in a binary `cargo test` built (see there).
    db::keychain::use_os_keychain();
    let args = match cli::parse(std::env::args().skip(1)) {
        cli::ParseOutcome::Run(args) => *args,
        cli::ParseOutcome::Exit(code, text) => {
            let _ = if code == 0 { writeln!(stdout(), "{text}") } else { writeln!(std::io::stderr(), "{text}") };
            std::process::exit(code);
        }
    };
    let log_path = system::logging::init();
    config::store::secure_config_dir();
    let (store, store_warning) = ConnectionStore::load();
    let config_dir = config::store::config_dir();
    let (project, dir) = (args.project.as_deref(), config_dir.as_path());
    let command = args.command();
    say_store_warning(&command, store_warning.as_deref());
    let code = match command {
        cli::Command::Tui => None,
        cli::Command::Mcp => {
            let name = args.name.clone().or_else(|| std::env::var("PODELIS_AGENT").ok());
            Some(gateway::command::mcp(dir, project, name).await)
        }
        cli::Command::Memory(words) => {
            Some(gateway::command::memory(dir, project, args.connection.as_deref(), &words).await)
        }
        cli::Command::Ontology(words) => Some(gateway::command::ontology(dir, project, &words, args.yes).await),
        cli::Command::Ask(words) => Some(gateway::command::ask(dir, project, args.model.as_deref(), &words).await),
        cli::Command::Gateway(command) => Some(gateway::command::run(command, dir, project).await),
        cli::Command::Doctor => {
            Some(cli::doctor::run(&store, store_warning.as_deref(), project, args.test_connections).await)
        }
        cli::Command::Test => Some(cli::test(&args, &store).await),
        cli::Command::Import => Some(cli::import(&args, &store).await),
        cli::Command::Execute => Some(cli::execute(&args, &store).await),
    };
    if let Some(code) = code {
        std::process::exit(code);
    }
    if let Some(id) = &store.migrated_project {
        config::history::migrate_legacy(&config_dir.join("history.jsonl"), &config_dir.join("history"), id);
    }
    let (settings, settings_warning) = config::settings::Settings::load(&config::store::config_dir());
    if settings.connection_log {
        system::connection_log::init();
    }
    config::theme::set_theme(settings.theme);
    i18n::choose(&settings.language, i18n::system().as_deref());
    let (keymap, key_warnings) = config::keys::KeyMap::new(&settings.keys);
    let warnings: Vec<String> = store_warning.into_iter().chain(settings_warning).chain(key_warnings).collect();
    let warning = (!warnings.is_empty()).then(|| warnings.join("\n"));
    if let Some(path) = &log_path {
        tracing::info!(path = %path.display(), "debug log enabled");
    }
    let mut app = App::new(store, warning, Some(config_dir));
    app.settings = settings;
    app.keymap = keymap;
    app.start(args.project.as_deref(), args.connection.as_deref());

    // Installs a panic hook that restores the terminal.
    let mut terminal = ratatui::init();
    // Lets terminals that support it (kitty, WezTerm, Ghostty, foot, iTerm2
    // with CSI u) report Ctrl+Enter distinctly from Enter.
    let enhanced = matches!(supports_keyboard_enhancement(), Ok(true));
    let mouse = app.settings.mouse;
    MOUSE_ON.store(mouse, Ordering::Relaxed);
    enable_input_modes(enhanced, mouse)?;

    let ratatui_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let log = system::crash::record(info);
        // A background task's panic (a query, a catalog load) doesn't end
        // the app: leave the terminal alone and let the UI report it.
        if std::thread::current().name() != Some("main") {
            system::crash::note_background(info);
            return;
        }
        // The mouse as it is now: the settings may have turned it on or off.
        restore_input_modes(enhanced, MOUSE_ON.load(Ordering::Relaxed));
        ratatui_hook(info);
        if let Some(path) = log {
            let _ = writeln!(
                std::io::stderr(),
                "\nPodėlis crashed. Details were saved to {} (please attach it to a bug report).",
                path.display()
            );
        }
    }));

    let result = run(&mut terminal, &mut app, enhanced, mouse).await;
    // The settings may have turned the mouse on or off since.
    let mouse = app.settings.mouse;
    app.save_draft();

    restore_input_modes(enhanced, mouse);
    restore_terminal();
    result
}

/// Without the UI to show it, a connections.toml that couldn't be read is
/// said first: else "no project named …" would be all `-e` says.
fn say_store_warning(command: &cli::Command, warning: Option<&str>) {
    if let Some(warning) = warning
        && matches!(command, cli::Command::Test | cli::Command::Import | cli::Command::Execute)
    {
        let _ = writeln!(std::io::stderr(), "podelis: {warning}");
    }
}

/// `ratatui::restore`, without its panic: it reports a failed restore with
/// `eprintln!`, which panics when stderr is gone too (the terminal closed
/// under Podėlis: a window shut, an SSH session dropped).
fn restore_terminal() {
    if let Err(e) = ratatui::try_restore() {
        let _ = writeln!(std::io::stderr(), "Failed to restore terminal: {e}");
    }
}

fn enable_input_modes(enhanced: bool, mouse: bool) -> std::io::Result<()> {
    if enhanced {
        execute!(stdout(), PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES))?;
    }
    // Focus reports tell whether a long query's end needs announcing.
    execute!(stdout(), EnableBracketedPaste, EnableFocusChange)?;
    if mouse {
        execute!(stdout(), EnableMouseCapture)?;
    }
    Ok(())
}

fn restore_input_modes(enhanced: bool, mouse: bool) {
    let _ = execute!(stdout(), DisableBracketedPaste, DisableFocusChange, SetCursorStyle::DefaultUserShape);
    if mouse {
        let _ = execute!(stdout(), DisableMouseCapture);
    }
    if enhanced {
        let _ = execute!(stdout(), PopKeyboardEnhancementFlags);
    }
}

/// Copies with the system's clipboard tool where there is one (any size, any
/// terminal), else via the OSC 52 escape sequence, which works over SSH in
/// most modern terminals (tmux needs `set -g set-clipboard on`).
fn copy_to_clipboard(text: String) {
    if system::clipboard::write(&text).is_ok() {
        return;
    }
    let _ = execute!(
        stdout(),
        CopyToClipboard { content: text, destination: ClipboardSelection(vec![ClipboardType::Clipboard]) }
    );
}

/// Rings the bell and asks the terminal for a desktop notification (OSC 9:
/// `iTerm2`, `WezTerm`, Ghostty, kitty…; others ignore it).
fn notify(text: &str) {
    let clean: String = text.chars().filter(|c| !c.is_control()).take(200).collect();
    let mut out = stdout();
    let _ = write!(out, "\x07\x1b]9;Podėlis: {clean}\x07");
    let _ = out.flush();
}

fn handle_input(app: &mut App, event: Event) {
    match event {
        // Some terminals (enhanced keyboards) also report releases.
        Event::Key(key) if key.kind != KeyEventKind::Release => {
            // What the terminal sent, for keys that don't do what they should
            // (`PODELIS_LOG=podelis=trace`).
            tracing::trace!(code = ?key.code, modifiers = ?key.modifiers, "key");
            app.handle_key(key);
        }
        Event::Paste(text) => app.handle_paste(&text),
        Event::Mouse(mouse) => app.handle_mouse(mouse),
        Event::Resize(..) => app.resized(),
        Event::FocusGained => app.set_terminal_focus(true),
        Event::FocusLost => app.set_terminal_focus(false),
        // Releases.
        Event::Key(_) => {}
    }
}

/// Waits for `signal` (forever if it couldn't be listened for).
async fn received(signal: &mut Option<Signal>) {
    match signal {
        Some(signal) => drop(signal.recv().await),
        None => std::future::pending().await,
    }
}

/// Whether mouse capture is on now, for the panic hook to turn it off.
static MOUSE_ON: AtomicBool = AtomicBool::new(false);

/// What the app asked of the terminal meanwhile: vim's cursor shape, the
/// mouse turned on or off in the settings, a copy, a notification.
fn follow_app(app: &mut App, cursor_shape: &mut Option<SetCursorStyle>, mouse: &mut bool) {
    // Block cursor in vim Normal/Visual mode, bar in Insert mode.
    let shape = match app.vim_mode() {
        None => SetCursorStyle::DefaultUserShape,
        Some(app::VimMode::Insert) => SetCursorStyle::SteadyBar,
        Some(_) => SetCursorStyle::SteadyBlock,
    };
    if Some(shape) != *cursor_shape {
        let _ = execute!(stdout(), shape);
        *cursor_shape = Some(shape);
    }
    if app.settings.mouse != *mouse {
        *mouse = app.settings.mouse;
        MOUSE_ON.store(*mouse, Ordering::Relaxed);
        let _ = if *mouse { execute!(stdout(), EnableMouseCapture) } else { execute!(stdout(), DisableMouseCapture) };
    }
    if let Some(text) = app.take_clipboard() {
        copy_to_clipboard(text);
    }
    if let Some(text) = app.take_notification() {
        notify(&text);
    }
}

async fn run(terminal: &mut DefaultTerminal, app: &mut App, enhanced: bool, mut mouse: bool) -> Result<()> {
    let (input_tx, mut input_rx) = mpsc::unbounded_channel::<Event>();
    // Paused while another program (the viewer) has the terminal, so its
    // keystrokes aren't read here.
    let paused = Arc::new(AtomicBool::new(false));
    let reader_paused = Arc::clone(&paused);
    std::thread::spawn(move || {
        loop {
            if reader_paused.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
            match event::poll(Duration::from_millis(200)) {
                Ok(true) => match event::read() {
                    Ok(ev) => {
                        if input_tx.send(ev).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                },
                Ok(false) => {}
                Err(_) => break,
            }
        }
    });

    // The terminal closing (SIGHUP) or the system asking (SIGTERM) ends the
    // app as Ctrl+Q does: the tabs saved, connections closed (an open
    // transaction is rolled back by the server).
    let mut hangup = signal(SignalKind::hangup()).ok();
    let mut terminate = signal(SignalKind::terminate()).ok();
    let mut cursor_shape: Option<SetCursorStyle> = None;
    loop {
        terminal.draw(|f| ui::draw(f, app))?;

        let lint_due = app.lint_due().map(tokio::time::Instant::from_std);
        let menu_due = app.palette_menu_due().map(tokio::time::Instant::from_std);
        let splash_due = app.splash_due().map(tokio::time::Instant::from_std);
        let drag_due = app.drag_scroll_due().map(tokio::time::Instant::from_std);
        tokio::select! {
            () = async { tokio::time::sleep_until(menu_due.unwrap_or_else(tokio::time::Instant::now)).await }, if menu_due.is_some() => {
                app.show_palette_menu();
            }
            () = async { tokio::time::sleep_until(splash_due.unwrap_or_else(tokio::time::Instant::now)).await }, if splash_due.is_some() => {
                app.show_splash();
            }
            () = async { tokio::time::sleep_until(drag_due.unwrap_or_else(tokio::time::Instant::now)).await }, if drag_due.is_some() => {
                app.drag_scroll();
            }
            () = async { tokio::time::sleep_until(lint_due.unwrap_or_else(tokio::time::Instant::now)).await }, if lint_due.is_some() => {
                app.tick();
            }
            event = input_rx.recv() => {
                let Some(event) = event else { break };
                handle_input(app, event);
                // Input that queued up meanwhile (a trackpad's scroll burst,
                // key repeat) is handled before drawing again, unless the
                // loop has something to do first.
                for _ in 0..64 {
                    if app.has_pending_output() {
                        break;
                    }
                    match input_rx.try_recv() {
                        Ok(event) => handle_input(app, event),
                        Err(_) => break,
                    }
                }
            }
            // Query timeouts, and panicked tasks that never send a result.
            () = tokio::time::sleep(Duration::from_secs(1)), if app.wants_ticks() => {
                app.tick_running();
            }
            db_event = app.poll_db_event() => {
                if let Some(db_event) = db_event {
                    app.handle_db_event(db_event);
                }
            }
            () = received(&mut hangup) => break,
            () = received(&mut terminate) => break,
        }

        follow_app(app, &mut cursor_shape, &mut mouse);
        if app.take_redraw() {
            terminal.clear()?;
        }
        if let Some(external) = app.take_external() {
            // Hand the terminal over, run it, and take the terminal back.
            paused.store(true, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(250));
            restore_input_modes(enhanced, mouse);
            restore_terminal();
            app.run_external(&external);
            crossterm::terminal::enable_raw_mode()?;
            execute!(stdout(), crossterm::terminal::EnterAlternateScreen)?;
            enable_input_modes(enhanced, mouse)?;
            terminal.clear()?;
            cursor_shape = None;
            paused.store(false, Ordering::SeqCst);
        }
        if app.should_quit {
            break;
        }
    }

    Ok(())
}
