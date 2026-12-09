# Architecture

Podėlis is one binary, built from a Cargo workspace of three crates:
`podelis-core` (`crates/podelis-core/`: the databases, SQL text and the
words it says, which know nothing of the app), `podelis-ai`
(`crates/podelis-ai/`: models, context, memory, migrations read into
facts, a model's SQL checked; on the core, never the app) and `podelis`
(the root: the app, its UI, the command line, the gateway process and
agents). The root crate re-exports the core's modules (`use podelis_core::{db,
lang, sql}` in `main.rs`), so its code says `crate::db::…` as before; the
AI crate it names as `podelis_ai::…`.

```
crates/podelis-core/
  build.rs               finds the engines (see "Databases")
  src/lib.rs             the crate: `db`, `language`, `sql`, `i18n` (`t!`, `tn!`)
  src/db/                talking to databases (below)
  src/language/          what every query language shares, whichever an
                         engine speaks: tokens, statements, colouring,
                         keywords, and what statements do (statements:
                         `analyze`); each entry point asks the engine's
                         language (`Language`: SQL, or a `QueryLanguage`)
  src/sql/               SQL text, never a connection: its lexer and
                         statements (mod.rs), SQL's analysis (analyze),
                         completion, parameters, and the syntax tree:
                         parsing once (parse), scopes, lint rules (see "SQL
                         checks"); engine rules come from db
  src/i18n/              the words, a TOML file per language
src/
  main.rs                startup and the event loop
  cli/                   without the UI: -e / --test / --import (mod.rs),
                         and doctor
  app/                   state and behaviour (no drawing): screens, tabs, keys,
                         editing, the query screen (query_screen/: its keys, each
                         pane's, running queries, plans, exports), the windows over it
                         (windows/: memory, settings, activity, agents,
                         the sandbox's steps, the library, a cell's value), the navigator…
  ui/                    drawing with ratatui; reads the app's state
  agents/                what agents may run (mod.rs), their log and
                         approvals, and the MCP server (`podelis mcp`)
  gateway/               the separate gateway process: models, context,
                         memory, migrations (see "The gateway")
  transfer/              data in and out: CSV import, exports (CSV, TSV,
                         JSON, INSERTs, a text table, an ASCII table: for exports, pipes and -e
                         alike), comparing connections, result snapshots
  config/                on disk: projects and connections (store),
                         settings (with `[[models]]`, as `podelis-ai` reads
                         them), keys, themes, history, the query library; a
                         connection as typed
                         (draft: `ConnectionDraft`, URL and file arguments).
                         The library keeps its queries to itself and says
                         what went wrong as types (`LibraryError`,
                         `LoadWarning`); the app puts them in words. Tabs
                         keep a `SavedQueryId`; `App::delete_saved` and
                         `rename_saved` change a query and its tabs together
  system/                the clipboard, database containers, crash reports,
                         the debug log, installed programs, the install's
                         facts for bug reports, password prompts on a tty
  text_editor.rs         the text editor (TextEditor)
```

### Layers

Each module uses only those to its left (lower):

```
podelis-core (lang, sql, db)  →  podelis-ai | text_editor, related, chart  →  config  →  system  →  transfer  →  agents, gateway  →  app  →  ui  →  cli, main.rs
```

`podelis-ai` and `text_editor`, `related`, `chart` sit side by side on the
core: neither uses the other, and `config` is the first to use the AI
crate (`[[models]]`). The app's code names it as `podelis_ai::…` (no
re-exports), so every use of it reads the same.

Cargo keeps the core below the rest, and the AI crate below the app:
neither can name the app's modules.
Inside the root crate, `tests/layers.rs` checks the order in the code
that ships (items marked `#[cfg(test)]` may reach across): a
`crate::app` in `gateway/`, or a `use crate::{app::…}`, fails `cargo
test`. Inside the core, `sql` and `db` use each other (`Engine` and the
lexer rules one way, statement analysis the other); being one crate,
that's allowed. The core's items the app uses are `pub`, so rustc can't
tell when the app stops using one: dead code there goes unnoticed (the
price of a library crate). `agents` and `gateway` share a level, with a
one-way integration: the gateway serves agent MCP sessions through
`agents::mcp::serve_on`, and `gateway::command` owns the `podelis mcp` stdio
bridge that starts and connects to it. Agent production code does not depend
on gateway code.

Whoever connects (the app, `-e`, the gateway, agents) turns a saved
profile into `ConnectParams` through `config::draft::ConnectionDraft`;
the app's `ConnectForm` is a draft plus the form's own state (focus,
messages, connecting), and derefs to it.

The app owns all state; the UI only draws it (and records where it drew
clickable things, for the mouse). Background work (connecting, queries,
catalog loads) runs in tokio tasks that report back as events, tagged with a
generation so results from a superseded connection are ignored.

## The app's building blocks

`App` holds the app's state, much of it in parts that change together:
`tab` (the shown tab, `TabState`), `connection` (`ProjectConnections`:
the project's active `Connection` and parked slots managed with `Conns`), `run`
(the active query and one-shot options for the next run), `notes` (what's
said), `panes` (the layout),
`manager` (the projects and connections screen), `agents` (the agents
view), `popups` (each popup's state), `ask` (a question being answered),
`editing` (the editor's find bar, vim, the
checks' timer), `exports` (an export of every row running, its size being
worked out), `sandbox_flow`, `help` (every key's window), `for_terminal`
(what the main loop does outside the screen: the clipboard, a
notification, a viewer) and `hits` (where the UI drew what can be
clicked). A new piece of state goes into the part it belongs to, not
beside `App`'s fields.

`app/mod.rs` is `App` itself, building it, what's said, and where keys,
clicks and pastes go first; each part's types and methods live in its own
file. What's the whole app's is in `app/` (`events.rs` the background
events, `tick.rs` what's done once a second, `commands.rs`, `confirm.rs`
the y/n questions, `session.rs`, `mouse.rs` the mouse's way in, `input.rs`
and `list.rs` the text inputs and lists); then a folder per screen, laid
out as the screen is:

```
app/manager/        the projects and connections screens
app/windows/        the windows over the query screen (memory, settings, agents, library…)
app/query_screen/   its keys and mouse, popups (overlay.rs), layout (panes.rs),
                    running decisions (run.rs) and database tasks (run/effects.rs),
                    parameters, watch mode, tabs (tabs.rs);
                    Ctrl+K (palette.rs) and the menus (menu.rs), writes
                    reviewed (review.rs) or in a sandbox (sandbox.rs), asking
                    the AI (ask.rs), comparing, pipes, the connection's info
  editor/           its keys and mouse, find and replace, vim, the checks
                    as typing pauses (lint.rs)
  results/          its keys and mouse, the grid and how rows are shown (grid.rs,
                    view.rs), cell edits, rows, foreign keys, plans, kept runs,
                    messages, exports
  navigator/        its keys and mouse, a table's details (details.rs)
```

`ui/` draws them the same way: `ui/query_screen/` with `editor.rs`,
`results.rs` and `navigator.rs`, so a pane's state and its drawing are
found by the same path, and its popups in `ui/query_screen/popups/`
(`menus.rs`, `prompts.rs`, `windows.rs`, `writes.rs`). Around every screen:
`ui/bars.rs` the top and status bars, `ui/help.rs` every key's window,
`ui/popups.rs` the y/n question and the text view, `ui/splash.rs` the
badge and the reopening card. Drawing decides nothing: what depends on the
screen's size is asked of the app (`fit_query_screen`: whether the
navigator fits, and the keys off it when it doesn't).

Files in a folder import their screen's names with `use crate::app::*;`
(or `crate::ui::*`), not by counting `super`s.

A few pieces in `app/` are shared, so the same thing works the same way
everywhere:

- **Commands** (`commands.rs`): everything a key, a menu item or a palette
  entry can do is a `Command`, an `Action` (`config/keys.rs`: what
  `config.toml` can bind) or a pane's or a pick's. `App::can` is the one
  answer to whether it applies now, and why not (`refused` says it as an error);
  `App::run_command` is the one way to run it. `Command::label` is its words in
  a menu, `Command::text` in the palette, longer where that's what's searched. `App::here` says what the focused pane shows, and each pane's
  keys are tables of `(KeyCode, Command)`: its handler keeps only moving
  about. Help (`ui/help.rs`) and the palette list from these, so a command
  with a key can't be left out; a test checks. A new command is a variant, its
  `label` and `run_command` arm (the compiler asks), and a line in a table or
  a menu if it has a key or a place there. `Action::scope` declares whether an
  action is available in any pane or only while the editor is focused. Key
  dispatch filters out-of-scope actions before dispatching, leaving the
  focused pane's own key handler a chance to handle the same key; `App::can`
  applies the same rule to menus, palette commands and direct dispatch.
- **Menus** (`query_screen/menu.rs`): each is data, groups of `Command`s; `show_menu` asks
  each its label, key and whether it's dimmed. `ui/query_screen/popups/menus.rs` draws them, and
  notes which item each row holds (`hits.menu_rows`) for clicks, as separators
  and scrolling mean rows aren't items.
- **Formats** (`query_screen/results/export.rs`): one `Format`, in the order every menu lists
  them, and `Format::supports(Dest)` for what can go where (`Dest`: copying,
  exporting those shown or every row, opening); those menus are generated.
- **Ctrl+K** (`query_screen/palette.rs`, `PaletteMode`): waiting for a letter (at the top or
  in a group), or a list to search: commands, tabs or connections. The letters
  are `KeyMap::leader_step`, one letter or a group's and one.
- **Tabs** (`query_screen/tabs.rs`): the active tab's state is `App::tab`, a `TabState`
  with the editor, the last run and a `ResultGrid` (`results/grid.rs`: the result
  sets, filter, sort, marks, selection and scroll). Switching tabs swaps
  the whole struct with a parked one, so nothing can leak between tabs. Each
  `TabMeta` has a stable `TabId`; plan and foreign-key results resolve that ID
  when they return, and message locations keep it, so closing an earlier tab
  cannot retarget work or navigation to its replacement. Questions awaiting a
  model answer keep the same ID, without shifting their tab reference when
  earlier tabs close.
- **Project connections** (`session.rs`, `ProjectConnections`): owns the
  active `Connection` and the parked slots together. Tabs refer to stable
  connection IDs; they don't own these values. Each `Connection` carries
  where it stands as a `ConnState`, a state machine with its own steps:
  `Opening { attempt }` → `Ready { verified }` (verified once its tables, a
  check or a query answered) or `Failed { why }`; an open one can become
  `Degraded { why }` (its tables didn't load) or `Lost` (a check got no
  answer) and comes back by answering. The status bar, the navigator, the
  tabs and the reopening card all read it, and say each state that isn't
  simply working in words. A connection being opened again (the last
  session's, or a retry) gets its slot at once, in `Opening`, and its tabs
  point at it from then; what arrives is for that slot and that attempt
  (`Background::Restored { id, attempt }`), never matched by name. The
  owner allocates IDs, switches and drains slots as one transition;
  `App::switch_conn` coordinates generation invalidation and catalog effects
  around it. `ConnState` is in `conn_state.rs`; what moves it is the
  connection's supervisor's reports (`ConnEvent::Health`), shown or hidden.
  Keeping a connection is the supervisor's (`db/supervisor.rs`), each its
  own, a hidden tab's too: with the heartbeat (`settings.keepalive`, off by
  default, passed on to every open connection, `apply_heartbeat`) it checks
  an idle one; a lost one it checks again at growing waits (5 s doubling
  to a minute, jittered), reopening its session unless a transaction is
  open (the app says which are, `note_transactions`), and pauses after five
  failed checks; its reports carry when it checks next (the status bar's
  countdown) and its latency. Checking the connection (Alt+R) asks it to
  check now (`Database::check_now`), which ends a pause; something done
  while lost nudges it. A reconnect that lost an open transaction says so.
  A check's answer, and a catalog load's, are `ConnEvent`s for
  their connection by id (`DbEvent::conn`), wherever it is then: a hidden
  tab's connection keeps where it stands; a load's results carry which load
  they're of (`SchemaPanel::load`), so a late one is dropped. The catalog
  load gives up after 30 s and says so. What happens to connections is
  also kept in `connections.log` in the config folder (`system::connection_log`,
  the libraries' own words included, which the screen leaves out);
  `podelis doctor` shows its last lines.
- **Kept results** (`results/runs.rs`): each query run opens a `KeptRun` in the
  tab's `runs`. The one shown lives in the tab (`grid`, `last_sql`, its
  infos and parameters, its error), so every key works on it unchanged;
  the others are parked in their slots and swapped in to be shown, the
  way tabs are. A re-run of the shown result (`M`, the refresh after a row
  change, watch mode) replaces it instead (`rerun_shown`). Old unpinned
  ones go past `KEEP` results or `KEEP_ROWS` rows. A run's `PlanSource`
  keeps the engine it ran on; a script's result set is shown with (and
  links to) its own statement, split from it once (`PlanSource::statement`),
  and only when the script split into as many statements as it ran.
- **Popups** (`query_screen/overlay.rs`): their state is `App::popups` (`Popups`, one
  `Option` each), and `App::overlays()` lists the open ones front first.
  Key handling, drawing (back to front), mouse blocking and "is the user
  typing" all read it, so a new popup is a field there and a line in
  `overlay_states`.
- **Background events** (`events.rs`): `DbEvent` is connection-owned
  (`ConnectionGeneration`), about one connection (`ConnId`: its tables, a
  check of it) or run-owned (`RunId`); the event kind is part of
  that variant, so a connection event cannot carry a query outcome. Old
  connection generations are dropped; run outcomes find their tab even after
  another tab is shown. Tab-specific connection work uses `TabId` and is
  dropped if its tab closed. Container searches, ask progress and export size
  estimates use `ContainerRequestId`, `AskId` and `ExportRequestId`, with
  counters owned by the components that replace those requests. What
  isn't about the connection shown (reopening the session, container
  searches, exports, the gateway's answers, a sandbox's locks) is a
  `Background` event instead, applied wherever it is and never dropped:
  `handle_db_event` sends those to `apply_background` before anything else.
- **Ids have types of their own**: what something is called by, where it
  crosses modules, isn't a bare `String` or number, so one can't be passed
  for another. `ConnId` (an open connection's slot: what a tab on it
  keeps), `TabId`, `RunId`; `ProjectId` (`config::store`: files, keychain
  accounts, the gateway and agents; the AI crate takes it as `&str`),
  `SavedQueryId` (`config::library`), `FactId` (`podelis_ai::memory`),
  `RequestId` (`agents::approvals`: names the request's files, so one read
  back is checked to stay in its folder) and `SessionId` (`db`: the
  server's session, for cancelling, the activity window and agents'
  sandboxes). Those written to files or JSON are written as the plain
  value they always were (`serde(transparent)`).
- **Text inputs** (`input.rs`): `LineInput` is one line with a cursor and
  the same keys everywhere (←/→, Home/End, Ctrl+U, Ctrl+W, paste). Its
  `handle` reports `Changed`, `Moved`, `Submit`, `Cancel` or `Ignored`, and
  each prompt reacts only to what concerns it. Forms edit their fields
  with the same keys through `edit_at_end`.
- **Lists** (`list.rs`): `list::step` moves any list's selection, with a
  `Nav` saying whether it wraps, takes j/k and Home/End, or Tab.
- **Messages** (`mod.rs`): what's said is `App::notes` (`Notes`, in
  `results/messages.rs`). `set_status` puts a message where it belongs.
  Said while handling a key, click or paste with the editor or the results
  focused (no popup, find bar or cell prompt open), it goes to that pane's
  footer (`notes.editor_note`, `notes.results_note`) and to MESSAGES
  (`notes.log`); otherwise to the
  status bar. A run's progress and outcome use `set_result_status`, for the
  results pane's footer. They last until the next key (a run's until it
  ends). The MESSAGES tab is a list (`results/messages.rs`): one can be selected,
  opened whole and copied.
- **Runs and tabs** (`query_screen/run.rs`, `query_screen/tabs.rs`, `events.rs`): each tab has its
  own query state, `TabState::run` (`Run`: `executing`, its id, task,
  connection, purpose, stream, timeout…), swapped in and out with the tab,
  so tabs on different connections run at once. A write, a review or a
  comparison sets `holds_tabs`, which keeps every tab in place
  (`blocks_tabs`). A connection's session runs one statement at a time,
  and a cancel stops whatever runs on it, so a tab whose connection is
  busy with another tab's query doesn't start one (`busy_conn_tab`,
  `conn_busy`). Run ids are unique across the tabs (`next_run_id`): a
  run's events carry its id rather than the connection's `generation`, so
  they outlive connection switches (not a disconnect), and find their tab
  by it; `in_tab` applies them there, swapping its state and connection in
  and back out. The tick does the same for each running tab's timeout and
  long-query notice. F7 meanwhile plans on a pool connection
  (`Database::run_aside`) where that sees what the session does.

## Databases: ports and adapters

The app talks to one type, `db::Database` (the port). Each engine is a
self-contained adapter folder, and nothing outside its folder names it:
`build.rs` finds the engines. All of it is in `crates/podelis-core/`.

```
build.rs          finds every src/db/<engine>/ with an engine.toml and
                  writes engines.rs (in OUT_DIR): Engine, Engine::ALL, Pool,
                  Session, the engines' modules, and the dispatch macros
db/
  mod.rs          Database (includes engines.rs)
  backend.rs      trait Backend + Capabilities: what every engine has, SQL
                  or not (name, URL schemes, port, socket, what's offered,
                  its connection errors' hints, password files, containers)
  dialect.rs      trait SqlDialect (a Backend's SQL) + LexerRules +
                  Placeholders
  run.rs          running, streaming, cancelling, checking statements; the
                  answer check before a run after a quiet while, and a
                  session given up on (stale) replaced before the next
  session_memory.rs  what the user's statements changed on the session
                  (each engine's `session.rs`: `remember`), said gone after
                  a reconnect: nothing is run again on a new session, and
                  neither is the user's SQL (a run after one fails, "not
                  sent" or "whether it ran isn't known"); only Podėlis's
                  own ping is
  supervisor.rs   the task that owns a connection's session (an actor:
                  `Database` is its handle): what's asked of the session
                  (`with_session`) runs there one piece at a time; a
                  streamed result is one long piece, stopped when the
                  session is given up on; a cancel doesn't queue; it ends
                  with the last handle. Its reports (`Database::health`, a
                  watch: live, lost and why, reconnected, closed) are the
                  one source of whether a connection is lost: the app
                  follows each slot's (`ConnEvent::Health`) and doesn't
                  read error text for it
  catalog.rs  details.rs  info.rs  activity.rs
                  Database methods: each calls its engine's same-named
                  function through the dispatch macros
  via_sqlx.rs     what the engines that talk through sqlx share: their
                  `driver.rs` is `via_sqlx::driver!()` and their errors'
                  reading; nothing outside them names sqlx. Built with
                  the `via-sqlx` feature, which those engines' features
                  turn on (DuckDB's driver is the `duckdb` crate)
  errors.rs  diagnose.rs  tunnel.rs  options.rs  types.rs  passwords.rs
                  shared: error messages and a failed connection's hints
                  (the network's and TLS's here, each engine's from its
                  dialect), the connection test, SSH tunnels, connection
                  parameters, the type vocabulary and the SQL standard's
                  type names (each engine's own from its dialect), where
                  passwords are looked for
  services/       hosted services on an engine (Supabase on PostgreSQL):
                  trait Service, found by engine and host; what each
                  refuses, whether it needs TLS, which schemas are its own
  agent_constraints.rs
                  the shape of what AI agents may send (each engine fills
                  it in); `agents/` applies it without naming engines
  tests.rs        the tests every engine shares, and their helpers
  postgres/  mysql/  sqlite/  duckdb/  mongodb/
    engine.toml   its name (the Engine variant, as connections.toml writes
                  it), its `label` (as Backend::label, tested; and a `note`,
                  which scripts/build.sh shows beside it), its order in
                  lists, its feature, `opt_in` (DuckDB's
                  and MongoDB's, for now: not in `default`, and
                  `every_engine` doesn't wait for them), and `sql = false`
                  for a language other than SQL (MongoDB's: build.rs sets
                  `sql_engine` when a built engine speaks SQL, for the
                  tests of SQL's own features)
    mod.rs        its Backend (names, ports, capabilities, connection
                  hints, container images and logins…) and its
                  SqlDialect (quoting, lexer rules, placeholders, EXPLAIN,
                  plan formatting, type names: its own read, each kind
                  written; error wording…); its DriverPool,
                  DriverConnection, DIALECT and `cell`
    driver.rs     what `db` asks of a connection: acquire, close, ping,
                  detach, run, fetch (rows as they come), prepare, columns,
                  one text value; and `error_facts`, its driver's errors
                  in no driver's terms (`errors::ErrorFacts`)
    connect.rs    connection options, pool and session; the check before
                  connecting and before reopening or cancelling
    queries.rs    catalog, table details, routines, session info, TLS,
                  activity, cancel, transaction state, full scans
    cells.rs      decoding values as text
    passwords.rs  where its own clients keep a password (~/.pgpass, …)
    agent_constraints.rs
                  what agents may start a statement with (reads, writes),
                  and what reaches past the data here (files on the server,
                  other sessions, locks, other servers), each with why;
                  tested on statements in its own syntax (`agents/`
                  tests the rules every engine shares, over Engine::ALL)
    db_tests.rs   its own Database tests, and what the shared ones need
                  of it: its test server (`live_params`), a database of a
                  test's own (`own_live_db`), and its SQL for them
                  (`TEST_SQL`: a slow query, ANALYZE, binary values…)
```

Three concerns are kept apart:

- **Backend** (`engine.backend()`): what every engine has, SQL or not —
  its name, URL schemes, port and socket, capabilities, its connection
  errors' hints, its clients' password files, its containers, which tables
  are its own, what agents may send, the cheapest query that answers, the
  version's query — and its **language** (`Backend::language`): SQL, which
  its dialect fills in, or one of its own (`QueryLanguage`: its statements,
  tokens, what each does, its words). The `language` module's entry points
  (`split_statements`, `tokenize`, highlighting, keywords,
  `statements::analyze`) ask it, so their callers needn't know which
  language it is; `sql::parse` gives a language without SQL its statements
  unparsed.
- **`engine.dialect()` is an `Option`**: `None` for an engine whose
  language isn't SQL (MongoDB). What's SQL's says so and stops there —
  edits in the grid, the row forms, follow, review, sandboxes, the plan
  view, exports as INSERTs, imports (`App::sql_dialect` sets the status:
  "MongoDB has no SQL: this works on SQL databases only"); string literals
  are JSON's, names stay as written, types and placeholders are none.
- **SQL dialect** (`engine.dialect()`, `SqlDialect: Backend`): what differs
  in SQL text and facts,
  with no I/O — identifier quoting and string literals, lexer rules
  (comment styles, quoting, dollar quotes), placeholders (`$1`, `?`), the
  sqlparser and formatter dialects, EXPLAIN statements and plan formatting,
  type names, hidden columns, and
  what the server's version lacks (`too_new`: the engine folder's
  `versions.rs`, a table of features and the version that brought each,
  looked for in the code words of the statement that failed; the app adds
  it to a syntax or unknown-function error, and to the syntax check's).
- **Capabilities** (`engine.capabilities()`): what an engine supports —
  file-based, cancel (and so timeouts), activity monitor, schemas, routines,
  server-side transaction state, DDL that commits, CREATE statements in the
  catalog, table sizes, plans as grids, `COPY`, and what a transaction of
  Podėlis's can hold (`Transactions::Scripts`: any statements with
  savepoints, the SQL engines; `OneWrite`: one write at a time where the
  server has them, MongoDB). The app, the UI and the agents ask these
  instead of checking which engine it is, and instead of reading
  `dialect().is_none()` as "no transactions": no SQL is a question about
  the language. An engine's quirks for agents (MySQL's executable comments,
  quotes that depend on `sql_mode`) are its `AgentConstraints`.
