# Changelog

What changed in each release of Podėlis, newest first. Drafted from the
commits by [git-cliff](https://git-cliff.org) (`cliff.toml`), then edited.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Security

- Ids that name files are checked when read back: an agent's request for approval only if its id stays in its folder (letters, digits, `-`, `_` and `.`, not starting with `.`) and matches its file's name, and a project in `connections.toml` only without `/` or `\` and not starting with `.` (a project id `../x` would have put its history, tabs and library outside their folders, and deleting the project removed files there). A project that can't be read is left in the file as it is and said, and the others load: it no longer fails the whole file. Only something writing files as the user could make one.
- Agents' dry runs on MySQL: a write to another database's MyISAM or MEMORY table (`UPDATE archive.log …`) stayed while the agent was told nothing changed; only the connection's own database was checked. Now a server with such a table in any database refuses agents' writes, naming the tables. Affected: 0.8.1 and earlier.
- What a model assumed, and the names check's notes, are kept on one comment line each: a line break in a model's words could end the `--` comment and leave the rest as SQL under the answer (not run until you ran it).
- Files written atomically (connections, library, history, the ontology to edit) are the user's alone from the moment they're created, not only after.

### Added

- A key the AI provider refuses opens a window saying how to set a new one (`podelis gateway key <model>`; `y` copies the command), not only a line in the status bar.
- The status bar's key hints are clicked to run what they say; on a narrow bar the ones that don't fit are `⋯ +N`, whose menu, above the bar, lists them with their keys.
- Stepping through the queries run (Alt+↑ / Alt+↓) says which one of how many, when it ran and on which connection; F3 then opens the library's History on it.
- The library copies: `Ctrl+C` copies the selected query's SQL, or the part of its preview (under the list) picked with a mouse drag.
- History keeps which connection ran each query: the library's History tab has Connection and When columns (`—` for runs from before), its title names the project, the search finds by it, and `Enter` opens the query in a tab on that connection while it's open (an empty tab it was opened from gives way). One that isn't open: the query opens on the current connection, and the status says so. In a narrow window the columns narrow, then go, so the query keeps its room. Older history files read as before; older versions read the new ones.
- `Ctrl+L` draws the whole screen again, on every screen: after the terminal cleared it (Cmd+K on a Mac is the terminal's *Clear*, not Ctrl+K) or something wrote over it.
- `Ctrl+K r e` opens the export form from any pane (as `e` in the results), and Export is in Ctrl+K's letters.
- Ctrl+K's window takes the mouse: a click on a tab shows it, on an item runs it (a group opens), outside closes; the wheel moves.
- The list of every command (`Ctrl+K /`) says where each is in Ctrl+K's window: its tab, and group (*Query › AI*).
- A command reached without its key (a click, a menu item, the palette) says its key once in the status bar, until the next key or click. The commands run from the palette, menus and Ctrl+K's letters are kept like a shell's history: the palette lists them first, newest at the top (marked `↺`), so `Ctrl+K /` then `Enter` runs the last one again; kept between sessions (names only, never SQL).
- Everything on screen has a key, shown with it: `w` in the results goes to the statement a result or plan was made for (a click on the line above it did only that; on a failed run's error, to where it failed); `r` lists the other results; `Ctrl+K p l` / `Ctrl+K t o` open the top bar's project and connection lists; `Ctrl+K y a` the agents' activity; `Ctrl+K r w` watch; `Ctrl+K r c` then `c` / `r` / `s` / `o` compares the schema or rows with another connection, saves a snapshot or compares with one; `Ctrl+K e s` saves the statement to the library; `Ctrl+D` in the tab list (`Ctrl+K g`) closes the tab selected, as a middle click does. `export ▾` and `menu ▾` show their keys where there's room. A test fails when a command has no key.
- MySQL's navigator lists the collations the database uses (its default, its tables' and columns'), `d` saying the character set and what uses each, and the server's accounts (`user@host`, where `mysql.user` may be read), `d` showing their grants. A generated column says `virtual` or `stored` after its type, on PostgreSQL too.
- MESSAGES: several messages are selected with Shift+↑/↓, a drag, or Shift+click; `y` copies them, each with its time.
- An earlier result can be looked at while a query runs (`,` `.` or a click on its number); the query's own result is shown again when it comes.
- The running-queries window shows who a MySQL session waits for, as it did on PostgreSQL: a row another transaction changed (InnoDB's lock waits) and, on MySQL 8, a table an `ALTER TABLE` waits to have to itself.
- The server's load (`Ctrl+K s l`) lists the statements that took longest over all their runs, with how many runs, the time each took on average and the rows: from `pg_stat_statements` where it's installed, and MySQL's statement digests (`performance_schema`, on by default, though not on MariaDB). Where they aren't kept, it says why.
- PostgreSQL: aggregates and range types are listed in the navigator with the functions and types, `d` showing each as a `CREATE AGGREGATE` or `CREATE TYPE … AS RANGE`. A test now checks every kind of object the server's catalog has, so one a new version adds fails it until the navigator knows it.
- `Alt+R` checks the connection now and reconnects a lost one, from any pane; the results' menu lists it too.
- Another database on the same server for a tab: `D` in the navigator, a click on its database line, or `Ctrl+K` "Databases…" lists the server's databases to search; the one picked opens as the tab's connection with that database (a reconnect keeps it; other tabs stay on theirs). A connection with no database set is no longer stuck with the server's default.
- A lost connection shows `×` in the status bar.
- Each database's ontology: its tables, views, columns and keys, with what the project's memory says of them, as one graph. `Ctrl+K y k` on a saved connection shows it by table, column and term, with a model's suggestions and stale facts apart; `a` on a line adds a fact about it.
- `E` there opens it in your editor (`$VISUAL`, `$EDITOR`, else `vi`) as YAML; when you close it, Podėlis lists what loading it back would change (added, confirmed, moved, forgotten) and changes nothing until you've scrolled through it and pressed `y`. Edits that don't load are kept, to open again.
- `podelis ontology <connection>` shows it; `turtle` writes it as SKOS Turtle for RDF tools; `export [file]` writes the YAML; `import <file>` loads an edited one back, after asking (`-y` not to).
- Facts are about one database or every database in the project: added from a connection, about its database; `p` in the window moves one between the two. A model is shown only those about the database it's asked about, and those about every one.
- Questions in the editor: a comment that starts with `?` (`-- ? revenue per city`, `--?`, or a block `/*? … */` over several lines) is a question. `Ctrl+K q` on it writes the model's SQL right under it, after `-- ↳ <model>`; asked again, that answer is replaced. Elsewhere `Ctrl+K q` starts one. Questions are drawn in the accent colour. On MongoDB they're `// ?` comments.
- The sandbox and rollback-only refuse a statement that writes a MySQL table a rollback can't undo (MyISAM, MEMORY), naming it: the write would stay. A bare name counts in any database (`USE` may have moved the session); `shop.audit` is that database's alone.
- The export form's file name can be edited: it starts as the whole path of a new name (with its time), follows the format until you change it, takes a paste, and goes where exports go if it has no folder (`~/` is your home). The form widens to show it whole; a file that's there already isn't written over.
- `d` on a table lists its foreign keys on their own (column → table.column), as well as by the arrows beside the columns; after a stored `CREATE TABLE` too, in comments.
- While a query has run 20 s, PostgreSQL and MySQL are asked now and then whether its session still runs it. A session that's gone, or that has waited for a statement all along, means the link dropped without a word; so does a server that doesn't answer at all. It's said (with the top bar's "connection lost"), and Esc then stops waiting at once, the next run reconnecting. It isn't stopped by itself: behind a pooler in transaction mode the session the server lists may not be the one running it.

### Changed

