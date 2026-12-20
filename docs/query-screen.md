# The query screen

[← Podėlis](../README.md)

## The command menu

On a Mac it's **Control**+K: Cmd+K is the terminal's own *Clear*, which
Podėlis never sees. If the screen was cleared (or something wrote over it),
**`Ctrl+L`** draws it all again, on every screen.

Most actions are behind one key: **`Ctrl+K`** (or `Space` in the schema
pane and vim's Normal mode; Space twice with `leader_double_space`), then a
letter. Those used every day are one letter (`]` `[` tabs, `g` the tab list,
`l` the library, `q` ask); the rest are in groups named by their first
letter: `t` tab, `x` transaction, `c` connection, `p` project, `e` editor,
`r` results, `s` server, `y` AI — `Ctrl+K x c` commits, `Ctrl+K x x r`
switches to rollback-only. The panes have their own key, `Ctrl+W` (below). If you pause
after `Ctrl+K`, its window shows: **Keys**, the letters by group (what's
not at hand in this pane is dimmed and says why when pressed: the editor's
own — saving the statement, the next warning, AI explain… — work while the
editor has the keys), then one tab per kind of work: **Query, Edit,
Results, Schema, Tabs, Connection, View** (`←` `→` or `Tab`). It opens
on the focused pane's tab; every item there shows its Ctrl+K letter, and
Keys is a `Tab` away. `/` searches every command by name, the panes' too, in the
window itself: under its tabs, each match with the tab it's on (`Esc`
goes back to the tab). A tab opens with nothing picked:
`Enter` then searches too, as `Ctrl+K Enter` always has, and never runs
whatever comes first; the first `↓` or `↑` (or the mouse) picks an item,
and then `Enter` runs it. On the Keys tab `↑` `↓` and `Enter` do nothing:
the letters aren't a list. `F1` shows every key; `Ctrl+K m`
shows the window at once, without the pause.