- **Driver** (the engine folder's `driver.rs` / `connect.rs` / `queries.rs`
  / `cells.rs`): the I/O. Every engine has the same functions with the
  same signatures; shared code (`run.rs`, `errors.rs`) calls only those,
  and reads errors as `ErrorFacts` (broken, no connection, TLS, the
  server's message, position, and what a check makes of it), so it never
  sees a driver's types. The three engines today use sqlx, through
  `via_sqlx.rs`; one with another driver (DuckDB's) writes its own
  `driver.rs`.

Dispatch is static, not trait objects. The generated `on_engine!(engine,
engine::queries::activity(self).await)` (and `on_pool!`, `on_session!`)
expands to a `match` over the engines whose arms bring each engine's module
in as `engine`, so calls stay static (no boxed futures for async). An
engine missing a function fails to compile, naming its module.

Outside `db/`, code doesn't name an engine except in tests. Not even to
say "every engine is built": `build.rs` sets the `every_engine` cfg when
each engine's feature is on, and passes it to the app's build script
through `links` metadata, so the lints allowed only with fewer engines
(`lib.rs`, `main.rs`) follow the folders.

### Adding an engine

1. A folder `db/<engine>/` with an `engine.toml` (`name`, `order`,
   `feature`) and that feature in both manifests: the core's
   `crates/podelis-core/Cargo.toml` (turning on its driver) and the
   root `Cargo.toml` (passing it on: `<engine> = ["podelis-core/<engine>"]`),
   in each one's `default` list (and in `crates/podelis-ai/Cargo.toml`,
   which passes them on only when it's built alone, and in CI's
   `engines` matrix, `.github/workflows/ci.yml`, to be built alone there),
   `mod.rs` (`Backend` and `SqlDialect` impls, `DriverPool`, `DriverConnection`,
   `DIALECT`, `cell`), `driver.rs`, `connect.rs`, `queries.rs`, `cells.rs`,
   `passwords.rs`, `agent_constraints.rs` and `db_tests.rs`, modelled on
   an existing one.
2. Build: `build.rs` adds it to `Engine`, `Engine::ALL`, `Pool` and
   `Session`; the compiler points at each function the new folder still
   lacks. Its driver code (`driver.rs`, `connect.rs`, `queries.rs`,
   `cells.rs`, `passwords.rs`, `db_tests.rs` and the driver types) is
   behind its feature: built
   without it, the engine keeps its dialect (`Engine::ALL`: SQL rules,
   lexing, plans) but leaves `Engine::BUILT`, `Pool`, `Session` and
   `on_driver!`, and connecting to it says the build lacks it. Shared code
   reaches drivers through `on_driver!`, dialects through `on_engine!`. Capabilities decide what the app offers, so unsupported features
   simply don't show.
3. Its tests: in its `db_tests.rs`, `live_params`, `own_live_db` and
   `TEST_SQL` (the compiler asks for them), then its own tests calling the
   shared helpers in `db/tests.rs` (and a `PODELIS_TEST_*` server in CI).
   The shared tests run over `Engine::BUILT` where they connect, and
   `Engine::ALL` for SQL rules (in `db/tests.rs`, `agents/`,
   `transfer/import.rs`, `transfer/diff.rs`, `agents/mcp.rs` and the app's), so they take it in on
   their own; tests that need a database always there use the file
   engine (`file_engine()`: SQLite, so a test using it says `#[cfg(feature = "sqlite")]`). Its own
   statements for agents are tested in its `agent_constraints.rs`.

### MongoDB

The first engine without SQL (`db/mongodb/`). Its **language**
(`language.rs`, built without its driver, like a dialect) is mongosh's
shape: `db.<collection>.<method>(…)` with `.sort()`, `.limit()`,
`.skip()`, `.projection()` chained, `db.getCollection("…")`, and
`db.runCommand({…})`; statements end at `;` or at a line starting a new
`db.`. It tells reads (`find`, `aggregate` without `$out`/`$merge`,
`countDocuments`…) from writes and schema changes by the method, and
flags `deleteMany({})`, `updateMany({})` and `drop()`.

Its **driver** (`driver.rs`) is the official `mongodb` crate: each call
maps to the driver's (`args.rs` reads the arguments as relaxed JSON with
the shell's `ObjectId()`, `ISODate()`, `NumberLong()`…). Documents become
rows: `_id` first, then each field as first seen, a nested value as JSON;
a change is its count. The catalog: the connection's database as the
schema, collections as tables, fields sampled from 100 documents, `_id`
the key; details are its indexes. Read-only refuses all but reads; a
cancel stops the call Podėlis waits on; what Podėlis can't read is a
syntax error before the server sees it (`check_statement`).

Its **transactions** are statements of Podėlis's own, as SQL's `BEGIN`
and `ROLLBACK` are: `db.startTransaction()`, `db.commitTransaction()`,
`db.abortTransaction()` (`QueryLanguage::transaction`); the driver then
runs every call with that transaction's driver session, and a standalone
server says it has none (they need a replica set). Its **plans**
(`plans.rs`): the `explain` command of a read, its winning plan's stages,
and the collections it reads whole (`COLLSCAN` with no `LIMIT`), for
`explain` and the guard on production. **Agents** go by the same rules
(`crate::agents`) by what its calls do (`QueryLanguage::verb`: the
method): one write a call, as each stands as it runs; a dry run in a
transaction; no sandbox (no savepoints).

**Not yet:** activity, editing in the grid, imports and exports as
statements; the AI's prompts say SQL.

### DuckDB

The first engine without sqlx (`db/duckdb/`): the `duckdb` crate, which
is sync, so each call runs on a blocking thread holding the connection,
and streamed rows come through a channel. Its results are Arrow batches,
shown with Arrow's own formatting (lists, structs, maps) and DuckDB's
type names (`cells.rs`). What's its own:

- **One instance per file in a process.** Two would each cache the file
  and write over each other, so another connection to an open file
  shares its instance (`connect.rs`). A read-only connection may share one
  that writes, and its driver runs only reads and transactions on it (not
  `SET`: many settings are the instance's); one that writes can't share a
  read-only instance, and says so.
- **Its plan is drawn in boxes.** Full scans are the boxes that say `Type:
  Sequential Scan`, a long table name wrapping over lines; a scan its
  filters narrow by the table's key isn't one (on a small table DuckDB
  scans rather than use the index), nor one a `STREAMING_LIMIT` stops.
  A filter outside a column's least and greatest plans as `EMPTY_RESULT`.
- **Names DuckDB keeps are quoted** (`at`, `order`: its `reserved` and
  `type_function` keywords), and it keeps no string lengths
  (`keeps_string_lengths`: `VARCHAR(120)` is `VARCHAR`).
- **Not yet:** a sandbox's copy (`copy_into`: DuckDB's needs the
  database's name, and it has no savepoints for the other way), its
  macros as routines, its plan notes.

## The gateway

`gateway/` is a separate process, `podelis gateway`: the one place for
AI models, the context they're shown, their tools and memory (the plan is
in the private planning notes). Clients talk to it; they don't call
models themselves. The process (protocol, server, client, its methods)
is the root crate's `src/gateway/`; what it serves is `podelis-ai`, a
library under it (`crates/podelis-ai/src/`), which the gateway (and the
app, for memory and models) names as `podelis_ai::…`.

```
src/gateway/
  protocol.rs   JSON-RPC 2.0, one message per line; requests, responses,
                and notifications the gateway pushes (`stopping`)
  server.rs     one gateway per config folder (a lock file held for the
                process's life), the socket (`gateway/gateway.sock`,
                0600 in a 0700 folder), connections, stopping when no
                client has been connected for `gateway_idle`, the call log
                (each line one write under a file lock: calls end at once)
  methods.rs    each method as a type (`Method`: its name, params and
                answer) and the notifications (`Note`); the server reads
                requests and clients read answers with them
  client.rs     connect and say hello, call (`request::<M>`, typed), and
                start the gateway when none answers (`connect_or_start`,
                `spawn_gateway`)
  command.rs    `podelis gateway [status | start | stop | models | key | test]`
  call.rs       what a method gets: the config folder, the caches, a
                `Notifier` (the only thing it may write to its client) and
                its call-log line
  caches.rs     what's kept between calls (schemas, memories, keys), swept
                on the server's tick when past its time
  source.rs     projects, saved connections and their schemas (one load
                at a time per connection), and a question's context
  ai.rs         `models` and `complete`, the model asked and its key
  ask.rs        `context` and `ask`: what may go to which model, and what's
                kept of the answer (the conversation is `podelis_ai::ask`)
  memory.rs     the `memory.*` methods: a project's facts
  ontology.rs   `ontology` and `ontology.import`: a database's ontology to
                read or export, and an edited file loaded back
  eval_snapshots.rs  the eval's schema snapshots, made from live databases
crates/podelis-ai/
  prompts/      what models are told, a Markdown file each (system prompts,
                the lookup tools' descriptions, the names check's feedback),
                compiled in by src/prompts.rs: one-pass {name}s, snapshot
                tests of each; its README says how to change one
crates/podelis-ai/src/
  ask.rs        asking a model for SQL (or what SQL does): the prompt, the
                conversation (lookups, unknown names sent back), the
                `FACT:` lines taken out of its note
  memory.rs     a project's facts ("thing, relation, value", who said it,
                confirmed or not) in `memory/<project-id>.db`, with an FTS5
                index and a database each (or every database); those about
                the question's tables (as the ontology reads their subjects)
                or matching its words are shown
  ontology/     a database's ontology (mod.rs: concepts, labels, relations,
                assertions, from the catalog and the facts; other names
                resolve like a table's own, confirmed ones only;
                `resolve_fact`: what only a table has, said of a word, is
                stale; SKOS Turtle);
                file.rs the YAML file to edit, plan.rs what loading it back
                changes, outline.rs the app's browser's sections
  migrations.rs a folder of SQL migrations read into facts, without a model:
                each table's history, comments above statements, COMMENT ON
  names.rs      a model's SQL checked against the schema: tables (CTE-aware,
                from `sql/scope.rs`) and, where every source is a real table,
                columns
  context.rs    what a model is shown of a database for a question: tables
                matched by name, column names and comments (stems too),
                their foreign-key neighbours, partitions as their parent,
                rendered within a budget (see "The context, in the
                field's terms")
  models/       the models: their `[[models]]` entries (config.rs, read
                by the app's settings), keys (the core's `db::keychain`,
                key_command, environment), retries
    anthropic.rs  Anthropic's Messages API, streamed
    openai.rs     OpenAI's Chat Completions format (GPT, Ollama, llama.cpp…)
    sse.rs        server-sent events, as both stream answers
```

The model clients are ours, on `reqwest`, rather than an SDK or a
multi-provider crate: the gateway decides what leaves the machine, so
every byte sent to a provider is in these files. `complete` streams the
answer back as `complete.delta` notifications (`{ id, text }`) before
its response, and the call log keeps the model's name and the tokens,
never the prompt or the answer.

`context` opens the saved connection read-only (as the app does: keychain
or password command), loads `catalog`, `links` and `comments`
(`Database::comments`: `COMMENT ON` in PostgreSQL, table and column
comments in MySQL, none in SQLite) and keeps them for five minutes per
connection. It reads `connections.toml` with `ConnectionStore::peek`,
which never moves an unreadable file aside as the app's load does.

The gateway's `caches::Caches` hold what's kept between calls: those
schemas, each project's memory connection (opened and set up once,
reopened after an error), and what models' `key_command`s printed (15
minutes; a key the provider refuses is dropped at once).