- Keys in groups. `Ctrl+W`, then a key, is for the panes, as Neovim's windows: `w` / `W` next and previous, `h` `j` `k` `l` by direction, `p` the pane before, `z` zoom, `n` the navigator, `+ -` and `< >` the borders, `=` the sizes as they started; from any pane, also while typing in the editor. Ctrl+K's letters used less are in groups named by their first letter: `t` tab (`t c` closes it, `t r` renames, `t o` its connection), `x` transaction (`x c` commit, `x r` rollback, `x x` the mode), `c` connection (`c o`, `c l`, `c d`), `p` project (`p p`, `p l`), `e` editor (`e f` format, `e -` comment, `e v`, `e b`, `e i`, `e s`, `e w`), `r` results (`r e` export, `r c` compare, `r w` watch); `s` server and `y` AI as before. No capitals after Ctrl+K any more. A key set in config.toml's `[keys]` works as before.
- `Tab` in the editor never leaves it: after a word it completes, as before; anywhere else it indents (to the next stop of four, or the selected lines four in), and `Shift+Tab` takes them back out. `Esc` then `Tab` no longer moves on, and `Tab` doesn't go round the panes in the results or the navigator either: `Ctrl+W w` does. `Ctrl+W` no longer closes the tab (`Ctrl+K t c`), and `Ctrl+↑↓←→` no longer move the borders (`Ctrl+W + - < >`). While `Ctrl+W` waits, a prefix menu lists its keys (a click or a popup ends the wait), as it does for a Ctrl+K group (`Ctrl+K e`, then the pause or `?`), instead of the whole window (there `Enter`, the arrows and `Backspace` do nothing); a key in `[keys]` that takes `Ctrl+W` or `Ctrl+K` from the keys after it is reported at startup.
- Menus without `…`: Ctrl+K's groups are marked `►`, and a key waiting for the next shows bare (`^K s`).
- The transaction is in the status bar, after the connection it belongs to, instead of the editor's footer: the mode (`Transaction: auto-commit`, a click picks another; its key, `^K x  transaction`, is with the key hints), and an open or failed transaction with its keys, seen whatever pane is shown or zoomed. The idle mode gives way under 80 columns and beside a message it would cut.
- Comparing is one key: `Ctrl+K C` compares the query's rows with another connection (it was `Ctrl+K C r`). The schema is compared from the search (Ctrl+K `/`, "compare"), no longer with a key of its own (`Ctrl+K C c`).
- Comparing rows with another connection: the `diff` column and its tags (`≠ here`, `+ there`…) are in the interface's language (`skirtumas`, `≠ čia`, `+ ten` in Lithuanian).
- The navigator's related tables (`f`) say each foreign key as the join it makes, `Invoice.CustomerId → Customer.CustomerId`, the arrows lined up, only the table's own (no longer a second step through its neighbours), with headings in the interface's language; the table's name isn't repeated under the title. Agents still get the plain list.
- **One key per command.** Running stays on `F5` / `F6` / `F7`, most of the rest are Ctrl+K letters, which every terminal sends (F-keys need `fn` on a Mac). Gone: `Ctrl+Enter` / `Alt+Enter` (run: `F5`), `Ctrl+K e` (explain: `F7`), `F2` (`Ctrl+K n`), `F3` (`Ctrl+K l`), `F4` (`Ctrl+K t`), `F8` / `Shift+F8` (`Ctrl+K c` / `Ctrl+K r`), `F9` (`Ctrl+K f`), `F10` / `Shift+F10` (`Ctrl+K m`), `F12` / `Shift+F12` (`Ctrl+K z` / `Ctrl+K b`), `Shift+F7` (`Ctrl+K a`), `Ctrl+O` (`Ctrl+K o`), `Ctrl+D` (`Ctrl+K d`), `Ctrl+E` (`Ctrl+K i`), `Ctrl+PageUp` / `Ctrl+PageDown` (`Ctrl+K [` / `]`), `Alt+1…9` / `Alt+0` (`Ctrl+K 1…9` / `0`), `Alt+/` and `Ctrl+/` (`Ctrl+K -`), `Ctrl+K y q` (`Ctrl+K q`). In the results `v` (`Enter` shows a value or a message) and `E` (`e` exports); in the tab list `Ctrl+W` (`Ctrl+D` closes the one selected); a value, the activity, agents and memory windows close with `Esc` only; on the projects and connections screens `Tab` / `Shift+Tab` move between the panes (not `←` `→` `h` `l`, nor `e` to edit). Lists and windows move with the arrows, `PgUp`/`PgDn` and `Home`/`End` only (not `j` `k` `h` `l` `g` `G`); every key is `F1` (not `?`, nor `Ctrl+K ?`, which shows Ctrl+K's menu); `Ctrl+Q` quits (`Ctrl+C` no longer does on the projects and connections screens). Checking the connection stays `Alt+R`. A key can be set back in `config.toml`'s `[keys]`.
- On macOS keys with Alt are shown with ⌥, as the keyboard names it (`⌥ R`, `⌥ ↑↓`), a space after ⌥ to read it apart from the key: in the footer, the keys list, menus, Ctrl+K's window and messages.
- Back and forward through the queries run is `Alt+↑` / `Alt+↓` (`⌥↑` / `⌥↓` on macOS), instead of `Ctrl+P` / `Ctrl+N`; the editor's footer says `Alt+↑↓  query history` (it said `^P  history`). A `history_prev` / `history_next` in `[keys]` still sets them.
- A click, a menu item or the palette no longer adds “<key> …, next time” to the footer: doing something with the mouse ends the same as with its key (clicking the plan's tab said `3  Show the plan, next time`).
- The library (`Ctrl+K l`, `F3`) has two tabs, Saved and History, instead of saved queries and past runs in one list: it opens on Saved (on History while nothing's saved), `[` / `]` (as in the results) or a click switches with the search kept, and each tab says how many it finds. History's keys line drops rename and delete, which only saved queries have.
- `/` in Ctrl+K's window filters in the window, under its tabs and in the same place, instead of opening a list of its own; `Esc` goes back to the tab.
- Lithuanian: the transaction modes agree with *transakcija*: *automatinė*, *rankinė*, *visada atšaukiama*; the connection form's label is *Transakcija*.
- The editor's footer shows only the current transaction mode, not all four: `Transaction: auto-commit ▾ ^K x`, plain when it's auto-commit and orange otherwise. A click on it opens the mode list, which explains each, instead of stepping to the next mode unseen.
- `e`, `J` and `i` in the results no longer write the rows to a CSV, JSON or SQL file at once, without asking: one Shift from `E`, they were easy to press by mistake. Every export goes through the form, which `e` now opens (as `E` still does, and `Ctrl+K E` from any pane); it starts from the last choice, so the same export again is `e`, `Enter`. `J` and `i` do nothing.
- Ctrl+K's window is the menu: after the pause (or at once by `Ctrl+K m`, `F10`, `Shift+F10`, `m` in the results and navigator) it has tabs — Keys (every letter, as before), Query, Edit, Results, Schema, Tabs, Connection, View — each its commands in named groups, those run lately first, each with its Ctrl+K letter and its other key. In the window a letter is its Ctrl+K letter only; a command without one is picked with the arrows and `Enter`. Groups (`y` AI, `s` server, `C` compare) open beside it. What doesn't apply is dimmed and the line under the list says why. It opens in one place whatever the pane: the pane menus that opened under the cursor or a row are now only for a right-click, at the pointer. No key changed.
- A right-click's menu is made from its pane's tab in Ctrl+K's window, in the same groups and order, so the two never list different things; a long one scrolls.
- With every hint shown, the status bar leaves out F5, F6 and F7 in the editor when the editor's own bar shows them, and offers F5 only in the editor (where it runs). The results and navigator no longer show `F1 keys` with every hint, and no footer says `^K commands` or `TAB next pane`: Ctrl+K and Tab are the keys to learn, not to be reminded of. F1 still works.
- In menus the AI commands have short names (*Ask AI to write the SQL…*).
- Ctrl+K's window opens on the focused pane's tab, after the pause too (every item shows its letter; Keys is a `Tab` away), and a group's letter (`s`, `y`, `C`) shows the tab that holds it, the group open beside it. On the Keys tab `↑` `↓` and `Enter` no longer start a search (`/` does), and `Esc` in a search started from the window goes back to the window instead of closing it. The window opens with nothing picked, so `Enter` on it searches, as `Ctrl+K Enter` always has, and never runs what comes first on the tab (Run, or a Commit run lately); the first `↓` picks. `m` in the results and the navigator, the `m menu` hints and the results' `menu ▾` are gone: `Ctrl+K` is the way to every command, `F10` shows it at once.
- Nothing in Ctrl+K's window is cut off: a long description is named by its start (*Tabs*, *Open connections*) and said whole, wrapped, under the list; the window is as wide as its longest line, up to the screen's.
- Editor tabs show their name alone, bright on the active tab and dim on the others: no `SQL` label (orange while the tab wasn't in the library).
- `F1` is the key for every key, shown so in every footer (`?` still works where it isn't typed).
- The results have a menu for each tab, with only what that tab's keys do, so each item shows its key (*Show the whole message* had none over an empty result). A menu opened with its key (`m`, `F10`) opens by what it acts on: under the editor's cursor, the navigator's item or the selected row; the results' menu without rows opened in the navigator's corner. The navigator has its own menu before its tables are there too (it showed the editor's).
- The status bar says `Alt+R` checks a lost connection while it's lost. A query given up on (Esc twice) or one whose connection dropped keeps saying it may have run on the server after `Alt+R` finds the server answering, but no longer in red: it says the server answers again, then what happened before.
- The top bar says `project: shop · connection: prod`, without the ▼ marks (a click still opens each list).
- The editor's footer shows the transaction-mode picker's key (`^K x`) after the modes instead of a `?`, which looked like a key and did nothing when pressed.
- Quieter chrome: tables in the navigator are marked with a dim `+` when closed and `−` when open instead of ▶/▼ (views keep ◇), and the Run button no longer has a ▶.
- `d` on a table (or one of its columns or indexes) shows its overview as before; `c` there shows it as the server writes it, and `c` again goes back. On MySQL that's `SHOW CREATE TABLE`; on PostgreSQL a `CREATE TABLE` written from the server's own functions, every name qualified, with identity columns (their sequence's options), generated and default columns, collations, every constraint whole (a foreign key with ON DELETE, ON UPDATE, DEFERRABLE; 18's named, NO INHERIT and NOT VALID NOT NULLs), the access method, storage parameters and tablespace, then the indexes and triggers no constraint made, replica identity, row-level security and its policies, and comments (on the table, its columns, constraints, indexes and triggers). A partition is written `PARTITION OF` its parent, a child `INHERITS`, a typed table `OF` its type, a foreign table with its server and options, a temporary table `TEMPORARY` (`pg_temp.` after). The server gives up on it after 5 s behind a lock; if it fails, the overview stays and why is said.
- Foreign keys carry their ON DELETE and ON UPDATE everywhere: the navigator, agents, schema compare (a changed rule is one change). On MySQL, RESTRICT is its NO ACTION, so it isn't said on every key.
- Each connection's session is owned by a task of its own (an actor), which runs what's asked of the session in turn. Nothing on screen changes.
- A connection's supervisor reports what happened to it (it answers, it's lost and why, its session was reopened, it's closed), and that's what the status bar and the tabs show: the app no longer decides a connection is lost from the words of an error message.
- A connection is kept by its supervisor: with the heartbeat on it checks an idle connection (a hidden tab's too); a lost one it checks again by itself at growing waits (5 s, doubling to a minute, a little jittered), reconnecting unless a transaction is open, and after five failed checks it pauses ("paused after 5 tries · Alt+R tries again") rather than trying for hours. Alt+R checks at once and ends a pause.
- After a reconnect, the message says by name what the old session had that the new one hasn't: its database (`USE`), `SET` settings and `@variables`, `SET ROLE`, `LISTEN`, temporary tables, prepared statements; instead of "session settings were reset". None of it is run again on the new session (set it again if you need it): replaying it could change server-wide settings, bring back what a rollback undid, or set what never ran. A lost connection with a transaction open is never reopened by the checks.
- Nothing you run is run again by itself after a reconnect, a read neither (one can write, `nextval()`, and the new session may have another database or search path): one sent on a session given up on says it wasn't sent; one whose connection dropped while it ran says whether it ran isn't known, to check before running it again. Before, a read was run again on the new session.
- With a transaction open, a check that finds the session ended (a restart, a kill) reopens it, and says the transaction was lost: it was gone on the server already, and checking it couldn't bring the connection back before. A connection that doesn't answer at all is still left be while its transaction is open.
- A result whose connection breaks while its rows are read opens a new session at once, and says so; the next query runs as it is.
- A query's time limit counts from when it has the session, not while it waits for its turn: its cancel can no longer stop the query before it, nor can it run after saying it timed out.
- A session the connection's checks reopened (nothing running) isn't one a run lands on unsaid: the first run after it says it wasn't sent, unless the reconnect was said already. A run that succeeds on a new session says the transaction it lost with its result, as an error.
- The connection check asks the server with the protocol's ping, not a `SELECT 1`, so it leaves MySQL's `SHOW WARNINGS`, `ROW_COUNT()` and `FOUND_ROWS()` as the last run left them.
- A lost connection is tried again at 5, 10, 20, 40 and 60 s, then paused (the first two waits were both 5 s). MySQL's `SET autocommit = 0` and SQLite's `SAVEPOINT` count as opening a transaction, so a check doesn't reopen a session under one.
- Closing a connection (a project switch, the last tab on it gone) no longer waits behind what runs on it: the server is asked to stop the query, and nothing queued is run.
- A grid edit saves only if the cell still has the value shown: changed by someone else since, nothing is overwritten, and it says so (rerun to see it as it is now). JSON, XML, float and geometry columns are compared by their key alone, as before.
- Each export claims its own file: a name already taken (another export in the same second, a file put there since) gets `-2`, `-3`…; a failed or stopped export removes only its own file, and a kept `.partial` one never replaces another.
- Switching a connected tab to another saved connection (Enter in the connections) opens the new one first, in the background, and swaps the tab only once it's open; one that doesn't open leaves the tab on its connection and says why (it used to let go of the old one first).
- Picking a connection (Ctrl+O, the connections pane): `Enter` makes it this tab's (one already open in another tab is joined; not while this tab has a transaction open), `t` opens it in a new tab. It used to open in a new tab whenever this one was connected, so switching from stage to prod left the tabs behind.
- The top bar names the project and the tab's connection, each a drop-down: only the projects to switch to, or only the project's connections for this tab (the projects window is `Ctrl+K p`, the connections `Ctrl+O`, the databases `D`; a project with none saved says which key adds one). With tabs on more than one connection, each tab says its.
- The query over a result fades out over a dozen characters, gently at first, and is as quiet as the tabs' names (it competed with the rows).
- The mark in the top bar is the name and version, centred, without `>_`.
- Ctrl+K's menu shows its letters as key caps, apart from what they do in any theme.
- "Rename this project…" is in Ctrl+K's list; the projects screen says it renames (`r`) and deletes (`d`).
- Each connection says where it stands, in words where it isn't simply working: `checking…` until something answered on it (its tables, a check, a query), `tables didn't load`, `connection lost`, `<name> didn't reconnect`, `reconnecting…`; the navigator says the same (with the reason, and how to try again) and is never blank. Connections being reopened have their place from the start, each answer matched to its connection and attempt rather than by name.
- Connection errors are said in plain words, not the libraries' (`invalid peer certificate: UnknownIssuer`, `pool timed out while waiting for an open connection`, `unexpected response from SSLRequest: 0x48 (sqlx_postgres::…)`, the resolver's `nodename nor servname provided`): the certificate isn't signed by an authority this computer trusts, is for another host name or has expired; the server doesn't offer TLS; no such host; no answer in time; the connection was cut; another protocol on the port. A refused certificate is no longer said as "can't reach" (the server answered). The libraries' own words go to `connections.log`.
- What happens to connections (opening, reopening, failing with the libraries' own words, the tables loading or not, checks finding one lost or back) is kept in `connections.log` in the config folder; `podelis doctor` shows its last lines. It's yours alone (mode 600), with passwords in URLs and settings, and what a failing password command printed, left out; `connection_log = false` in config.toml keeps none.
- A lost connection is tried again less often the longer it stays lost (5 s, doubling to a minute) and the status bar says when (`trying again in 12 s`); a key still checks it at once. With the heartbeat on, the other tabs' connections are checked too, and the tab list (`Ctrl+K g`, `Ctrl+K j`) says how each is (lost, reconnecting, didn't reconnect, tables didn't load).
- A reconnect that lost an open transaction says so (`the open transaction was lost: its changes weren't committed`), in the error's colour and in MESSAGES.
- `F5`, `F6`, `F7`, undo, redo, find, the history and completion work while the editor has the keys only: in the navigator or the results they no longer act on the editor's text.
- A saved query that changed is shown by its name underlined in orange (and *edited* in `Ctrl+K`'s tabs), not a `!`.
- The ask pop-up is gone: questions are asked in the editor.
- Messages that also show on MongoDB say query, not SQL (tab search, the agents' log, the library's search, diagnostics, editing and following rows, the normal mode's help).
- The memory window's messages are in Lithuanian too.
- The review and the sandbox count only your statements, not the `BEGIN` and savepoints Podėlis adds.
- The footer's keys are at its right edge, with `^K commands`, rather than in the middle.
- An ontology file that doesn't say when it was exported (its `exported:` line taken out, or written by hand) forgets nothing it lacks, and the plan says so: what it lacks can't be told from what was added since. Export it again to remove facts.
- The gateway's methods are types that the gateway, the app and the command line share, so a field one side renames no longer quietly reads as nothing on the other. What's sent is unchanged (protocol 2). A key that has expired, and a schema past its five minutes, leave the gateway's memory once they're past their time, not only when they're next asked for. Two questions about one connection at once read its catalog once.
- A result's statement row says `l: 8–14` for its lines (it was `lines 8–14`), and a statement too long for the row fades into the background before its `…`.
- In the navigator's filter, Tab stops the typing and keeps the filter and the table picked, so `d`, `s`, `a` and `f` act on it at once; clearing the filter keeps the table picked rather than going back to the top.

### Removed

- Schema snapshots (`Ctrl+K C s` / `Ctrl+K C o`): saving a schema to compare with later. Files saved before stay in `snapshots/` in the config folder, unread.

### Fixed

- A step back right after a run went to the query just run (already in the editor), so the first press seemed to do nothing; it now goes to the one before.
- The library renames with `Ctrl+R` instead of `F4`, which a Mac's system can take (Launchpad, Spotlight); on a history row, which can't be renamed, it says to open and save it instead of doing nothing.
- The text view (`Enter` on a value, a message…) offers `↑↓` to scroll only when there's more than it shows: on a value that fits, the arrows did nothing.
- The results filter is a field to type in, at least 30 characters wide (as much as the tabs leave), not just the letters typed so far; longer text scrolls with its cursor.
- The export form's file name stays inside the form in Lithuanian (its label is wider): a long name is cut at its start with `…`, and the cursor shows and scrolls it while it's edited. The labels line up.
- Behind ProxySQL a long query said, after 20 s, "the server didn't take the cancel" and that the connection looked lost, with nothing wrong and no cancel asked: the check of its session looked for ProxySQL's session number among the MySQL server's sessions (another session there, or none). Behind ProxySQL the server is still asked, so one that stops answering is still said, but its sessions aren't searched for this one. Where a check does find the session gone, the running query's line says the connection looks lost, not that a cancel wasn't taken.
- Behind ProxySQL the running-queries window could mark another client's session as this tab's (ProxySQL's session number taken for the server's); it marks none there.
- MySQL behind an address whose connections land on different servers (a load balancer, a cluster): a cancel was sent over a connection that could reach another server, which didn't take it (or stopped a session of the same number there), and the check of a long query's session said "the server no longer has this session" while it ran. Both now reach the session's own server, trying a few connections, or say they couldn't.
- A run after the session was replaced (the link dropped while idle) is sent on the new session when the old one held nothing (no setting, temporary table, prepared statement, lock or open transaction): F6 after a long idle runs, rather than saying it wasn't sent. One that held something is still refused first, naming what's gone (now the open transaction too, and what a statement given up on part-way did, unless it only read).
- A run that failed because the connection dropped (a new session opened) said "Fix it in the editor"; it says there's nothing to fix in the SQL. `Alt+R` that finds the server answering clears a "doesn't answer" error from the results and says F5 runs it again.
- MySQL: an unknown column, table or function is marked where it is in the statement, not at its first word.
- F7 and Shift+F7 on an empty line plan nothing, as F6 runs nothing there.
- The line above a result finds its statement after it's been laid out again (line breaks, indents), not only moved, and selects all of it.
- MySQL: a row whose first value was 16 MB or longer (a `LONGTEXT`, a `LONGBLOB`, where the server allows packets that large: MySQL 8.4's default is 64 MB) ended the result there, with no error and no rows from it on. A fix in our copy of the driver.
- PostgreSQL: `PREPARE q(int) AS SELECT $1 + 1` and a function with an unquoted body (`RETURN $1 + 1`, `BEGIN ATOMIC … END`) asked for `$1` as a parameter to fill in, and filled it in, so the prepared statement ignored what `EXECUTE` gave it. A statement's own placeholders are left to the server now.
- A cell's whole value (`Enter`), a row (`x`) and a followed key's row (`f`) show at most the first 64 kB of a value (a row's values 256 kB in all), saying how long it is: a value of megabytes held up the screen on every frame. `y` copies it whole, and exports are whole as before.
- A Unix socket that isn't there (or its folder), one nothing answers on (a server that stopped), or one this user may not open is said in words, naming the socket, when connecting, reopening the session and in the connection test: it was the driver's "error communicating with database: No such file or directory", twice, and a socket left by a stopped server took 10 s to fail. Not being allowed in isn't taken for a server that's away (nothing retries it). PostgreSQL takes the socket file itself (`/var/run/postgresql/.s.PGSQL.5432`) as well as its folder: the file failed with "Not a directory".
- A large result whose loading failed part-way (PostgreSQL: a division by zero on row 5,000) now shows its transaction as failed, as a statement's error does.
- A new run right after a large result was left part-read (a query still running, cancelled when the next one started) failed with the cancelled query's error: PostgreSQL's "canceling statement due to user request", MySQL's "Query execution was interrupted". The leftover is read before the next run now.
- MySQL: whether a transaction is open is the server's word now, not guessed from what ran. A deadlock (which rolls the transaction back), a procedure's own `COMMIT`, a write with `autocommit` off, DDL's implicit commit and a read with `autocommit` off are each shown as they left the session (asking leaves the run's warnings and `ROW_COUNT()` as they were; behind ProxySQL, after an error, what ran still says it); before, the status bar could say a transaction was open when the server had none, or none when it had one.
- A setting made inside a query wasn't noticed: PostgreSQL's `SELECT set_config('search_path', …, false)` (in a `DO` block or under `EXPLAIN ANALYZE` too), MySQL's `SELECT @x := …`, `… INTO @y`, `CALL p(@out)` and `LOAD DATA … (@col)`. An advisory lock taken under `EXPLAIN ANALYZE` is kept too. A reconnect didn't say it was gone, and a plan made on another connection (while the session was busy) didn't have it. They're taken as `SET` is now.
- MySQL's XA transactions (`XA START` … `XA COMMIT`) and PostgreSQL's `PREPARE TRANSACTION` weren't followed: an open XA transaction was taken for none (so not said as open, nor its loss on a reconnect), and a prepared PostgreSQL one for still open.
- MySQL behind ProxySQL: every connect left a warning in ProxySQL's log ("Unknown system variable 'aurora_version'"): the check for Aurora asked for a variable most servers haven't got. It reads it where a missing one is no error.
- Built with MongoDB (`--features mongodb`), a PostgreSQL or MySQL connection over TLS could stop Podėlis with a panic: two TLS crypto libraries were built in, and rustls wouldn't pick one. Podėlis picks aws-lc-rs itself. Release builds weren't affected.
- PostgreSQL: a typed `COPY … TO STDOUT` dropped the session (its transaction with it) and said the connection was lost: the driver took the server's answer for a broken link. Its data now comes back as rows, a line each, as `COPY` writes it. `COPY … FROM STDIN`, whose data a run doesn't send, and either COPY among other statements, are refused before they're sent.
- Behind ProxySQL, Esc stops the query by ending its session: a cancel sent over another connection could reach another ProxySQL behind the same address (a load balancer's), which said it was done while the query ran on, and might have stopped another session of the same user with the same number there. The session's own ProxySQL stops its query when the session ends; a new session opens at once, and what the old one had (an open transaction too) is said gone. A query given a time limit stops the same way there; rows no longer wanted too, unless they're few (up to 100,000 rows, 5 seconds), when they're read and dropped instead, and the session (a transaction, a SET, a USE, temporary tables) kept. Esc before the query reaches the server (its plan check, its turn), or after it's done, ends nothing. The running-queries window no longer stops sessions by id there (the ids it lists are the server's, a KILL goes to a ProxySQL): it says so. Closing the connection mid-query closes its session too, rather than handing it back to the pool. Esc on a comparison stops the other connection's query too.

- MariaDB: a MySQL 8 form it hasn't got (`LATERAL`, `VALUES ROW(…)`, the `TABLE` statement, `EXPLAIN ANALYZE`, and others) failed with a bare syntax error; now the note says it's MySQL's, and MariaDB's own form where it has one (`ANALYZE SELECT …`, `VALUES (…)`), or the MariaDB version that added it.
- MySQL and MariaDB: text in a binary collation (`utf8mb4_bin`, a case-sensitive column) and MariaDB's JSON were shown as hex (`0x62696E…`), taken for bytes; they're shown as their text. Found by a test that now checks every type the server has against what the server itself writes (PostgreSQL's every type from `pg_type`, MySQL's every type its own tables use).
- On narrow and short screens what's to be read or pressed stays in sight: the transaction review's keys wrap instead of being cut; the sandbox's keys (and Esc) stay under its steps, which scroll and wrap above them; help puts a long key on a line of its own, its words below; the connection form's error stays at the bottom with the fields scrolling above it; the editor's footer gives a problem the room before the write mode's label; an index's name comes before its columns in the navigator; on a short screen the pane with the keys gets the room it needs; on SQLite and DuckDB at 40 columns a message is no longer squeezed out of the status bar by the file's path.
- Stepping (`←`/`→`) in a definition from a function on to a table: the function's text arriving late took over the table's popup. Now only the definition asked for last opens, and none once the popup's closed.
- `d` on a table whose details weren't loaded showed nothing until they came, and then opened even if you'd closed it or moved to another table, under the wrong row. Now it says "Loading…" at once, and shows the definition only if it's still open on that table. If they fail, the popup says why, and another table's details failing no longer drops it.
- A COMMIT in a PostgreSQL transaction that had failed was reported as committed, though the server rolled it back: the commit key now says to roll back, and a typed `COMMIT` says it was rolled back.
- A grid's rows read on one connection could be edited or deleted after the tab moved to another database with a table of the same name, writing there: they're refused now (run the query again on the tab's connection).
- Starting a SQLite file's sandbox deleted every sandbox's copy, another tab's or another Podėlis's open one too: each has a locked folder of its own now, and only those whose sandbox has ended are cleaned up.
- An in-memory SQLite database lost all its data if work on it failed badly (a driver panic) or was stopped with Esc twice: a new, empty session replaced it. Its one session is kept now.
- A COPY stopped while the server didn't answer could leave its session in use in an unknown state: the session is given up on after 10 s, and the next run opens a new one.
- A result given up on while it waited for its turn (DuckDB) still ran to its end, holding the database meanwhile.
- MySQL, SQLite, DuckDB: a run whose `BEGIN` and first statements ran before one failed left its transaction open while the tab said none was (and refused the rollback): it's said open now, and the rollback undoes what ran.
- On production, a read whose plan couldn't be had (`EXPLAIN` refused or failing) ran without asking, as if it read nothing: it asks now, saying how much it reads couldn't be checked. The MCP server refuses it for an agent, the same way.
- MySQL's sandbox and rollback-only let a write to a MyISAM or MEMORY table through while the catalog was still finding which tables those are (or couldn't): writes wait for that now, said so.
- A failed MySQL import into a new table kept the rows of its earlier batches (its `CREATE TABLE` committed the transaction): the table's made first now, and dropped if the load fails.
- Enter on a saved connection open in another tab joined it even when that tab had a transaction open (this tab's SQL ran in it), or when the saved one had since been edited to another host or database: neither is joined now.
- Picking two connections for a tab in turn could leave it on the first, if that one opened first: the latest picked lands.
- MySQL's navigator could list the connection's own database's tables after `USE` another, while the session was busy: it waits for the session then.
- A SQLite file's sandbox showed the original's connection state, not its copy's.
- The connection form's fields had no cursor and were edited only at their end (Delete and the arrows did nothing): a field now has a cursor, drawn, that ←/→, Home and End move, and typing, Delete, Backspace and a paste work there. The form always says its keys (Ctrl+S save · Ctrl+T test · ↵ connect · Esc drop the changes) and marks unsaved changes; Ctrl+←/→ move its border as on the connections.
- A tab with no connection open (one that didn't reopen, say) checked its SQL as PostgreSQL: MySQL's `SET @id = 1` was flagged ("Expected: identifier, found: @"). It's read as its connection's engine (the one it had, or the project's).
- The editor's footer said a problem only while the cursor is in its statement: after running the next one, an error about the one before looked like it was about what just ran (its mark stays in the text; `Ctrl+K w` goes to it).
- F6 on an empty line ran the nearest statement; it now runs nothing and says so.
- A failed run's error can be copied with `y` where its result would be; the message window says Shift+drag selects a part (Option on macOS).
- MySQL behind ProxySQL: cancelling a query (Esc) stopped nothing and said "the server didn't take the cancel"; it could even stop another of your sessions' query. The cancel now uses ProxySQL's own session id.
- MySQL behind ProxySQL: after `SET @variable` ProxySQL ties the session to one group of servers, and every later SELECT it routes elsewhere failed ("connection is locked to hostgroup…") until the app was closed. The error is said in words (with what works: one transaction, or the value in the query), and the next run gets a new session.
- A connection that didn't reopen, then opened by hand (`Ctrl+O`) in one of its tabs: its other tabs went on saying it couldn't reconnect (after closing a tab, say) while it worked. They now use the one opened.
- Reopening the last session: a connection whose tables didn't load (a server that let the login in, then didn't answer) left the navigator blank under a green dot, and nothing said why; now its tables are given up after 30 s, said with the reason and `r` to try again, and the status bar says `tables didn't load`. A connection that couldn't be reopened is said on its tab until it opens (the next key used to clear the only message), and the reopening card stays, with each failure and why, until a key.
- Another name counts in facts: with `customers also called client`, a fact about `client.city` is about customers' `city` (it was taken as stale), and one about `client` is about the table (it was a term of its own), for models and in the ontology alike. A model's suggested name counts only once it's confirmed.
- A default filter or history said of a table that's been dropped is stale, not a business term with that table's name.
- An ontology file loaded back unchanged changes nothing in more cases: a fact both suggested and confirmed, a term's facts written by another of its names, a dropped table's facts.
- A snippet of several lines chosen from completion went in as one line with line breaks inside it: what followed on screen, clicks and positions were off until the text was changed again. It's lines now, as when pasted.
- Vim mode: each tab keeps its own mode (a tab switched to was in the other tab's Visual mode, with nothing selected, or Insert mode), and a command half typed (`2`, `d`) isn't finished on another tab's text.
- The library: a saved queries' file that isn't valid JSON is moved aside (`….json.bak-<time>`) and said, not emptied and then overwritten by the next save; one that can't be read, or is JSON this version doesn't read (another version's), is left as it is and saving to the library is refused. Tabs keep their links to saved queries meanwhile. A delete in the library that can't be saved leaves its tabs tied to the query, and a name that's taken is said as it's saved (`reports/churn`, not what was typed). A tab whose saved query was deleted elsewhere says so on `Ctrl+S` and is a plain tab after it (the next `Ctrl+S` saves it anew), and renaming a saved query from its tab renames every tab open on it. Two Podėlis windows on one project no longer write over each other's saved queries: a change waits for the other's to finish and starts from what it saved; the library (F3, Ctrl+E) and completion's snippets show it when opened, and tabs take its renames. A query whose SQL the other window changed says so on `Ctrl+S` (again saves yours over it). A file that couldn't be read at the start is read again then, and saving allowed once it can; one something else spoils stops saving until it's put back. A save that fails (a full disk) leaves the library as it was, rather than showing a query that isn't saved. Snippets in a group named `Snippets` (any case) are offered by completion too, as Ctrl+E already found them.
- More of what the app says is in Lithuanian too: the connection's info (`Ctrl+K i`: its rows, yes and no, and the latency, which also showed twice), cancelling a query, a transaction left open after a review, an agent asking on a production connection, the library's errors, the clipboard's, the schema comparison's report, a CSV import's errors and looking for database containers.
- `d` in the navigator: the window's title said TABLE or VIEW (and *Loading…*) in English in Lithuanian too.
- A connection lost in a hidden tab is marked on that tab's connection (it wasn't marked at all), and switching tabs no longer clears another connection's *connection lost*.
- A foreign-key list, plan or error place coming back after its tab was closed is dropped, not shown in the tab that took its place.
- A SQLite file opened from the command line by a relative path is saved with its whole path, so it opens again from another folder.
- SQLite: a column computed in a query (`sum(total)`) got no type, so exports and charts took it as text; its values now say what it is.
- Reading a file over HTTPS in DuckDB (`read_csv('https://…')`) that fails on the site's certificate says so, not that the database's own TLS settings are wrong.
- Clearing the status bar no longer leaves an empty line in MESSAGES.
- After a link dropped silently (a VPN, a laptop's sleep, a firewall's idle timeout), a run could wait for good, with nothing said, until Podėlis was restarted. It happened when an earlier result still had rows to stream: stopping them held the session past the check before the run, which then let the run go on. The check now waits for the session (up to 30 s); a session that doesn't answer is replaced, which is said while it reconnects (Esc stops waiting), and a read runs on the new one, saying it reconnected (a write isn't run, and says so). A session held past the 30 s by anything but a result's rows (maybe in an open transaction) isn't given up on. Connections waiting in the pool are closed after a minute idle, so `d` after a break doesn't wait on a dead one.


## [0.8.1] — 2026-11-09

### Security

- Agents on DuckDB could read any file the user can: SQL that reads files by itself (`FROM 'file.csv'`, `read_parquet`, `COPY`, `ATTACH`, `INSTALL`) ran even for a read-only agent. DuckDB's connections for agents are now opened with external access off and locked. Affected: 0.8.0 with `--features duckdb`.
- Agents on Supabase are kept out of `vault`, `pgsodium` and `auth`: not listed or described to them, and a query or plan naming one is refused.
- Dependencies: rmcp 3.9.0 (RUSTSEC-2026-0457, -0461, -0462) and arrow 59.3.2 (RUSTSEC-2026-0442).

### Added

- Agents on MongoDB, by the same rules as SQL's engines: reads anywhere, writes where allowed and one per call, never with a filter that names no field, `$out`/`$merge`, server JavaScript or `runCommand`; on production a dry run in a transaction where the server has them (a replica set), approvals, and the guard on reading whole big collections.
- Vim's local leader, `\` (`local_leader` in `config.toml`): the editor's own commands one key after it (`\r` run, `\f` format, `\-` comment…). Vim's `gc` and `gcc` comment, and `Ctrl+R` redoes.
- A failed run says where the server says it failed; `g` in MESSAGES, or a click on the failure, goes there.
- `Ctrl+K s l` shows the server's load (PostgreSQL, MySQL, SQLite, DuckDB); `a` in the navigator updates a table's statistics (`ANALYZE`).
- `Ctrl+X` in `Ctrl+K j`'s list closes every connection, after asking.
- A double click or `Alt+W` selects a word.
- More than nine tabs: `Ctrl+K 0` and `Alt+0` go to the last, `Ctrl+K ]` and `[` to the next and previous.
- The footer shows AI's state beside the connection's, `^K commands` at its right, and `? all keys`; AI's keys are dimmed in help while AI is off.
- Copying rows as TSV.
- `E` in the results opens the export menu, which was mouse-only; the palette finds the panes' commands too (sort, filter, chart, delete…), each with its key.
- F1's window scrolls, by keys or the wheel, says which lines are showing, and lists every command with a key.
- Ctrl+K groups: `Ctrl+K s` the server, `Ctrl+K y` AI. A key in `config.toml` can be in a group (`"Ctrl+K s i"`). A letter not in the group runs nothing and shows it.

### Changed

- Running a query while another runs on the same session says why it can't: one query at a time per session, which tab runs it, and how to stop it.
- Menus redrawn: in groups with separators, one wording and one order of formats everywhere, Delete last and apart, one key per item. What doesn't apply is dimmed, not hidden, and says why when chosen. Copy, Export and Other results are menus of their own.
- `C` opens the copy menu, Markdown selected: `C` again or `Enter` copies it.
- `?` outside the editor shows every key, not Ctrl+K's menu.
- Keys moved: `Ctrl+K s` to `s s` (sessions), `u` to `s i` (connection info), `h` to `s h` (heartbeat), `y` to `y y` (AI explain), `k` to `y k` (memory). `u`, `h` and `k` are free, and start a search.
- Ctrl+K's menu shows its letters by group; the pane's own keys moved to `m`.
- The editor's menu no longer lists the tabs and the open connections: `Ctrl+K g` and `Ctrl+K j`, or the palette.
- `F7` on MySQL 8.0.16+ shows the classic `EXPLAIN` table as a grid, as older servers do, with `possible_keys` and `key_len`, whatever `explain_format` says; a `◀` column gives each note's number on its row. Without the tree there's no costliest-step note. `EXPLAIN ANALYZE` (`Shift+F7`, where the server runs it), the full-scan warning and agents keep the tree.
- `E` and `export ▾` open a form instead of a list of every format twice: to a file or the clipboard, the format, and to a file the rows shown or every row. It offers only what can be done and starts from the last choice, so the same again is `E`, `Enter`.
- Big exports: none of every row leaves less than `export_min_free_gb` free on its disk (5 GB; the rows shown only have to fit), one the plan says is big asks first, and one that grows to `export_ask_gb` (1 GB) asks whether to go on, at each multiple; `export_max_gb` stops a file at a size (off by default). All three in the settings; the progress says the size and what's free. An export the server ends after a question was answered keeps what it wrote, as `….partial.csv`.
- A long message in a pane's footer is cut off with `…`, never hiding the transaction modes; clicking it or `Ctrl+K Space` shows every message whole.
- Changing the transaction mode no longer shows a message: the footer shows the mode, and a `?` after the modes opens all four with what each does. In that list a click picks a mode, and a click outside closes it.
- Comment is `Ctrl+K -` or `Alt+/`; `Ctrl+/` still works where the terminal sends it, but isn't shown (many send `/`).
- `Ctrl+R` no longer runs (`F5` and `Ctrl+Enter` do), so in vim it redoes.
- On the projects and connections screens only `Ctrl+Q` quits, not `q`.
- A saved query changed and not saved shows `!` in its tab, not an orange dot (dots are connections').
- The navigator's filter takes the arrows, `Enter`, `Ctrl+V` and a paste, and `Esc` or `×` clears it; `s` and `a` keep the focus in the navigator.
- The running queries and the open connections lists are tables, in columns.
- The statement a result is from has its own row above the kept runs' tabs.
- `Enter` on the current connection in `Ctrl+K j`'s list keeps the list open and says so.
- Lithuanian wording: skirtukai, redaktorius, DB naršyklė, bandomoji aplinka, veiklos aplinka, prieigos vartai.

### Fixed

- MySQL: cancelling or closing a connection whose session the server had already ended failed with "unknown thread".
- `Ctrl+←/→` resize the projects and connections screens' panes, as elsewhere.
- Long menus ran off small terminals, and the selection with them.
- MongoDB: `ISODate("2026-01-05")` and `new Date("2026-01-05")` read as the shell reads them, a time without a zone as UTC; what isn't a date says what it wants.
- `duckdb:/path`, `duckdb:./path` and `sqlite3:/path` open the file: they were taken for a SQLite file of that name. `a.duckdb` and `a.ddb` open as DuckDB.
- Pasting a `duckdb:` or `mongodb://` URL into a connection's form fills it in, as the others do.
- "Export every row" of a fully loaded result wrote only the rows a filter was showing; it writes them all, as they're sorted.
- A pane's command chosen from the palette goes to that pane, so a filter takes what's typed.
- Ctrl or Alt with a letter no longer runs that letter's command in the results and the navigator (Alt+E wrote a CSV file, an unbound Ctrl+A opened the add-row form).

## [0.8.0] — 2026-11-03

### Added

- DuckDB, opt-in (--features duckdb): the first engine without sqlx, on the driver seam; the duckdb crate on blocking threads, rows streamed through a channel, values as text by Arrow's formatting and DuckDB's type names; one instance per file in a process (a read-only connection shares a writing one and runs only reads; a writer can't share a read-only one); full scans read from its drawn plan (wrapped names, scans its key narrows or a streaming limit stops left out); names it keeps quoted, no string lengths compared; its catalog, details, comments, cancel and errors; its tests, live always (a file), and CI entries with it and alone. Beside it: engine.toml's opt_in (every_engine doesn't wait for it), the via-sqlx feature for what the sqlx engines share, TestSql's analyzed_shows, keywords and tests that no longer assume three engines, async-executor 1.13.3 (1.14.0 yanked); not yet: a sandbox's copy, macros, plan notes
- MongoDB, opt-in (--features mongodb): the first engine without SQL. The query language is the engine's (Backend::language: SQL, which its dialect fills in, or a QueryLanguage of its own), and the sql module's entry points (split, tokenize, highlight, parse, analyze) ask it; engine.dialect() is an Option, each of its callers deciding what an engine without SQL gets (what's SQL's says so: edits, row forms, follow, review, sandboxes, plans, INSERT exports, imports, agents; literals are JSON's, transactions off); ping, the version and sql_mode queries, system tables, agents' rules and login failures are each engine's Backend's. MongoDB: mongosh's calls (db.<collection>.<method>(…) with sort, limit, skip and projection chained, getCollection, runCommand) in relaxed JSON with the shell's helpers; reads, writes and schema changes by the method, escapes undone, unknown commands and empty-filter deletes asked about; the official driver, documents as rows (_id first, fields as first seen, nested as JSON), cursors kept to the row limit and streamed, a cancel kept until the next run; the catalog sampled from the pool's client; read-only runs only reads; what it can't read is a syntax error before the server sees it. sql = false in engine.toml sets the sql_engine cfg for SQL's own tests; its live tests on a mongo:8 server and CI's matrix entries; docs
- Parquet export, from every engine (MongoDB too): the rows shown, and every row of a result (to a scratch file as it streams, the types settled once every value is read); each column typed by its engine's type name (type_kind is each engine's Backend's now, MongoDB's own), widened where a value doesn't fit (integers to floats unless past 2^53, booleans to integers, moments without a zone to timestamps) and text otherwise, a decimal of no given scale by its values'; Snappy, row groups of 65,536; off the UI thread, Esc stops it; parquet 59 (no thrift, no paste). The connection pane says how many connections are in use and how many this user may have (PostgreSQL's reserved slots taken off, never said; MySQL's; MongoDB's), on a pool connection. Tests for each, live; README

### Fixed

- A schema changed elsewhere is seen at once: the driver's prepared statements are dropped before preparing (an empty result's columns and the syntax check came from the shape a statement was first prepared against), and an AI ask has the gateway read the schema again when it may keep an older one (its first after the app starts, as the gateway outlives it, and its first after the app loaded the schema again: after DDL, r in the navigator); the gateway's ask takes refresh, as its context did

### Changed

- What mutation testing showed was dead weight: schema checks it wrote something instead of counting, a log entry's time is only write_log's, and the gateway's wait for clients to read that it stops is a function of its own (let_clients_read)
- What models are told is in crates/podelis-ai/prompts/, a Markdown file each (the system prompts, the explain message, the lookups note, the names check's feedback, the tools' descriptions), compiled in: read as Markdown, {name}s filled in one pass, each placeholder checked, a snapshot of every text as sent; the same words as before
- Each engine's knowledge in its folder: transactions, savepoints, the ping, a sandbox's session (MySQL's autocommit) and a file's copy (SQLite's VACUUM INTO) from the dialect, no engine checked outside db/; the statements for rows (select, insert, update, delete) from the dialect too; placeholders declared by form, not by engine; keywords: SQL's shared, each engine's own in its dialect, one is_keyword; one CANCEL_BACKEND for PostgreSQL; SQLite's queries as raw strings; the linked tables a fixture (tests/fixtures), and tests for each
- Hosted services in db/services/, one file each: a Service is found by its engine and host, and says what it refuses (Supabase's transaction pooler), whether it needs TLS and which schemas are its own; the connection and the catalog ask it, naming none
- Column types: the SQL standard's names in db/types.rs, each engine's own in its dialect (PostgreSQL's int4, bpchar, bytea, jsonb, timestamptz and arrays; MySQL's unsigned, tinyint(1), mediumint, *text, *blob, datetime and timestamp, and real a double; SQLite's from its documentation), no engine named in types.rs; its tests with the shared ones
- A failed connection's hints: the network's, SSH's and TLS's in diagnose.rs, each engine's own (PostgreSQL's pg_hba, roles, a server starting up; MySQL's access denied, ~/.my.cnf, too many connections; SQLite's file it can't open) in its dialect's connect_hint; tested so each fires only on its own engine's errors
- What every engine has, SQL or not, is its Backend (db/backend.rs: name, URL schemes, port, socket, capabilities, connection hints, password files, containers); SqlDialect: Backend keeps the SQL; code that needs no SQL asks engine.backend(), so a database without SQL needs only that; the architecture and development docs for these four
- Each engine's driver in its folder (driver.rs): acquiring, closing, pinging, detaching, running, streaming rows, preparing, columns and one value, and its errors read as ErrorFacts (broken, no connection, TLS, the server's message, position, what a check makes of it); run.rs, errors.rs and mod.rs ask only it, naming no sqlx; the sqlx engines share via_sqlx.rs (driver!() and error_facts), the dialect's sqlx error methods moved into their drivers; docs

### Documentation

- The dependency checks' config is in tools/
- Where the property tests and their seeds are
- SECURITY.md: report privately through GitHub's advisories; only the latest version gets fixes; what counts (secrets leaving, another user reaching yours, schemas sent against share_schema, a way past agents' rules, which are a safety net, not the boundary)
- README: Extending and scripting, each extension point in the app and headless (rows out, data in, passwords and keys from your tools, agents, ask and memory, exit codes); fuzzing in the development guide; the agent activity is opened from the palette, not Ctrl+K a (EXPLAIN ANALYZE's)
- Nothing outside db/ names an engine, not even to say all are built (every_engine); the prompts' folder
- README: cargo install builds the default engines without asking, and a --path . install warns which

### Development

- cargo-deny's, osv-scanner's and cargo-about's config in tools/, out of the root (each read by its path: cargo deny --config before check, osv-scanner --config, cargo about -c); rustfmt's and clippy's stay in the root, where they and editors look
- The property tests by crate: the core's nine through its public API (crates/podelis-core/tests/properties.rs, its seeds beside it), the editor's and the library's beside their code; their seeds in tests/proptest-regressions/, none at a crate's root; sql::highlight_lines public for them
- Fuzzing the core's SQL handling (crates/podelis-core/fuzz, cargo-fuzz on nightly, its own workspace): any text in every engine's dialect, with the property tests' invariants; a first ten minutes, a million inputs, found nothing. cargo-mutants' scope takes in the MCP server and the gateway's socket
- The MCP server and the gateway's socket under cargo-mutants, and the tests it showed missing: a table's shape and neighbours, a big schema cut, row estimates by engine, what the log says (who, engine, tool, SQL, rows, errors against refusals), connections read-only on the server unless agents may write, a sandbox in use not idle, one on a reopened connection lost, approvals saying production, dry-run notes and MySQL's autocommit after a sandbox (live), answers at the size limit, plan notes, and the gateway's idle counting from the last client; what isn't worth a test excluded, each with its reason
- No crate lists the engines to tell whether all are built: the core's build.rs sets every_engine from the engines it finds, and passes it to the app's build script through links metadata; the lints allowed only with fewer engines follow it
- MongoDB's tests on mongo:7.0: 8.0 and later crash on Linux 6.19 and newer kernels, as the runners' (SERVER-121912); 7.0 passes them, and is supported to 2027
- MongoDB's URL test: its password made as it runs, not a value in the code (CodeQL read the made-up one as a hard-coded password)
- scripts/check-changed.sh: a change checked by what it touches (rustfmt, the workspace's clippy, and the tests its map picks: an engine's folder its tests with its feature, sql/ the SQL and editor tests, podelis-ai its own…), saying what it ran and left out; --dry-run, --paths, --full, --self-test (run by check.sh); development.md: which checks when
- The DuckDB jobs free the runner's disk first (its unused SDKs: .NET, Android, Haskell, a spare CodeQL): DuckDB's C++ build and its cache filled it
- scripts/build.sh: asks which databases to build with (checkboxes by whiptail or dialog, else a numbered list), then installs or builds with their features; the engines from their engine.toml (each with a label, tested to match Backend::label, and a note: DuckDB's build cost), opt-in ones unticked; --engines, --build, --print; no questions without a terminal; the last choice kept in .podelis-engines; README and architecture
- CHANGELOG.md, one for Podėlis (its crates aren't published), drafted by git-cliff from each commit's kind (cliff.toml: [feat] Added, [fix] Fixed, [refactor] Changed, [deps], [docs], and [build]/[ci]/[test] Development; release candidates with their release), every release from 0.2.0 on; development.md says how to make a release's section and its text; check-changed.sh runs nothing for cliff.toml
- A release build with the default engines says which it has and how to choose (cargo install --path . can't ask): a cargo warning naming them, scripts/build.sh and --features duckdb,mongodb; none in debug builds or with --no-default-features (build.sh's)

## [0.7.5] — 2026-11-02

### Documentation

- Mutation testing and code scanning

### Development

- cargo-mutants on the agents' layer and the keychain (.cargo/mutants.toml), and the tests its first run showed missing: a sandbox runs writes but refuses, by name, a schema change that commits at once; refusals quote a statement in at most 60 characters; the program leaves the in-memory keychain (os_keychain.rs, in a process of its own)
- CodeQL over the Rust code and the workflows, on pushes to master and weekly; findings in the Security tab
- CI, Dependencies and Platforms say their token may only read the code (CodeQL: actions/missing-workflow-permissions)

## [0.7.4] — 2026-11-02

### Fixed

- The workspace's review: live import tests only in builds with their engine, the core's lint allowance keyed on all three engines (not default, which the app turns off), describe checked on each engine's links again (related.rs), the key-coverage tests in the app's crate (lang_keys.rs) reading both crates, one set of agents' engine-test helpers, one is_word_char (sql's, the editor's too); docs: both manifests for a new engine, the core's pub items and dead code
- The AI crate's review: the program always uses the OS keychain (main says so; the in-memory one only in tests, even when cargo test builds the binary with test-support), the keychain's tests in the core and no store shim; the app's unused dependencies gone; podelis_ai named the one way (no gateway re-exports) and checked by layers.rs (not from editor, related, chart); the context for a question and its eval in podelis-ai (Schema is the snapshot), the snapshot writer in the app; engine_of counts in one pass

### Changed

- Layers: a connection as typed is config::draft::ConnectionDraft (the gateway, agents, -e and doctor no longer go through the app's form; ConnectForm is a draft plus the form's state), PATH checks, password prompts and the install's facts in system, [[models]] entries in config, the gateway's command enum its own; tests/layers.rs fails on an import against the layers; App's popups, ask, next run and keep-alive in their own parts, background events one enum, main's commands one match
- db, sql and lang reach nothing else, even in tests: agents' per-engine tests in agents/engines.rs, the live import tests in transfer::import, file_profile in config::store, sql's own word check, the password test without the draft
- A Cargo workspace: db, sql and lang are the podelis-core crate (crates/podelis-core, with build.rs and the engine features, which the root crate passes on), re-exported so the app still says crate::db; its test helpers behind test-support for the app's tests; workspace dependencies and lints, publish = false (installed from git), cargo-deny and cargo-about accept the new crate; layers.rs checks the app's crate, Cargo the core
- podelis-ai: the models (and their [[models]] entries), context, memory, migrations and names are a crate under the app (crates/podelis-ai), re-exported as gateway::{…}; the gateway keeps the process (protocol, server, client, its methods) and the context's eval; the OS keychain is the core's (db::keychain, its test fake behind test-support); engine_of takes the engines; the AI crate builds alone with the core's engines on, in the app with the app's; deny, about and docs follow
- app/mod.rs is App and its routing (752 lines, from 1,589): each part's types and methods in its own file: the y/n questions in confirm.rs, the navigator's types in schema.rs, the background events in events.rs, the run state and export formats in query/, results and their popups in results.rs, which tab runs what in tabs.rs

### Documentation

- Where app/mod.rs's parts went; cargo-machete in deny.yml and check.sh; why the sqlx-mysql copy skips two dependencies

### Development

- Built with fewer engines, the tests pass: live helpers say no server for an engine left out, the connection form's tests follow the engines built, container tests by their engine; CI and check.sh run clippy and tests again with PostgreSQL and SQLite only (the README's build)
- Every engine built alone passes too: tests that need SQLite's files say so (#[cfg(feature = "sqlite")], the CLI tests' file), a server form's tests need a server engine, exit code 4 on the engine built; CI's engines matrix (postgres+sqlite, postgres, mysql, sqlite; clippy and tests, live servers) beside the main job, which is as it was
- The branch's review: SQLite's file helpers exist only with SQLite, so a test needing them without saying so doesn't compile in CI's other builds (live_agents_on_servers fixed, through an engine-free connection helper); the CLI tests by what they need (--help and exit code 4 in every build); layers.rs checks inside the core too (lang below sql and db), with braces counted outside strings and char literals; key coverage over the three crates, by set; main's lint allowance keyed on the three engines; deny.yml on member manifests; check.sh's second build opt-in (PODELIS_CHECK_ENGINES=1); a live keychain test on real account names
- The last review: layers.rs reads code through a small lexer (comments, strings, raw strings, char literals blanked, line breaks kept), so a multi-line or raw string can't throw its test-module skipping off, and resolves super:: to the crate's root; the move of a connection's password tested in the app (m, in-memory keychain), the live keychain test only what it checks, its entry gone however it ends; file_connection on file_profile; file_engine is SQLite's; key coverage over every crate in crates/; PODELIS_CHECK_ENGINES=1 runs CI's four builds; the engines job's cache keys without commas
- cargo-machete: a dependency no code names fails deny.yml (on any manifest change, and weekly) and check.sh where it's installed; the sqlx-mysql copy's two unused upstream dependencies skipped, not removed

## [0.7.3] — 2026-11-01

### Added

- Context: a retrieval eval (schema snapshots of Pagila, Sakila and Chinook, 26 questions with their tables, recall and precision floors); money words (revenue, earned, spent…) match amounts, totals and payments; views below tables, not for a table's name or their columns alone; no second way between tables joined already
- The status bar says whether AI is on: AI off, the default model, or that asking would first ask to share the schema; it gives way to messages
- Supabase: TLS required on its hosts, its transaction poolers (port 6543) refused with the session port to use, its own schemas (storage, realtime, vault…) as system ones
- Ctrl+K j lists the open connections, each with its tabs and how it is (a query running, a transaction open, lost): Enter goes to it, Ctrl+D closes it after asking (every tab on it disconnected, not reconnected by its next run; not while a query runs). In a prompt or form Ctrl+C copies what's typed and Ctrl+V pastes from the clipboard (renaming a tab, the palette, the library…)
- Memory: a fact can be changed (e in Ctrl+K k, podelis memory edit, memory.update): its relation kept unless changed, then the user's (confirmed, kept when memory learn runs again), a model's guess so corrected isn't suggested again; the search index follows edits

### Fixed

- Agents: SQL with a MySQL executable comment (/*! … */, /*M! … */) is refused, as is a backslash before a quote (where a string ends depends on the server's sql_mode) and PostgreSQL's set_config(); a read-only agent could write a file with /*! INTO OUTFILE … */; ConnectParams' Debug hides the password; the MCP tests in agents/mcp/tests.rs, the sandbox one rerunnable on a reused server
- The missing-keychain hint for every Unix but macOS (the BSDs use the Secret Service too); check.sh checks the scripts are POSIX sh (shellcheck, or dash -n)
- The config folder is made the user's alone (0700) at start when it was open to others, not a symlink's target nor a PODELIS_CONFIG_DIR folder

### Changed

- Lints: every suppression is #[expect(…, reason = "…")] (two stale ones removed; allow only where it can't be expect, with its reason), no unwrap() outside tests (expect with why it can't fail, or none at all), Arc::clone(&x), no redundant clones; builds with one engine lint clean too

### Documentation

- Supabase connections; the SBOM and auditable binaries; osv-scanner; Unix only, POSIX where it can be; the sqlx empty-password fix merged upstream
- The open connections list, copy and paste in prompts, changing facts, who can read the files, the AI indicator, agents' new refusals (and the MySQL file write they close), the context's new rules and its eval, Supabase in the README; manual tests for them

### Development

- Release: binaries built with cargo auditable and a CycloneDX SBOM for each, in the archive and beside it; install-action pinned to a commit. Dependencies: osv-scanner beside cargo-deny, with the same exceptions

## [0.7.2] — 2026-10-24

### Added

- A SQLite file's sandbox works on a copy (VACUUM INTO, made at its first write): the original isn't touched or locked meanwhile, schema changes allowed, the copy deleted at the end, run for real writes the original; the sandbox window shows the locks its session holds, and a sandbox open 15 minutes or past 100,000 rows says so once; a query ending in a hidden tab rings and notifies with the tab's name, even with the terminal in front
- Memory: `excluded by default` facts (rows left out unless asked for), explained to the model and suggested by it; facts about a column of a table the database doesn't have aren't shown, and context and ask list them as maybe stale

### Documentation

- The SQLite sandbox on a copy, the sandbox's locks and age, hidden tabs' notifications, excluded-by-default and stale facts, signing on macOS; manual tests for them

### Development

- Release: macOS binaries signed under a fixed identity when the MACOS_SIGN_P12 and MACOS_SIGN_PASSWORD secrets are set; scripts/sign-macos.sh signs a local build the same way (the keychain's Allow dialog then comes once)

## [0.7.1] — 2026-10-24

### Added

- A sandbox for agents (`agents = "sandbox"`): an agent's writes, never destructive ones, run in one transaction kept open between its calls, a savepoint before each, never committed; each call checks it's the same session (MySQL's autocommit off meanwhile), so a lost sandbox is never written into; rolled back when the agent goes or after ten idle minutes; the agent log marks its calls, and `s` there puts one sandbox's writes in a tab as a script

### Fixed

- MySQL 8 logins without TLS work when the server hasn't cached the login (after a restart): mysql-rsa on, with the patched sqlx-mysql doing RSA-OAEP through aws-lc-rs and reading the server's key with rustls-pki-types, so the `rsa` crate (RUSTSEC-2023-0071) isn't built
- build.rs reads CARGO_MANIFEST_DIR as it runs, not baked in when it's built: a moved checkout no longer fails with "src/db: No such file or directory"

### Documentation

- Agents: the sandbox access level; manual tests for it

## [0.7.0] — 2026-10-24

### Added

- Queries in several tabs at once: each tab has its own query state (Run in TabState), so tabs on different connections run together; events find their tab by a run id unique across tabs; each running tab's timeout and long-query notice tick while hidden; a tab whose connection runs another tab's query waits and says which tab holds it
- ask: a model may look for more tables itself (find_tables, describe_table: names, columns, keys and comments, never rows; two rounds, eight tables at most; its SQL still checked), said with the answer; `tools` per model, on for providers' models, off on this machine; tool calls in both APIs' formats. Memory: `also called` and `defined as` facts, typed as such, explained to the model and suggested by it; facts match a question's words by their stems
- Sandbox, a fourth write mode (Ctrl+K x s): writes build on each other in one transaction kept open, a savepoint before each; a failed step rolls back alone; Ctrl+K x shows the steps and what changed per table, undoes the last, discards, keeps the steps as a script, or runs them for real in manual commit; MySQL refuses DDL there; the footer marks it

### Fixed

- The keychain's wait is said ("answer the macOS keychain's Allow dialog") once a model's key takes over 2 s; settings a newer version wrote to connections.toml are kept when saving, editing a connection too; "needs version X" notes go by the error's code (SQLSTATE 42601/42883, MySQL 1064/1305), whatever the server's language; sqlx-mysql patched (patches/) so a user without a password logs in where the server switches its auth plugin (Rfam's public server); the library looks each saved query up once per frame

### Documentation

- Development: the Homebrew tap's HOMEBREW_TAP_TOKEN secret and the formula by hand, retries for jobs without a runner
- Queries in several tabs at once: what runs together, what waits (one connection, one query), Esc per tab; Runs and tabs in the architecture
- ask's lookups and the `tools` setting; memory's other names and defined terms; manual tests for both
- The sandbox: its keys, per engine, the connection setting; manual tests for it, queries in several tabs, ask's lookups, memory's terms and the keychain's wait

### Development

- Retry: jobs that never got a runner (macOS arm64 capacity) are run again up to three times; a real failure still once

## [0.6.0] — 2026-10-23

### Added

- Earlier results kept, selectable messages, export and menu labels
- The gateway process: a private socket, JSON-RPC, started on first use, stopped when idle
- The gateway talks to AI models: asking in plain language, the project's memory, agents through it
- Statement zoom and selection, rows opened in apps, plan selection, reconnecting after failures
- The app's words in English and Lithuanian (src/lang, t!/tn!, the language setting); a settings screen (Ctrl+K ,) saving into config.toml with its comments kept; the tab list (Ctrl+K g); Format SQL formats the statement at the cursor; database engines chosen at build time (Cargo features); zbus advisories allowed until secret-service moves to zbus 6
- The catalog knows PostgreSQL partitions: each names its parent (pg_inherits, a partitioned parent; any version), and a partition is never taken for a view
- gateway key reads the key piped in when standard input isn't a terminal, and says so when nothing comes
- Klaidos 3: a long query says how to cancel it (long_query) and query_timeout cancels on connections without their own; Ctrl+K g shows each tab's connection and what runs there; a syntax error from a feature the server's version lacks says so (MySQL, PostgreSQL); Ctrl+K y has a model explain the statement; leader_menu and Ctrl+Shift+K for the Ctrl+K menu; save the statement to the library; closing tabs (middle click, menu, the last one's text gone for good); the library's dates (@today, @7d, @2026-10, @a..b), times and preview, and the mouse in it

### Fixed

- Agent rules per engine, stopping only this tab's query, lost connections rechecked, tabs that fit
- Tab row measured in screen columns from its real spans: the active tab and the + stay in sight; plan clicks follow the current scroll
- An address opened before any project goes into a "default" one, so its tabs are kept; another tab's running query names its connection by its short name
- MySQL: a run stopped by the timeout says so; Shift+F7 runs EXPLAIN ANALYZE only where MySQL executes it. Tests: shared ones over every engine from each engine's test hooks (live_params, own_live_db, TEST_SQL), file_engine() for fixtures, engine facts in their folders
- Closing the terminal saves the tabs and quits as Ctrl+Q; memory learn reads migrations by the project's engine; SQLite row counts from ANALYZE for the heavy-query guard (a plain LIMIT read isn't a full scan); comparisons and new connections use the short name; run buttons in screen columns
- A query past the connection's timeout gets its own hint, not the one for a server that doesn't answer
- M selects the new rows (sorted or filtered too; pressed while a page comes, its rows follow); a script's result set shows and links to its own statement; Esc leaves a zoom before it cancels the query; Ctrl+K d always asks; the navigator filter ranks the best matches first; dragging past the editor's edge scrolls on; ‹N/›N open the tab list; rows as an ASCII table (+--+): export, copy, open, [viewers] ascii
- What a model is shown: words match by stem (rented → rental), partitions are their top table with its keys and rows, a table between a chosen one and a neighbour comes first, a fact matching the question brings the tables it names (memory read once); the name check takes a date function's unit (TIMESTAMPDIFF(SECOND, …)) for no column; the left-out count says its limits
- A user who may not read pg_inherits (EBI's public RNAcentral reader) gets the tables listed without partitions' parents, not a failed table list

### Changed

- Engines found from their folders: build.rs, and every engine's own code in its folder
- Engine facts outside db asked of the engines
- Each engine's own Database tests in its folder (db/<engine>/db_tests.rs); the shared ones and helpers stay in db/tests.rs
- Agents' rules tested over every engine from their own constraints; each engine's own statements tested in its agent_constraints.rs
- Top-level files in folders (sql, agents, transfer, config, system, cli); agents split into rules, log and approvals; app/query in files by job; App's run state as Run and the agent view's as Agents; Hits in its own file; app and UI tests by topic; command-line tests from outside (tests/cli.rs)
- App in parts: the shown connection as Connection (parked and swapped whole, like tabs), the projects and connections screen as Manager, the layout as Panes, what's said as Notes

### Dependencies

- rustls-webpki 0.103.16, webpki-roots and webpki-root-certs 1.0.10 (RUSTSEC-2026-0381 to 0383)
- ctutils 0.4.5 (RUSTSEC-2026-0385), tokio 1.54.1 (RUSTSEC-2026-0386)

### Documentation

- Earlier results, selectable messages, export and menu labels
- The gateway: what it's for, its commands, gateway_idle and its files
- AI models: asking, memory, the gateway's models and context, agents through it
- Statement zoom, plan selection, viewers, following keys, dropped connections, the gateway's fixes
- Esc in its own tab, agent rules per engine, lost connections rechecked, tabs that fit
- Architecture: engines found from their folders by build.rs, the dispatch macros, adding an engine
- Opened files and the pager, development links, manual testing: tabs and the other tab's running query
- The default project for a first address, where tests go, the keychain with PODELIS_CONFIG_DIR
- Architecture: where agents' rules are tested, per engine and shared
- Engine test hooks, test databases, Shift+F7 on MySQL
- The default project and saved URL connections, SQLite row counts and the guard
- The new layout, where tests go, CSV is RFC 4180 (CRLF)
- Architecture: App's parts
- Translations, the settings screen, Ctrl+K g and Ctrl+K ,, building with fewer engines, the language setting
- M and new rows, a result set's statement, Esc and zooms, disconnect asking, filter ranking, drag scrolling, the tab list from ‹N/›N, the ASCII table
- Development: the release made first, uploads retried, retry.yml
- gateway key piped in; what a model is shown (stems, partitions, facts, limits); the context in the field's terms: schema linking, its sources, and what it doesn't do
- long queries and query_timeout, version notes, AI explain, leader_menu and Ctrl+Shift+K, closing tabs, saving a statement, the library's dates and preview, the tab list's status; manual tests for them

### Development

- Pin the Linux runners to Ubuntu 24.04 and move to actions/checkout v5
- Release: the release made once before the builds, uploads with gh and a few tries (no softprops, no Node 20); a failed Release or Platforms run retries its failed jobs once

## [0.5.3] — 2026-10-14

### Added

- Copy and paste: Ctrl+C copies on the query screen, Ctrl+V pastes in the editor, clipboard items in the editor menu
- Use other tabs while a read runs, plans at once during a run, more ways to copy

### Fixed

- Runs show their tab at once, F7 waits for a running query, each pane has its own footer

### Dependencies

- rustls 0.23.46 (RUSTSEC-2026-0346 to 0349)

### Documentation

- Copying and pasting with Ctrl+C / Ctrl+V, the editor's clipboard menu
- Run tabs, plans queued during a run, each pane's footer
- Tabs during a run, plans made at once, copying names and rows, vim's clipboard

## [0.5.2] — 2026-10-14

### Added

- Approve agents' writes, a production guard, watch mode, snapshots, charts, related tables

### Documentation

- Approving agents' writes, the production guard, watch mode, snapshots, charts, related tables

## [0.5.1] — 2026-10-13

### Added

- Agent activity: each agent session, and a note when one needs a look

### Documentation

- Agent activity and naming agents

## [0.5.0] — 2026-10-13

### Added

- Import: the separator from the file, decimal commas, .gz files
- Comparing schemas across engines
- Export all rows of a big result
- Copy through the system clipboard
- An "AI agents" setting on connections
- podelis mcp: database access for AI agents, and reviewing it

### Fixed

- PostgreSQL column types keep their lengths
- Formatting SQL no longer changes strings
- SQLite parameters: numbered and named ones
- SQLite connections get their query timeout
- Passwords stay out of the query history

### Changed

- One timed run for -e and agents

### Documentation

- Separators, .gz imports and comparing across engines
- Export all rows; formatting keeps strings
- SQLite's parameters and query timeout
- Copying and what the history leaves out
- Podėlis for AI agents

### Development

- Each live MySQL test has a database of its own

## [0.4.0] — 2026-10-13

### Added

- The editor's footer says which statement F6 runs
- Esc cancels SQLite queries
- Import: progress on a terminal, timestamps with time zones

### Fixed

- Import: TSV files as written, COPY on PostgreSQL, more column types
- Binary values in hex instead of their size

### Documentation

- Binary values in hex, imports, the statement position
- SQLite cancel, import progress and time zones

### Development

- The badge shows a fixed version in tests
- A release updates the Homebrew tap

## [0.3.0] — 2026-10-12

### Added

- Navigator paging, sorting and definitions; plans as grids; vertical results; TLS fallback

### Documentation

- Install with Homebrew
- Start CI by hand; moved tags re-run the release

### Development

- Container picker test waits for the password event
- Run every check on Debian in Docker
- CI can be started by hand
- Rust 1.99 for development, 1.94 minimum to build
- Snapshots show v0.3.0

## [0.2.0] — 2026-10-11

### Fixed

- Hide the editor's cursor under popups
- Release: install cargo-about where there's no prebuilt one

### Documentation

- Split the README into pages; re-record the demo

### Development

- Live tests work with CI's servers