**The window is the menu.** Each tab lists its commands in named groups,
the ones run lately first; each shows its Ctrl+K letter on the left and
its other key (an F-key, a chord, the pane's own letter) on the right.
Inside the window **a letter is its Ctrl+K letter and nothing else**, so
`Ctrl+K e f` formats whether typed quickly or picked from the menu; a
command without a letter (Run is `F5`, the results' `s` sorts there) is
picked with `↑` `↓` and `Enter` (its key is beside it).
Groups show `►`: their letter, `→` or `Enter` opens them beside the menu,
`←` or `Backspace` closes. What doesn't apply stays in its place, dimmed,
and the line under the list says why (otherwise what the selected command
does). Typed quickly, `Ctrl+K` and letters run without the window, as
always; nothing about the keys changed. The mouse works too: a click on a
tab shows it, on an item runs it (a group opens), outside closes; the wheel
moves. A right-click opens the pane's own menu at the pointer: the only
menu that isn't in one place, and it is the pane's tab flattened (below).

In the list of every command (`/`), each line also says where the command
is in the window (*Results*, *Query › AI*), when there's room.

A letter can open a group: `Ctrl+K s` for the server, `Ctrl+K y` for AI, then
another letter. After the same pause, or with `?`, the group's letters show
in a **prefix menu**, as `Ctrl+W`'s keys do: a small box above the status
bar, the panes still in sight (a group opened from the window shows beside
its item there instead). `m` opens the whole window, and any other letter
shows what's in the group rather than doing something else; `Enter`, the
arrows and `Backspace` do nothing there, as nothing is picked and nothing
came before it. Twice the letter is what it did
before groups: `Ctrl+K s s`, `Ctrl+K y y`.

| `Ctrl+K`, then | Action |
|---|---|
| `x`, then `a` / `m` / `r` / `s` | Transaction mode: *auto-commit* (each statement is committed as it runs), *manual commit* (changes wait for `Ctrl+K x c` COMMIT / `Ctrl+K x r` ROLLBACK), *rollback-only* (statements run, then are always rolled back) or *sandbox* (see *The sandbox* below). The status bar shows the current mode after the connection, whatever pane is shown (plain when it's auto-commit, orange otherwise; under 80 columns, or beside a message it would cut, it gives way; an open or failed transaction is always shown there, with its keys); a click on it opens this list (its key, `^K x  transaction`, is with the key hints on the right, before `F1`, where there's room) with what each mode does, to pick one. With a sandbox open, `Ctrl+K x x` shows it |
| `c` / `r` | Commit / roll back the open transaction |
| `a` | Explain analyze (explain is `F7`) |
| `f` / `-` | Format the selection, or everything / comment or uncomment lines |
| `i` | Insert a snippet or saved query at the cursor |
| `n` | Show/hide the navigator |
| `z` | Zoom the focused pane to the whole screen; again or `Esc` returns (a zoom goes before a running query or watch mode: the next `Esc` stops that, as the status bar then says). `Ctrl+W w` still moves between panes (also `z` in results/schema, or double-click a pane's title) |
| `v` | Select the statement at the cursor (a right-click puts the cursor under the pointer: *Select the statement* in its menu) |
| `b` | The statement at the cursor (or the selected lines) alone, in a taller pop-over over the editor, the results under it. It's the tab's own text, edited in place; moving out of the statement shows the next one, and `F5` runs the one in sight. It stays while another pane has the keys (an Explain's plan, the results under it); again, or `Esc` in the editor, shows the whole text |
| `m` | The window at once, without the pause (a right-click opens the pane's menu at the pointer) |
| `l` / `t` | Search saved queries and history / rename the tab |
| `g` | Every tab, with its connection and what runs there (see *Tabs and the query library*) |
| `o` / `d` | Pick a connection: `Enter` makes it this tab's, `t` opens it in a new tab / disconnect this tab (asks first, and says so when that rolls back a transaction or cancels the query running here) |
| `p` | Projects and connections: see [Projects and connections](connections.md) |
| `P` / `O` | The top bar's lists, as a click on them opens them: the projects to switch to / the project's connections, for this tab |
| `W` | Watch: run the query again every few seconds (the intervals to pick); while watching, stops |
| `E` | Export the rows: the export form (to a file or the clipboard), from any pane, as `e` in the results |
| `C` | Compare the query's rows with another connection open in a tab (the schema: Ctrl+K `/`, type "compare") |
| `y`, then `a` | What AI agents ran through `podelis mcp` (also a click on the agents note in the status bar) |
| `s`, then `s` / `i` / `h` | The server: its sessions / connection info / connection heartbeat on or off |
| `q` | Ask in plain language: a model writes the SQL for your question (see *Asking in plain language* below) |
| `y`, then `y` | AI explain: a model says in plain words what the statement at the cursor (or the selection) does, in a pop-over; nothing runs and the editor isn't touched |
| `y`, then `k` | The project's memory: what models are told about your data. `a` adds a fact (`orders.status 3 = cancelled`), `c` confirms one a model suggested (orange), `d` forgets one |
| `1`…`9` | Jump to a tab (the menu lists the open tabs by number; `/` then a tab's name finds it too) |
| `?` | The menu, now (every key is `F1`) |

The menu shows when no letter follows `Ctrl+K` within half a second. Who
knows the letters can turn that off (`leader_menu = false`, or *Ctrl+K
shows its menu* in the settings): `Ctrl+K` then waits quietly, and `?`
shows the menu. `Ctrl+Shift+K` shows it at once, in terminals that tell it
apart from `Ctrl+K` (kitty, WezTerm, Ghostty, foot, and others with the
kitty keyboard protocol). In the menu, `/` searches every command by name
(typed quickly, before the menu shows, `Enter` does too).

Keys that work directly:

| Key | Action |
|---|---|
| `F5` | Run the selection, or everything in the editor. Like `F6`, `F7`, undo, find and the history, it works while the editor has the keys, not in the navigator or the results (`Ctrl+W w` goes back). In a tab whose connection couldn't be opened again when Podėlis started (the server was down, the VPN off), `F5`, `F6` and `F7` try it again first and go ahead once it's open (or click **F5 Run** right of the tabs; *Statement* and *Explain* are there too). The results pane switches to RESULT as it starts, with a result of its own (the one before stays: `,` in the results) |
| `F6` | Run the selection, or the statement under the cursor. With several statements in the editor, its footer says which one that is (`stmt 2/3`) |
| `F7` | Show the plan for the selection / statement under the cursor (not executed), switching to QUERY PLAN as it starts. Pressed while a query runs, PostgreSQL and MySQL make it at once on a connection of their own; where that would see something else (SQLite, an open transaction, after `USE` or `SET`, `:parameters`) it follows when the query finishes, and if that fails its error stays in view instead (`Esc` stops both). MySQL and MariaDB show the classic `EXPLAIN` table, as a grid (`possible_keys`, `key_len`…), its notes above and each note's number on its row in the `◀` column |
| `Ctrl+K a` | `EXPLAIN ANALYZE`: runs the statement and shows actual times and rows (writes ask first and are rolled back). MySQL needs 8.0.18+, and runs only reads and UPDATE/DELETE of several tables this way (for the rest it shows the plan, `F7`'s); MariaDB runs `ANALYZE` |
| `Ctrl+K x c` / `Ctrl+K x r` | Commit / roll back the open transaction |
| One at a time | A connection's session runs one query at a time (its transaction, `SET` and temporary tables are that session's). Running another while one runs, in this tab or another on the same connection, says so, which tab runs it, and how to stop it |
| `Esc` | Cancel the running query, in its own tab (on the connection it runs on). In another tab `Esc` doesn't stop it: it says which tab, on which connection, is running it (`Tab “Query 1” on prod is running a query: Ctrl+K 1 goes to it`). The results pane's title counts how long it has run (`running… 12 s`). When the server can't be reached to be told (a VPN or network that dropped), it says so in orange, the status bar shows *connection lost*, and `Esc` again stops waiting: the next run opens a new session (a read runs on it; anything else isn't run and says so, since a transaction that was open is gone — run it again). A cancel the server refuses (a missing privilege) is only said |
| `Alt+↑` / `Alt+↓` (`⌥↑` / `⌥↓` on macOS) | Back / forward through the queries run (the first step back after a run skips the one just run). Beside the editor: which one of how many, when it ran and on which connection (`3/12 · ran 14:32 · prod`); the library (`Ctrl+K l`) opened then is on its History, the one shown selected |
| `Ctrl+W`, then a key | The panes, as Neovim's windows, from any pane (also while typing in the editor; in a filter or a prompt `Ctrl+W` deletes a word instead). A prefix menu lists them, by what they do, until one comes; a click or a popup ends the wait |
| `Ctrl+W w` / `Ctrl+W W` | Next / previous pane: editor → results → navigator, round |
| `Ctrl+W h` `j` `k` `l` | The pane left (the navigator), below (the results), above (the editor), right (back to the editor or the results, whichever it was) |
| `Ctrl+W p` | The pane focused before this one |
| `Ctrl+W n` | Show / hide the navigator |
| `Ctrl+W z` | Zoom the focused pane (as `z`) |
| `Ctrl+W +` / `Ctrl+W -` | The focused pane taller / shorter (the border between the editor and the results) |
| `Ctrl+W >` / `Ctrl+W <` | The focused pane wider / narrower (the navigator's border) |
| `Ctrl+W =` | The panes' sizes as they started |
| `Ctrl+Q` | Quit (`Ctrl+C` copies on this screen: see the editor and results keys) |
| `Ctrl+C` / `Ctrl+V` in a one-line prompt | Renaming a tab, saving to the library, the palette's search, the pipe, asking: `Ctrl+C` copies what's typed, `Ctrl+V` pastes from the system clipboard (the terminal's own paste works too) |
| `F1` | Every key |

Each command has one key. The keys of earlier versions for the same
commands (`F2`, `F3`, `F4`, `F8`, `F9`, `F10`, `F12`, `Ctrl+O`, `Ctrl+D`,
`Ctrl+E`, `Ctrl+Enter`, `Alt+Enter`, `Alt+1…9`, `Alt+R`) are gone; one can
be set back in `config.toml`'s `[keys]` (see [Configuration](configuration.md)).

## Tabs and the query library

From any pane:

| Key | Action |
|---|---|
| `Ctrl+T` / `Ctrl+K t c` | New tab on the same connection / close the tab, and its text with it (asks if it has unsaved changes); also a middle click on the tab, or *Close the tab* in the editor's menu. The last tab is emptied instead |
| `Ctrl+K [` / `Ctrl+K ]`, `Ctrl+K 1…9`, `Ctrl+K 0` the last | Previous / next tab, or jump to one; past nine tabs, `Ctrl+K g` lists them all to search |
| `Ctrl+S` | Save the tab to the library; the first time asks for `group/name` (e.g. `reports/churn by month`), later saves update it |
| `Ctrl+K t r` | Rename the tab and its saved query; a different `group/` moves it |
| `Ctrl+K e s` | Save the statement to the library: only the statement at the cursor (or the selection), under a `group/name` asked for, as a query of its own; the tab stays as it is (also in the editor's menu) |
| `Ctrl+K l` | The library, in two tabs: **Saved** (searched by name, group and SQL; it opens here) and **History**, the queries run, each with the connection it ran on (found by its name too; `Enter` opens it on that connection while it's open, else on the current one, saying so) (`[` / `]` or a click switches, as in the results, keeping the search; each tab says how many it finds; with nothing saved it opens on History). `Enter` (or a double click) opens, `Ctrl+R` renames/moves a saved query (a history row says to open and save it first), `Ctrl+D` deletes. Each row says when it was saved or ran, and the selected one's first five lines show under the list: a drag there picks a part, and `Ctrl+C` copies it (with nothing picked, the whole query). `@` words narrow it by date: `@today`, `@yesterday`, `@7d` / `@2w` / `@3m` (the last days, weeks, months), `@2026`, `@2026-10`, `@2026-10-21`, `@2026-10-01..2026-10-15` (either side may be left out). Queries saved, or run, by older versions have no date and don't match these |
| (status bar) | The key hints on the right (all of them with *key hints: full* in settings) are clicked to run what they say. On a narrow bar those that don't fit give way to `⋯ +N`: a click on it lists them in a menu above the bar, each with its key, picked by a click or `↑`/`↓` and `Enter` |
| `Ctrl+K ,` | Settings: language, theme, editor keys (vim), key hints, mouse, the checks, row limit, timeouts and the rest of `config.toml`'s general ones. `←`/`→` change one, `Enter` changes it or types a number; each change applies at once and is saved (see [Configuration](configuration.md)) |
| `Ctrl+K g` | Every open tab in a list, with its connection and how that is: the query running there and for how long (`running 3:12`, `cancelling…`), a transaction left open, a lost connection, or no connection. Type to find one by its name, its connection or the SQL in it; `↑`/`↓` and `Enter` go there, `Ctrl+D` closes the one selected (`Ctrl+W` deletes a word of the search) (asking first if it isn't saved), as a middle click on a tab does; the list's last line says so |
| `Ctrl+K c l` | The open connections: each with where it goes, its tabs, and a query running there, an open transaction or a lost connection. Type to find one by its name, address or a tab's name; `Enter` goes to a tab on it, `Ctrl+D` closes it (asking first, and saying when an open transaction would be rolled back): every tab on it is disconnected and stays, and isn't reconnected by its next run. While a query runs on it, it says to stop that first |
| `Ctrl+K Space` | Every message whole, the newest first (`y` copies them). A message in a pane's footer is cut off with `…` to fit; clicking it opens this too |

A tab shows its name alone (dim on the tabs not shown). A tab not saved to
the library still keeps its text as a draft, and a saved query's name
underlined in orange means its text has changed since it was saved (*edited* in `Ctrl+K`'s
list of tabs). Tabs, their
connections and cursors come back after a restart (unless
`restore_session = false`); results don't, press `F5` to re-run. The active
tab shows its whole name (up to 40 characters) and the others share what's
left; when they don't all fit, the row starts later, `‹3` saying how many
tabs are before it and `›2` after it; a click on either lists every tab, to
search by name and pick from (as `Ctrl+K g` does).

While a query that reads runs, other tabs can be used: switch to one, open
a new one, read its results, and **run queries there too**: each tab has
its own query, so tabs on different connections run at the same time.
A running tab's name gets a green `…` (`Ctrl+K g` lists them, with how
long each has run), its outcome lands in it when it's done (the status bar
says so, and one that ran at least `notify_after` seconds rings and
notifies, with the tab's name, even while you're in the terminal), its timeout and long-query notice count on while it's hidden,
and the rows a streamed result hadn't sent yet are loaded with `M`. `Esc`
stops a tab's query only in that tab. A connection runs one query at a
time, so a tab on the same connection as a running one waits: `F5` and
`Esc` there say which tab is running it and how to get there. A write, a
review or a comparison keeps every tab where it is until it's done.

**Query parameters.** Running SQL with placeholders — `:name` in any
engine, `$1` on Postgres, `?` on MySQL/SQLite, and SQLite's `?2`, `@name`
and `$name` — first asks for their values
(placeholders in strings, comments and `::type` casts don't count). Numbers
and `NULL` go in as written, anything else as a quoted string, and a value
starting with `=` is inserted as raw SQL (`=now()`). Values are remembered
for the next run. History keeps the placeholders, not the values, and leaves
out statements that set a password (`CREATE`/`ALTER USER` or `ROLE … PASSWORD`,
`IDENTIFIED BY`, `SET PASSWORD`), as the `mysql` client does.



## Editor

When focused:

| Key | Action |
|---|---|
| `←`/`→`/`↑`/`↓`/`Home`/`End`/`PageUp`/`PageDown` | Move |
| `Ctrl+←`/`Ctrl+→` (or `Alt`/`Option`) | Move by word |
| `Ctrl+Home`/`Ctrl+End` | Start / end of the text |
| `Shift` + any movement | Select |
| `Ctrl+A` | Select all |
| `Ctrl+C` / `Ctrl+X` | Copy / cut the selection; with nothing selected, `Ctrl+C` copies the cursor's line |
| `Ctrl+V` | Paste from the system clipboard (`pbpaste`, `wl-paste`, `xclip` or `xsel`), for terminals where `Ctrl+V` doesn't paste; the terminal's own paste (`Cmd+V` on macOS) works too |
| `Ctrl+Z` / `Ctrl+Y` | Undo / redo |
| `Tab` (after a word) / `Ctrl+Space` | Autocomplete; typing `.` after a table, alias or schema opens it too. After a word nothing would complete, or one typed in full (`desc`), or anywhere else, `Tab` indents instead (while the schema still loads, it waits for it). Tab never leaves the editor: `Ctrl+W w` does |
| `Tab` / `Shift+Tab` | Indent: spaces to the next stop of four, or the selected lines four in; `Shift+Tab` takes the line (or the selected lines) back out |
| `Space` `Space` | The `Ctrl+K` menu, when `leader_double_space = true`: two quick Spaces, and the first is taken back |
| `Ctrl+F` | Find and replace: `Enter`/`↓` next, `↑` previous, `Tab` to the replacement, `Enter` replaces, `Ctrl+A` replaces all |
| `Ctrl+K e -` | Comment / uncomment the selected lines (`gcc` in vim) |
| `Ctrl+K e i` | Insert a snippet or saved query at the cursor (the library window, starting at the `snippets` group) |
| `Ctrl+K m` / right-click | Menu of what you can do in the editor: copy, cut and paste first (right-clicking the selection keeps it) |
| `Ctrl+K e f` | Format the selection, or the statement at the cursor. Strings, quoted names and block comments stay exactly as written; if formatting would change anything but spacing, it's refused |
| `↑`/`↓`, `Tab`/`Enter`, `Esc` | In the completion list: choose, accept, close |

Pasting is supported, including multi-line SQL: the terminal's own paste
(`Cmd+V` on macOS, `Ctrl+Shift+V` in most Linux terminals) or `Ctrl+V`,
which reads the system clipboard itself (`pbpaste`, `wl-paste`, `xclip` or
`xsel`). Over SSH use the terminal's paste: those tools would read the
server's clipboard.

**Vim keys** (`editor_mode = "vim"` in `config.toml`): Normal, Insert,
Visual and Visual-line modes, shown in the status bar. Supported: counts,
`h j k l w b e 0 ^ $ gg G`, `i a I A o O`, `x X dd D cc C yy p P J r ~ u`,
operators with motions (`dw`, `c$`, `y3w`…), `iw` (`ciw`, `diw`, `yiw`) and
`v`/`V` with `d y c x`, `gcc` (comment the line; `3gcc` three). Redo is
`Ctrl+R`, as vim's (or `Ctrl+Y`).
Yanks also go to the system clipboard (deletes stay in vim's register), and
`Ctrl+V` pastes from it in Normal mode as in Insert mode.

Space is the leader, as in Neovim (Ctrl+K's menu), and `\` the local
leader (`local_leader` in `config.toml`): the editor's own commands, one
key after it, with Ctrl+K's letters where it has them: `\r` run, `\s` run
the statement, `\e` explain, `\a` explain analyze, `\f` format, `\-`
comment, `\v` select the statement, `\b` the statement alone, `\w` next
warning, `\i` snippet, `\q` ask AI, `\y` AI explain. Help (`?`) lists them.

## Results

When focused:

| Key | Action |
|---|---|
| `↑`/`↓`/`PageUp`/`PageDown`/`Home`/`End` | Move between rows |
| `←`/`→`, `0` / `$` | Move between columns, or to the first / last (scrolls sideways; `Shift`+wheel or a sideways wheel too). The footer shows which columns are on screen (`◀ cols 4–9 of 30 ▶`) |
| `Enter` | Show the full value of the cell (JSON pretty-printed) |
| `x` | Show the row vertically, one `column  value` line each. `↑`/`↓` scroll it and then go on to the previous / next row; `←`/`→` go straight to the previous / next row |
| `X` | All rows one column per line, like the mysql client's `\G` (`*** 1. row ***`, then `name: value`), or back to the table. `↑`/`↓` go field by field into the next row, `PageUp`/`PageDown` a row at a time. Ending a statement with `\G` instead of `;` (`select * from users\G`) shows its result this way; the next run without it goes back to the table |
| `f` | Follow the foreign key in the selected cell: the row it points to, in a pop-over (one column per line), without leaving the result. It works from a join too, when the column is a foreign key in one of its tables. In the pop-over, `e` opens the lookup in a tab of its own and runs it, `y` copies the row |
| `b` | Chart the selected column of the rows shown: count, sum, min, max and average, the trend as a sparkline, and a bar per row labelled by another column (the first 200) |
| `\|` | Pipe the rows shown through a shell command (`grep -i vilnius`, `sort -t$'\t' -k3 -n`, `jq '.[].email'`, `mlr --itsv --opprint stats1 -a sum -f total`…) and show its output |
| `o` | Open the rows (the marked ones, or those shown) in an app: a menu of formats — CSV, TSV, JSON, an ASCII table (`+--+` borders), a text table, INSERT statements — each with what opens it. By default the system's app for the type (`open` on macOS, `xdg-open` on Linux: a spreadsheet for CSV, an editor for JSON or SQL), in a window of its own while Podėlis runs on; without a desktop to show one (over SSH, a Linux console) `$PAGER`, else `less -S`, in this terminal; `[viewers]` in `config.toml` sets another per format (`ascii` for the ASCII table, else `txt`'s), or one that runs in this terminal (VisiData) |
| `s` | Sort by the selected column: ascending → descending → off (numbers by value, then text, then NULLs) |
| `/` | Filter rows (case-insensitive, any column); `Esc` clears |
| `c` | Edit the cell: type the new value, `Enter` saves, `Ctrl+N` sets NULL, `Esc` cancels |
| `a` | Add a row: a form of the table's columns (empty fields get their default; `NULL`; `=expr` for raw SQL) |
| `Space` / `d` | Mark rows / delete the marked rows (or the current one); always asks first, `t` reviews it in a transaction |
| `C` | Copy the marked rows (or all rows shown): a menu of the formats, CSV, TSV, JSON, a Markdown table, an ASCII table (`+--+`), `INSERT` statements. Markdown is selected: `C` again or `Enter` copies it |
| Right-click | Menu of what you can do here, in groups, each with its key; what doesn't apply is dimmed, and says why when chosen (`Ctrl+K` has it all, on this pane's tab) |
| `y` / `Y` or `Ctrl+C` | Copy the selected cell / row (tab-separated); `Y` and `Ctrl+C` copy the marked rows, a line each, when rows are marked |
| `e` | Export (also `export ▾` above the results): a form with where the rows go (a file or the clipboard), the format and, to a file, the rows shown or every row, and the file's name: the whole path of a new one with its time, to edit (it follows the format until you change it; without a folder it goes where exports go, without an extension it gets the format's; a file that's there already isn't written over). It offers only what can be done, and starts from the last choice, so the same again is `e`, `Enter`. `←`/`→` or a click changes a line, `↑`/`↓` moves, `Enter` runs it |
| (formats) | Every format goes through the form (`e`): CSV, JSON, SQL `INSERT` statements, an ASCII table (`+--+` borders, `.txt`; long values cut at 120 columns) and Parquet, to `podelis-export-<timestamp>.<ext>` (in the current directory, or `export_dir`) unless you name it; no key writes a file without the form. For every row of a big result, not just those loaded or a filter's, pick "every row" there or use `Ctrl+K /`: it writes the rest straight to the file as it arrives, without loading it into the grid; `Esc` stops it |
| Big exports | No export of *every row* leaves less than `export_min_free_gb` free on its disk (5 GB): one that would doesn't start, and one that gets there stops and removes its file; it's checked about every 32 MB written (rows come in pages of about that size). The rows shown only have to fit, as does every row of a result that's all loaded. While an export of every row reads, no query runs on its connection's session (it runs one at a time); Esc cancels a query running here first, then stops the export. Gigabytes here are 1024³ bytes, as sizes are shown. *Every row* first asks if the plan says it would reach `export_ask_gb` (1 GB; from the rows the plan expects, on a server, and the size of those loaded, so it's rough), and asks again at each multiple of it as it's written, and nothing reads the rows meanwhile: PostgreSQL waits, but MySQL drops the query after `net_write_timeout` (a minute by default), and a proxy may too. What's written is then kept as `podelis-export-….partial.csv`, as is what's written when anything else ends an export after a question was answered, with what ended it said. The question waits until it's answered, and comes back if another one was open; Ctrl+Q still quits. `export_max_gb` stops a file at a size without asking (off by default). The progress says the size and what's free. Where free space can't be read (not allowed there, or a mount that doesn't say) it says so and goes on without that check, and a full disk stops the export with the write's own error, removing its file. A file named `.parquet.rows` beside a Parquet export is its scratch file, counted too |
| `M` | Load 10× more rows (streamed results fetch the next pages; scripts are re-run with a bigger limit, read-only ones only); the first of the new rows is selected, so they're in sight (sorted or filtered, the first place one of them is). Pressed while a page is still coming, its rows follow that page |
| `[` / `]`, `1` `2` `3` (or click a tab) | Switch between the RESULT, MESSAGES and QUERY PLAN tabs (`F7` opens the plan with the results focused; `1` goes back) |
| `Alt+R` | Check the connection now; one that's lost reconnects (not while a query runs on it). The same key in every pane; after the server answers, an error that was the link's leaves the results, and a run given up on or replaced is no longer shown in red |
| `,` / `.` (or click `#2`) | Show the result of an earlier / later run: each query you run keeps its own (see *Earlier results* below) |
| `p` | Pin the result shown, so it's kept however many queries run after it (again unpins) |
| `r` | Other results: a script's other result sets, the results kept |
| `w` (or click the line above the result) | Go to the statement the result (or the plan) was made for, selected in the editor; on a failed run's error, to where it failed |
| `↑`/`↓`/`PageUp`/`PageDown`, `Home` / `End` | In MESSAGES: select a message (or click it). `Enter` shows all of it (or double-click), `y` / `Ctrl+C` copies it, `Y` copies every message, `Esc` clears the selection |
| `↑`/`↓`/`PageUp`/`PageDown`, `←`/`→`, `Home` / `0` | In QUERY PLAN: scroll down and across, back to the top / the left edge (`←`/`→` scroll MESSAGES across too). A plan wider than the pane says which columns show in the footer |
| click, drag, `Shift+↑`/`↓` | In QUERY PLAN: select lines (`Shift`+click extends to a line; dragging past the edge scrolls). The selection is kept by line, so scrolling keeps it whole; `y` or `Ctrl+C` copies it (else the whole plan), `Y` the whole plan, `Esc` lets go |

**Earlier results.** Each query you run (`F5`, `F6`, `s` in the navigator,
a comparison…) gets a result of its own, numbered `#1`, `#2`… on the line
above the rows, and the one before stays a key away: `,` and `.` (or a
click on its number) switch between them, and every key works on the one
shown, as on the newest: editing a cell, `M`, watch mode. That line also
says which statement the result is for (a script's result set shows the
statement that made it, not the whole script), with its lines in the editor
(`lines 12–15`; click them to select it there), and when it ran. The last
10 are kept, and the older ones go sooner when together they hold over
200,000 rows (the newest stays, however big); `p` pins one to keep it
longer (pinned numbers are green).
A run that fails says why where its rows would be, and the next run takes
its place. Re-running the result shown (`M`, after adding or deleting
rows, watch mode) replaces it. Results are kept until the tab is closed,
not over a restart.

Above the plan: the statement it's for (`EXPLAIN` or `EXPLAIN ANALYZE`),
its lines in the editor (`lines 12–15`; click them to go there), when the plan was made and
how long ago. Once that statement is no longer in the editor as it was, it
says `was lines 12–15 · edited since`.

A plan that comes as a table (MySQL before 8.0.16 and MariaDB: the classic
`EXPLAIN` columns) shows in QUERY PLAN as a grid like the result's, under its
notes, and takes the same keys: moving, `s` sort, `/` filter, `x` / `X`,
`y` / `Y` / `C` / `Ctrl+C` copy, `e` export, `|` and `o`. Editing, adding,
deleting, following a foreign key and loading more are for query results
only.

**The sandbox.** In the sandbox mode (`Ctrl+K x x s`) writes build on each
other: the first starts one transaction, kept open between runs, and each
write runs after a savepoint of its own, so the next step (and every read)
sees what the steps before it did. A step that fails is rolled back alone
and the sandbox goes on (on PostgreSQL a failed statement would otherwise
spoil the whole transaction). The status bar says `SANDBOX · N steps`
in orange. `Ctrl+K x x` then shows its steps, the rows each changed and,
per table, what changed, how long it's been open and the locks its session
holds (its row locks are held until it ends: others wait on them), and its
keys. Open 15 minutes, or past 100,000 rows changed, it says so once, in
orange and with a notification (on PostgreSQL a long transaction also holds
back vacuum). The keys:

| Key | Action |
|---|---|
| `u` | Undo the last step (`ROLLBACK TO SAVEPOINT`), one at a time |
| `d` | Discard it all (`ROLLBACK`); quitting or disconnecting asks, then does the same |
| `s` | Keep its steps as a script in a new tab (a comment says where it came from: `now()`, sequences and random values differ when it runs again), then discard it |
| `r` | Run it for real: discard it, then run the script again in manual commit, through the usual checks (production asks, destructive statements ask), and commit or roll back at the end |

MySQL saves schema changes at once (they commit the transaction), so in a
sandbox there it runs data changes only and refuses DDL with the reason.
Tables a rollback can't undo (MyISAM, MEMORY: not InnoDB) keep a write at
once, so the sandbox and rollback-only refuse a statement that writes one,
naming it. A bare name counts in whichever database has such a table (the
session may have changed database since, with `USE`); `shop.audit` is that
database's alone, so naming the database gets past a namesake elsewhere.
The tables are read with the catalog, every database's, again after DDL.
On a SQLite file the sandbox works on a copy of it (`VACUUM INTO`, made at
its first write, in the config folder's `sandbox/`): the original isn't
touched or locked meanwhile, schema changes are allowed, and the copy is
deleted when the sandbox ends; *run it for real* writes the original. A
database in memory has no file to copy: there the sandbox's transaction
holds its write lock.

**Long queries.** A query running 10 minutes says so once in the status
bar, with how to cancel it (`Esc` in its tab), and in a notification while
you're in another window. It never asks a question that would take the
keys you're typing. `long_query` in the settings sets when, `0` never. `query_timeout` cancels any query after that many seconds, on
connections without a Timeout of their own. A query that fails on
something the server is too old for says so after the server's error
(`EXPLAIN ANALYZE needs MySQL 8.0.18 or newer; this server is MySQL
5.7.44`), and so does the syntax check under the editor: MySQL's CTEs,
window functions, `LATERAL`, `JSON_TABLE`, `INTERSECT`, MariaDB's `ANALYZE
SELECT`; PostgreSQL's `MERGE`, `JSON_TABLE`, `ANY_VALUE`, `WITH TIES` and
others.

**AI explain.** `Ctrl+K y y` sends the statement at the cursor (or the
selection) to a model with the tables it uses, as asking does; what it
says the statement does, step by step, and what looks wrong in it (with
the query it would write instead) shows in a pop-over. Nothing runs.

**Asking in plain language.** A question about the tab's connection is a
comment in the editor that starts with `?`: `-- ? revenue per country
last month` (`--?`, `/*? … */` over several lines, `// ?` on MongoDB).
`Ctrl+K q` on it asks it; on any other line it starts one there (`-- ? `,
the cursor after it; from another pane, at the end). A model you've set up
([AI models](configuration.md#ai-models)) writes the SQL, and it lands
right under the question, after a `-- ↳ <model>` line and what the model
said about it, as comments; asking the same line again replaces that
answer (only one so marked: SQL you wrote there stays). **It doesn't run**: read it, then `F6` runs it. The status
bar shows the answer coming (`Esc` stops waiting, once it has nothing
else to do: a running query, a filter, a selection or vim's mode come
first; stopping also stops the model's work), and how many tokens it
took. The model sees only the tables that matter for the question, never
rows; its SQL is checked against the schema first, and names still not
found are marked `-- CHECK:` above it. What the model had to assume
(`-- assumed: orders.total means 0 for free orders`) is kept in the
project's memory, not confirmed: `Ctrl+K y k`, then `c` if it's right. Facts
in the memory (`podelis memory`) are shown to the model with the tables
they're about. A model that isn't on this machine
sees a project's schema only if you allow it: the first time, a question
asks whether to send it this once (`y`) or always for the project (`a`);
`n` or `Esc` say no. It may come while you type, so keys in its first
moment don't count, and it waits for any other question already open.
Asking works on saved connections, since the gateway opens them itself;
`podelis ask` does the same from the command line. The SQL goes to the
tab you asked in, even if you've moved to another meanwhile (closing that
tab, or switching project, stops the question). What's in the editor is
kept as it is, except that a last statement left without its `;` gets
one, so the two don't run together (not in a MySQL script using
`DELIMITER`).

**Snippets** are saved queries in the `snippets` group (save one with
`Ctrl+S` as `snippets/recent orders`). Typing the start of a snippet's name
offers it in autocomplete, and choosing it inserts its SQL; `:parameters` in
it are asked for when you run.

**Footers.** Each pane has its own: the editor's says what a key or click
there did (copied, nothing to run, a plan waiting for the running query…)
and holds the transaction modes; the results' says the same for keys there,
the run's progress and outcome, then the selected cell. The status bar at
the bottom is for the connection, key hints and everything else. A footer's
message goes with the next key; MESSAGES keeps it. At the status bar's
right end, while no message needs the room: whether AI is on (`AI off`
with no model in `config.toml`, else `AI` and the default model's name),
and `· asks to share` when that model isn't on this machine and the
project keeps its schemas to local ones, so `Ctrl+K q` would ask first
(see [AI models](ai.md)).

**Menus.** Right-click a pane for a menu of what you can do there, at
the pointer, in groups, each item with its key — a quick way to learn the
shortcuts (a key opens Ctrl+K's window instead, on that pane's tab; see
*The command menu*). It is made from that tab: its groups, in their order,
with what works in the pane (a Ctrl+K group's commands in its place; the
editor's starts with copy, cut and paste), so the window and the menus
never list different things. In the results and the navigator it has only
what the pane's own keys do. An item's
key works while the menu is open. What doesn't apply
stays in its place, dimmed, and says why when it's chosen (`Edit this cell` on
a read-only connection, `Roll back` with no transaction); what deletes is last,
apart. A menu too long for the terminal drops its separators, then scrolls
(its title then says which item you're on). The status bar shows the key
next to `^K keys`, and the results pane has `menu ▾` right of its tabs to
click, with `export ▾` beside it while rows are shown.

The results' menu leads to smaller ones: *Copy the rows as* (`C`, Markdown selected, so `C` again or `Enter` copies it), *Export*
(`e`, `export ▾`: a form, to a file or the clipboard), *Open in an app* (`o`: each
format with what opens it, an app or a pager in the terminal), and *Other
results*: a script's other result sets, the results kept from earlier runs,
and pinning. Formats are always in the same order. The editor's menu starts
with Copy, Cut and Paste, and ends with *All commands…* and closing the tab; the
results pane's, with messages or nothing run yet, offers its tabs, copying
the messages or the plan, and zoom. The panes' commands are in the palette
too (`Ctrl+K /`), with the key and where it works, in longer words where a pane's menu
can say less; choosing one there goes to that pane, so a filter takes what you
type next. Over a menu or the keys (`F1`), the wheel moves too.

**The commands run.** A click, a menu item or the palette does what the
key does, and the footer says no more than after the key. The commands run
from the palette, a menu or Ctrl+K's letters are kept like a shell's
history: the palette lists them first, the newest at the top and marked
`↺`, so `Ctrl+K /` then `Enter` runs the last one again, and typing finds
those run lately first. They're kept between sessions in `commands.jsonl`
beside the query history (the commands' names only, never SQL).

Cells can be edited, and rows added or deleted, when the result comes from
a plain `SELECT` on one table (no joins, grouping or computed columns) that includes the table's
primary key. The generated `UPDATE … WHERE <primary key> = …` goes through
the usual checks: production connections ask first, read-only ones refuse.

**Reviewing writes.** When a write needs confirming (production
connections, or `UPDATE`/`DELETE` without `WHERE`, `DROP`…), press `t`
instead of `y`: it runs after a `BEGIN`, then shows how many rows changed —
`c` commits, `r` rolls back, `Esc` leaves the transaction open so you can
check the changes with SELECTs first (`Ctrl+K x c` commits, `Ctrl+K x r` rolls back).

**Watch mode.** Ctrl+K, then "Watch", runs the last query again every 2,
5, 10, 30 or 60 seconds, like `watch`: for a queue draining, replication
lag or a migration's progress. Rows new or changed since the run before
are marked with an orange `◆` (matched by the first column when it tells
rows apart), and the status bar counts them. Only reads can be watched;
`Esc` (once it has nothing else to do: a results filter goes first, and
in vim mode it's vim's), "Stop watching" in Ctrl+K, running something
else, another tab or an error stops it.

**Production: whole big tables ask first.** On a production connection, a
read whose plan reads a whole table of `guard_rows` rows or more (a
million by default; 0 turns it off) asks before running, naming the table
and about how many rows. A `LIMIT` that stops the read early (no filter
or sort in the way) doesn't count. SQLite knows a table's rows once
`ANALYZE` has counted them (in `sqlite_stat1`); before that its tables
aren't sized, and nothing asks.

**Connection info and activity** (command palette, or bind keys to
`connection_info` / `activity`): the info panel shows the server version,
the user and database you're really on, schemas, time zone, encoding,
isolation level, timeouts, read-only state, backend id, TLS version and
cipher, and the current latency — click the connection status in the top
bar to open it. The activity monitor lists the server's sessions (Postgres
`pg_stat_activity`, MySQL's process list) with their state, time, what
they wait on and who blocks them (PostgreSQL's `pg_blocking_pids`;
MySQL's InnoDB row lock waits, and on MySQL 8 its metadata locks, as an
`ALTER TABLE` waiting for a transaction that read the table), refreshing
every 2 s: `Enter` shows a
session's full query, `c` cancels its query, `x` ends the session (both ask
first; read-only connections refuse). **Check the connection** (`Alt+R`) checks it now and reconnects a lost one. **Server load** (`Ctrl+K s l`)
reads the server's own statistics: on PostgreSQL connections in use of the
most, running queries, sessions waiting on locks or idle in a transaction,
the longest running query, the cache hit ratio, commits and rollbacks,
deadlocks and the database's size; on MySQL the same from `SHOW GLOBAL
STATUS`; on SQLite and DuckDB the file's size and its pages or memory.
Under them, on PostgreSQL and MySQL, the ten statements that took the
server longest over all their runs, each with its runs, the time a run
took on average and its rows: from `pg_stat_statements` where it's
installed (and in `shared_preload_libraries`), and MySQL's statement
digests where `performance_schema` is on (MySQL's default, not MariaDB's).
Where they aren't kept, it says why. Pressed again, it reads them again. The **connection heartbeat** checks
an idle connection regularly, so a drop is noticed (and reconnected) before
your next query: switch it on or off from the palette ("Connection
heartbeat", or bind `heartbeat`), with `keepalive = 60` in `config.toml`
as the interval and default (0 = off). While it runs, the status bar
shows `♥` before the connection; a failed check turns it red, with `×`
and **connection lost**, until the next successful check or query. Without
it, a run after a minute with none (or after *connection lost*) first
checks that the server answers: a link that died meanwhile fails in 5 s,
with nothing run, instead of leaving the query waiting. Once it's
*connection lost*, Podėlis checks again every few seconds (and when you
do something), heartbeat or not, and says when the connection is back;
`Alt+R` checks at once. Each connection keeps its own state:
a tab on another connection isn't marked lost by this one. "Copy diagnostics" in the palette
copies versions, terminal and settings for a bug report — no hosts, users
or SQL.

**Pipes and viewers.** `|` sends the rows shown (after filtering and
sorting) to a command's standard input as TSV with a header line — one row
per line, tabs and line breaks inside values written as a space and `\n`,
`NULL` as an empty field. Commands named `jq`, `gron`, `jaq`, `gojq` or `fx`
get JSON instead. The command runs through your shell (`sh -c`), so
pipelines work: `| grep LT | sort | uniq -c`. `o` writes
the rows to a file in the `opened` folder of Podėlis's config folder (yours
alone; files there go after a day) and opens it in its app, which Podėlis
doesn't wait for. A viewer set with `terminal = true` gets the terminal
instead, and Podėlis comes back when it exits.

**Mouse:** click a pane to focus it, a tab to switch to it, `+` for a new
tab (`‹N` / `›N` for the list of them all), the editor to place the cursor
(drag to select; past its top or bottom edge it scrolls, and keeps scrolling while held there), a result cell, a
message or a schema item to select it (clicking the navigator's tree, or
the rows, while typing their filter ends the typing: keys then go to what
was clicked), a result's `#2` to show it; double-click opens a cell or a
message, or expands a table; the wheel scrolls. Your terminal's own text selection then needs `Shift` (or
`Option` on macOS); `mouse = false` in `config.toml` turns this off.

Copying uses your system's clipboard tool (`pbcopy`, `wl-copy`, `xclip` or
`xsel`), which works in any terminal and for any size. Over SSH, or
without one, it uses the OSC 52 terminal escape sequence, which most
modern terminals support; in tmux, enable it with `set -g set-clipboard on`.
Many terminals drop an OSC 52 copy over about 100 kB, so a bigger one over
SSH says so: export it instead.

## Navigator

When focused:

| Key | Action |
|---|---|
| `↑`/`↓`, `PageUp`/`PageDown`, `Home`/`End` | Move by a row, a page, or to the first / last |
| `/` | Filter tables, views and functions by name (or click the filter line): the name itself first, then names starting with it, then those with a word starting with it (after `_`, `.`, `-`), then the rest, each by name. While typing, `↑`/`↓` pick among what's left and `Enter` opens the one picked (the filter stays), `Tab` stops typing with the filter and the one picked kept (so `d`, `s`, `a`, `f` act on it); a paste goes into it; `Esc`, or a click on its `×`, clears it, the one picked staying picked |
| `o` | Order the tables by name, by rows, or by size on disk (indexes included; the size then shows instead of the rows). Both are the server's estimates; SQLite has no sizes, and rows once `ANALYZE` has counted them |
| `Enter` / `→` | Expand a table: its columns (with `→ table.column` for foreign keys) and indexes, scrolled into view; on a function, show its definition |
| `←` | Collapse |
| `d` | Show the definition (on a column or index too, its table's): `CREATE VIEW`, the function source, or a table's overview: its columns, keys, foreign keys with their ON DELETE / ON UPDATE (listed on their own too), checks and indexes (SQLite: its stored `CREATE TABLE`, its foreign keys listed after it in comments). In it, `c` shows a PostgreSQL or MySQL table as the server writes it (MySQL's `SHOW CREATE TABLE`; PostgreSQL's from its own functions, with its indexes, triggers, policies and comments after it), and `c` again goes back; `←`/`→` show the previous / next table's (the navigator's selection follows), `y` copies what's shown |
| `s` | Add `SELECT * FROM <table> LIMIT 100;` at the end of the editor and run it (only it, as `F6` would). A last statement left without its `;` gets one first (before a comment after it), so the two stay apart. The keys stay in the navigator, for the next table |
| `a` | Update the table's statistics for the planner, the same way: `ANALYZE` (PostgreSQL, SQLite), `ANALYZE TABLE` (MySQL); not on DuckDB, which keeps them itself |
| `f` | Related tables: the table's own foreign keys, what it points to and what points to it, each as the join it makes, `invoice.customer_id → customer.id`, the arrows lined up. A neighbour's links are its own: `f` on it |
| `y` / `Ctrl+C` | Copy the selection's name as SQL writes it: a table with its schema (`public.orders`), a column, an index or a function |
| `r` | Refresh (also happens automatically after DDL, `USE` and `SET`) |
| `.` | Show or hide system tables (`pg_catalog` and `information_schema`; MySQL's `information_schema`, `performance_schema`, `mysql` and `sys`; SQLite's `sqlite_schema` and `sqlite_*`) in a SYSTEM section |
| `Space` | Ctrl+K's menu of letters |