The app asks through the gateway too (`app/query_screen/ask.rs`): `Ctrl+K q` on a `-- ?`
comment in the editor (`question_at`) asks it, and elsewhere writes one to
type into; a task connects (starting the gateway if needed) and calls `ask`,
passing `ask.delta` notifications on as progress events; the SQL goes under
the question (`answer_under`, replacing an earlier `-- ↳` answer), or to the
end of the tab's editor when the question was deleted meanwhile
(`append_statement`, which ends a last statement left without `;`), and a refusal to share the schema becomes a
question (`ConfirmAction::ShareSchema`: `y` once, `a` always). The memory
window (`app/memory_view.rs`, `Ctrl+K y k`) lists, adds, confirms and
forgets facts through the same kind of gateway call.

Agents too: `podelis mcp` (`mcp::run`) is a bridge. It connects (starting
the gateway if needed), calls `mcp.open` with the project, the agent's
name and its folder, then copies bytes between its stdin/stdout and the
connection; the gateway hands that connection to `mcp::serve_on`, the
same rmcp server as before (tools, rules, approvals through files in
`agents/`, the log), until the agent goes or the gateway stops.

`ask` builds the context, refuses a model off this machine unless the
project's `share_schema` is `all` (or the call says `share_once`, which
`podelis ask` sends after asking you), asks for one query in a `sql`
block, checks its names with `names.rs`, and sends what's wrong back in
the same conversation, at most twice. A model with `tools` (a provider's,
by default) may first look up tables it wasn't shown: `podelis_ai::ask::converse` answers
its `find_tables` and `describe_table` calls from the same `Schema`
(`context::find`, `context::describe`; never rows), two rounds and eight
tables at most, then asks for the answer without more calls
(`no_more_calls`: `tool_choice` none). It returns the SQL, what the model
said and the names still unknown; it never runs anything. `FACT:` lines
at the end of the model's note (its assumptions) are taken out and kept
as facts that aren't confirmed, `source = "model:<name>"`. With `explain`
(the app's `Ctrl+K y y`), `question` is SQL: the same context is built for
it, the model is asked what it does instead, and its words come back
whole as `said` (no SQL taken out or checked, no facts kept); the app
shows them in a pop-over (`ask::show_explanation`).

The first request on a connection must be `hello`, with the client's
name and the protocol version (`PROTOCOL`); anything else, or another
version, is answered with an error and the connection closed. The call
log records the method and the outcome, never the parameters. A gateway
that crashed leaves its socket file behind; the next one holds the lock,
so it knows the file is stale and replaces it.

While a request runs, the connection is watched (`server::watched`): a
client gone drops the work (a model call stops, and stops costing), and
so does the gateway stopping. A client that only closed its sending side
(`printf … | socat`) isn't gone: once its input ends, the socket is
checked a few times a second for being closed for writing too. A
`config.toml` that doesn't parse is said as it is (`models` and `ask`
show the parse error), not taken for one without models.

### The context, in the field's terms

Writing SQL from a question is **text-to-SQL**, and choosing which
tables a model sees is its first step, **schema linking** (also *schema
pruning* or *selection*): a model shown the right few tables writes
better SQL than one shown all of them, and the whole catalog doesn't fit
anyway. As a whole it's **retrieval-augmented generation** (RAG): find
what's relevant, then let the model write from it; here what's found is
tables, not documents. Choosing everything a prompt holds is what's now
called *context engineering*. Each part of `context.rs` and the steps
around it has a name:

| Step | In the field | Here |
|---|---|---|
| Score tables by the question's words against names, columns and comments | **Lexical retrieval** (the family of TF-IDF and BM25), with **stemming** | Words split at `_` and case changes, plurals made singular, `-ed`/`-ing`/`-al` taken off (`rented`, `rental` → rent); names weigh most, then columns, then comments |
| Bring in what foreign keys join to them, linking tables first | **Join-path expansion** over the **schema graph** | Tables linking two chosen ones, or a chosen one and another neighbour (`rental` between `customer` and `inventory`), then single neighbours of tables matched by name |
| Partitions as their parent | Schema **normalisation** before linking | A PostgreSQL partition isn't a table of its own; its keys count as its parent's |
| A budget: 8 tables by words, 16 in all, ~4,000 tokens | **Context budgeting** | What's cut is counted and said |
| The team's facts ("revenue is payment.amount") | **External knowledge** or **evidence** (BIRD's term), a **business glossary** or **semantic layer** | Confirmed facts go with their tables, and a fact matching the question brings the tables it names |
| Names checked, what's wrong sent back up to twice (`names.rs`) | **Self-correction** with schema-grounded feedback (*self-debugging*) | Checked against the schema without running anything |
| Never rows | Research systems often show sample values (*value retrieval*) | Not done: rows are private, and text in them could steer a model |

**What it deliberately doesn't do,** though research systems do:
- **No embeddings** (similarity of meaning): they'd find `payment` for
  "revenue", but need an embedding model to send names to, an index to
  keep up to date, and give answers that can't be explained. Words and
  stems can be shown ("matches its name (rent)"), and the same question
  always picks the same tables.
- **No model choosing the tables** (a first call that reads the whole
  catalog, as DIN-SQL, C3 and CHESS do): that would send every table
  name to a provider and double the time, before the question is even
  asked.
- **No column values.**

**How good it is, measured:** `crates/podelis-ai/src/context_eval.rs` runs 26
questions over schema snapshots of Pagila, Sakila and Chinook, each with
the tables its SQL needs, and fails when recall (those tables chosen) or
precision (chosen tables used) drops under its floor. On 2026-11-01:
recall 100% on all three, precision 33–38%. Money words ("revenue",
"earned", "spent" → `amount`, `price`, `total`, `payment`) raised
Pagila's recall from 86%; ranking views lower and leaving out a second way
between tables joined already raised precision from 23–25%.

Its known limit is synonyms with no shared word and no money word ("our
best movies" for `film` by `rental` count). Facts in memory cover the ones a team names. The
plan for the rest is **agentic retrieval**: the model, given tools to
find and describe more tables, looks for itself in a loop (*ReAct*),
with this builder staying the first, cheap try. Agents
(`podelis mcp`) already work that way.

Sources:
- Spider, the benchmark that made text-to-SQL across many schemas a
  field: Yu et al., *Spider: A Large-Scale Human-Labeled Dataset for
  Complex and Cross-Domain Semantic Parsing and Text-to-SQL Task*, EMNLP
  2018.
- Schema linking as a step of its own: Wang et al., *RAT-SQL:
  Relation-Aware Schema Encoding and Linking for Text-to-SQL Parsers*,
  ACL 2020.
- Pruning the schema first: Li et al., *RESDSQL: Decoupling Schema
  Linking and Skeleton Parsing for Text-to-SQL*, AAAI 2023.
- With large models: Pourreza and Rafiei, *DIN-SQL: Decomposed
  In-Context Learning of Text-to-SQL with Self-Correction*, NeurIPS 2023;
  Dong et al., *C3: Zero-shot Text-to-SQL with ChatGPT*, 2023; Talaei et
  al., *CHESS: Contextual Harnessing for Efficient SQL Synthesis*, 2024.
- External knowledge and real, messy databases: Li et al., *Can LLM
  Already Serve as A Database Interface? A BIg Bench for Large-Scale
  Database Grounded Text-to-SQLs* (BIRD), NeurIPS 2023.
- Retrieval for generation: Lewis et al., *Retrieval-Augmented
  Generation for Knowledge-Intensive NLP Tasks*, NeurIPS 2020.
- Lexical retrieval: Robertson and Zaragoza, *The Probabilistic
  Relevance Framework: BM25 and Beyond*, 2009; stemming: Porter, *An
  algorithm for suffix stripping*, 1980.
- Self-correction: Chen et al., *Teaching Large Language Models to
  Self-Debug*, 2023.
- Tools in a loop: Yao et al., *ReAct: Synergizing Reasoning and Acting
  in Language Models*, ICLR 2023.

## SQL checks

Podėlis checks SQL before it is sent: syntax hints, lint warnings in the
editor, and a confirmation before risky statements.

### The pipeline

```
SQL text
   │
   ▼
parse::parse                      split with our lexer, parse each statement once
   │                              (sqlparser, the engine's dialect)
   ├── fails ──► analyze::syntax_hint      gentle hint, never blocks
   │             analyze::classify_words   keyword fallback for the risk check
   ▼
sqlparser AST
   │
   ├──► scope::lower ──► Scope tree        names each SELECT can see
   │                        │
   ├──► lint.rs: Lints visitor + scopes ──► findings { rule, message, span, risk }
   │                                            │
   │                       ┌────────────────────┴───────────────────┐
   │                       ▼                                        ▼
   │              lints: editor underline             lint::risk: confirmation
   │              (unless settings.lint is off)       before running (always)
   │
   ├──► analyze::classify_ast        Kind, and risks that come from the kind
   │                                 of statement (DROP, TRUNCATE, ALTER … DROP)
   └──► analyze::edit_source         which table a result can be edited in
```

Rules:

| Rule | Effect |
|---|---|
| `no-where` (UPDATE/DELETE) | underline, and confirmation |
| `null-compare` | underline |
| `not-in-null` | underline |
| `cross-join` (uses scopes) | underline |
| `limit-no-order` | underline |
| `pipes-or` (MySQL) | underline |
| TRUNCATE, DROP, and ALTER that drops a column, partition, constraint or index (in `classify_ast`; not `DROP DEFAULT` / `DROP NOT NULL`) | confirmation |

What holds it together:

- **The parser is `sqlparser`, not our own.** Dialect coverage is years of
  work.
- **Parse once.** `ParsedScript` holds each statement's text, its offset in
  the script and its tree (or the parse error). The editor's syntax hint and
  lint share one parse; `ParsedStatement::range` turns a node's span into
  script bytes in one place.
- **Failure is quiet.** `sqlparser` doesn't know every dialect feature, so a
  statement it can't parse gets a hint and no lint warnings, never false
  ones. The risk check falls back to keywords so dangerous SQL is still
  caught.
- **Positions are exact.** Warnings underline the node, not the line.
- **A rule is written once.** `no-where` is one rule whose finding carries a
  risk; the editor shows its message, and `analyze` asks for confirmation
  from its risk. Risks only count when the statement runs: `EXPLAIN DELETE …`
  needs no confirmation, `EXPLAIN ANALYZE DELETE …` does. Because the rules
  walk the whole tree, a `DELETE` without `WHERE` inside a CTE is confirmed
  too.

### Dialects

Each database speaks its own SQL. The differences come at three levels, and
each is handled in a different place.

#### Syntax: what text is valid

Backticks (MySQL), `$$` bodies (PostgreSQL), `LIMIT 5, 10` (MySQL),
`RETURNING`, `ON CONFLICT`. **The parser handles this.**

In `sqlparser` a dialect isn't a separate parser: there is one parser, and
the dialect is a trait of switches (about 140 `supports_*` methods) and hooks
for quoting and precedence. Podėlis picks it per connection:
`SqlDialect::parser()` in each engine's `mod.rs` returns `PostgreSqlDialect`,
`MySqlDialect` or `SQLiteDialect`. Our own lexer in `sql/mod.rs` makes the same
per-engine choices through `LexerRules`, so statement splitting gets dollar
quotes and backticks right even when `sqlparser` gives up.

**There is one tree for all dialects.** `Statement` and `Expr` are a
superset; some variants only come from one dialect
(`LimitClause::OffsetCommaLimit` is MySQL's `LIMIT a, b`). Because of this,
most rules don't need to know the database: a `DELETE` without `WHERE` looks
the same in all three.

#### Meaning: same text, different result

The parser can't handle this level. The tree records how `sqlparser` read
the text, which isn't always what the server will do. In MySQL mode,
`'a' || 'b'` still becomes `BinaryOperator::StringConcat`, but MySQL (without
`PIPES_AS_CONCAT`) treats `||` as logical OR. Other examples:

- **Name case:** PostgreSQL lowercases unquoted names; MySQL table names
  depend on the platform and `lower_case_table_names`; SQLite ignores case.
- **Double quotes:** a string literal in MySQL (without `ANSI_QUOTES`); in
  SQLite, a double-quoted name that matches no column quietly becomes a
  string; an identifier in PostgreSQL.
- **Text comparison:** MySQL's usual collations ignore case, so
  `'a' = 'A'` is true; in PostgreSQL it is false.
- **Types:** SQLite stores `'abc'` in an `INTEGER` column unless the table is
  `STRICT`.

**Dialect rules handle this level**: a rule sees a node and asks the dialect
what it means.

#### Version and settings: what this server accepts

MySQL's `sql_mode`, MariaDB versus MySQL (both use `MySqlDialect`; MariaDB
has `RETURNING` and sequences, MySQL doesn't), the SQLite version,
PostgreSQL extensions. Neither the parser nor the rules can know these.
**The server decides.** Podėlis asks it when that is safe
(`server_syntax_hint` in `app/query_screen/editor/lint.rs`) and uses the local parser
otherwise.

Settings that change *meaning* can be read, though. Podėlis reads MySQL's
`@@SESSION.sql_mode` when it connects and again whenever the catalog
reloads (which happens after a `SET`), keeps it on the `Database`, and
passes it to the rules: `SqlDialect::pipes_are_or(sql_mode)`. Facts that
depend on settings take them as arguments; facts that don't stay plain
methods.

A lesson from the live tests: the driver can change settings too. sqlx
adds `PIPES_AS_CONCAT` to every MySQL session by default, so in Podėlis
`||` concatenated while the `mysql` client and most applications get a
logical OR. Podėlis now turns that off (`pipes_as_concat(false)` in
`db/mysql/connect.rs`), so a session starts with the server's own mode.

That is why `sqlparser`'s answer is only a hint. Its dialects are
approximations: it rejects some valid SQL and accepts some invalid SQL, so
staying quiet when it fails is the correct response.

#### Where dialect rules live

**The facts go in the engine folders; the rules go in `sql/lint.rs`.**

```rust
// db/dialect.rs: the question, with a default
pub trait SqlDialect: Backend {
    …
    /// `||` is logical OR, not string concatenation, under `sql_mode`.
    fn pipes_are_or(&self, _sql_mode: &str) -> bool { false }
}

// db/mysql/mod.rs: the fact about MySQL
fn pipes_are_or(&self, sql_mode: &str) -> bool {
    !sql_mode.split(',').any(|m| m.trim().eq_ignore_ascii_case("PIPES_AS_CONCAT"))
}

// lint.rs: the rule, written once
Expr::BinaryOp { op: BinaryOperator::StringConcat, .. } if self.pipes_are_or => {
    self.add("pipes-or", "|| means OR in MySQL, not concatenation: use CONCAT()", expr.span());
}
```

Why not whole rules per engine folder:

- **Most traps apply to more than one database.** Double quotes as strings
  affect MySQL and SQLite; name case is one question with three answers.
  Rules in folders would be copied; facts are answered once per engine.
- **Layers stay apart.** Engine folders never look at the syntax tree; their
  only contact with `sqlparser` is `parser()`. `Dialect` is "what differs in
  SQL text, with no I/O" (see "Databases" above), and a fact like
  `pipes_are_or()` fits that. Tree-walking rules don't.
- **It matches the rest of the code**, which asks `engine.dialect()` and
  `engine.capabilities()` questions instead of matching on the engine.
- **All rules in one place**, each tested against all three engines side by
  side.

Revisit this if one engine gathers many checks of its own (say ten
PostgreSQL-only rules): a `db/postgres/lint.rs` that adds to the shared
visitor would then be reasonable.

### Decisions

Things the usual "build a SQL linter" advice suggests that Podėlis won't do,
and why:

- **No hand-written parser and no full copy of `sqlparser`'s tree.** A copy
  would break on every upgrade; lowering to scopes (`scope.rs`) keeps only
  what the rules need.
- **No `SELECT *` rule.** It's valid and it's what people type at a prompt.
  Rules here catch SQL that probably doesn't do what was meant.
- **No performance guesses** ("missing index", "sequential scan"). Guessing
  from text is often wrong; `EXPLAIN` gives the planner's real answer and
  Podėlis already shows it.
- **No custom rule language.** It's a second product (language, config,
  docs) and only pays off when users need rules nobody anticipated.
- **Rule names, not codes.** `no-where` says what it is; `L002` needs a
  lookup.
- **One visitor, not one struct per rule**, until the visitor gets hard to
  read or rules need switching on and off one at a time.
- **Dialect rules are ordinary rules in `lint.rs`** that ask the dialect;
  the facts they ask about live in the engine folders (see "Where dialect
  rules live"). `pipes-or` is the first; add more as real traps turn up.

## Tests

- Unit tests next to the code; app behaviour in `app/tests/` and drawing in
  `ui/tests/` (a file per topic, shared helpers in their `mod.rs`), with
  insta snapshots in `testdata/snapshots/`.
- The command line from outside, the built program run as a script would
  (`tests/cli.rs`): formats, a script's result sets, stdin, `--limit`,
  exit codes, `--help`.
- Live-database tests in `db/tests.rs` and each engine's `db_tests.rs` run against real PostgreSQL and MySQL
  when `PODELIS_TEST_PG_PORT` / `PODELIS_TEST_MYSQL_PORT` are set; SQLite
  always runs.
- Property tests throw random input at what handles what the user types:
  the core's (`crates/podelis-core/tests/properties.rs`: SQL-ish text at the
  lexer, splitter, formatter, analyzer, completion, parameters) through its
  public API, and the app's beside their code (the editor's random edits,
  the library's search).
- `scripts/check.sh` runs formatting, clippy (pedantic, warnings as errors),
  all tests and cargo-deny; the git pre-push hook runs it.
