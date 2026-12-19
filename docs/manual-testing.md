# Manual testing

The automated tests (`./scripts/check.sh`) cover the logic and the drawing,
but not real terminals, real servers over a real network, or tables with
millions of rows. Before a release, go through the checklist below against
some of the data sets here.

## Test data

### Generated: any size, in seconds

**PostgreSQL: pgbench** comes with Postgres:

```sh
createdb bench
pgbench -i -s 100 bench   # pgbench_accounts: 10M rows (scale 1 = 100k), ~1.5 GB
```

`pgbench_accounts` has only a primary key, so filtering on any other column
is a big sequential scan.

**PostgreSQL: `generate_series`**

```sql
create table events as
select g as id, now() - g * interval '1 second' as at,
       md5(g::text) as payload, (random() * 1000)::int as user_id
from generate_series(1, 5000000) g;
```

**MySQL: sysbench**

```sh
sysbench oltp_read_only --mysql-user=root --mysql-db=bench --table-size=10000000 prepare
```

**SQLite: a recursive CTE**

```sql
create table big as
with recursive n(i) as (select 1 union all select i + 1 from n where i < 5000000)
select i as id, hex(randomblob(16)) as payload, abs(random()) % 1000 as user_id from n;
```

**TPC-H** (`dbgen`): the standard benchmark schema, for any engine. At
scale factor 1 it's about 1 GB, with 6M rows in `lineitem`, and its joins
give interesting plans.

**MySQL: employees** (github.com/datacharmer/test_db): `mysql < employees.sql`
loads about 300k employees and 2.8M salaries, with real foreign keys.

### Public servers with real data

Read-only servers that scientific projects run for anyone to query. They're
also how to test over a slow, remote link. The logins are the ones the
providers publish; if one fails, check their documentation, since they
change now and then. Keep queries reasonable: these servers are shared, and
some cancel long queries.

| Database | Engine | Connect |
|---|---|---|
| RNAcentral (RNA sequences, tens of millions of rows) | PostgreSQL | `podelis postgres://reader:NWDMCE5xdipIjRrp@hh-pgsql-public.ebi.ac.uk:5432/pfmegrnargs` |
| Ensembl (genomes, hundreds of databases) | MySQL | `podelis mysql://anonymous@ensembldb.ensembl.org:3306`, then `SHOW DATABASES` and `USE` one |
| UCSC Genome Browser | MySQL | `podelis mysql://genome@genome-mysql.soe.ucsc.edu/hg38` |
| Rfam (RNA families) | MySQL | `podelis mysql://rfamro@mysql-rfam-public.ebi.ac.uk:4497/Rfam` |

### Real data to load yourself

For writes, transactions and comparisons, which the public servers don't
allow:

- **MusicBrainz**: the music encyclopedia as official PostgreSQL dumps,
  tens of GB with real foreign keys. The best real Postgres database to test
  against.
- **Stack Exchange data dump** (archive.org): posts, users and votes as XML.
  Start with a small site; Stack Overflow itself is hundreds of GB.
- **OpenStreetMap**: country extracts from Geofabrik, loaded with
  `osm2pgsql`.
- **IMDb datasets** (datasets.imdbws.com): TSV files with up to tens of
  millions of rows. Load them with `podelis --import`, which tests the
  import too.
- **NYC taxi trips** (NYC TLC): hundreds of millions of rows as Parquet or
  CSV; load one month.
- **Wikipedia dumps** (dumps.wikimedia.org): `page`, `categorylinks` and
  more as MySQL dumps; a small-language wiki is a manageable size.
- **data.gov.lt**: Lithuanian open data, much of it CSV for `--import`.

## Checklist

Each item says what to do and what should happen. Note the terminal, the
OS and the server version when something is off.

### Connecting

- [ ] Connect with a URL from the command line, with a saved connection
  (`podelis -p <project> <name>`) and to a SQLite file.
- [ ] `Ctrl+K p p` (or a click on the project's name): projects, connections
  and settings side by side. `→`/`←`
  move between the panes, the settings follow the selected connection,
  `Enter` on a connection makes it this tab's (`t`: in a new tab),
  `e` edits it in place, `Esc` goes back to the tabs unchanged. At 80
  columns two panes show, and they don't overlap.
- [ ] Paste a URL into the connection form: the fields fill in.
- [ ] `podelis --test <name>` and `Ctrl+T` in the connection form: each step
  (SSH, DNS, TCP, login, TLS, latency) with its timing. With a wrong
  password or host, the failing step comes with a hint.
- [ ] Through an SSH tunnel.
- [ ] Quit with tabs on two connections and start again: tabs, connections,
  cursor positions and expanded tables come back.
- [ ] `podelis doctor`.
- [ ] A Supabase project: the dashboard's session-pooler URL (port 5432,
  user `postgres.<ref>`) connects over TLS (`podelis --test` says so);
  `storage`, `realtime`, `vault`… are under the navigator's system
  section, `auth.users` reads. The transaction pooler's URL (port 6543)
  is refused at once, saying to use 5432 on the same host.
- [ ] Start Podėlis with its config folder `chmod 755`: it's `700`
  afterwards (`ls -ld ~/Library/Application\ Support/podelis`), the files
  in it `600`.

### Big results

- [ ] `select * from pgbench_accounts` (10M rows): the first rows show at
  once, scrolling loads more, `M` loads more at once (the first new row is
  selected, so they're in sight, sorted or filtered too; `M` while a page
  is coming says so, and its rows follow that page), and memory stays
  reasonable.
- [ ] Run another query while rows are still streaming: the stream is
  cancelled on the server (check with the activity monitor, `Ctrl+K s s`).
- [ ] Sort (`s`), filter (`/`), export (`e` opens the form; `J`, `i` do nothing), and pipe through
  `sort | uniq -c` (`|`) on a large result.
- [ ] Open the rows (`o`) as each format, on macOS and on Linux: CSV in a
  spreadsheet, JSON and SQL in an editor, each in its own window while
  Podėlis keeps the terminal; a `[viewers]` entry with `terminal = true`
  (`vd`) runs in the terminal and Podėlis comes back after it. A program
  that isn't installed says so in the status bar; `podelis doctor` lists
  the viewers.
- [ ] The ASCII table (`+--+`): from `e` or `export ▾` to a `.txt` file, copied
  (`C`, or Ctrl+K `/` "Copy the rows as an ASCII table") and opened (`o`), it
  lines up with Lithuanian and wide (CJK) text, `NULL`s say so, a cell
  with line breaks (or a log's ANSI colours) stays one line and lines up,
  and a huge JSON cell is cut with `…` at
  120 columns (a long column name stays whole). It opens with `[viewers] ascii`, else with what `txt` uses.
  "Export every row" doesn't offer it.
- [ ] A wide table (many columns): sideways scrolling, and the record view
  (`x`).
- [ ] Over a slow link (a public server): the UI stays responsive while a
  query runs, and `Esc` cancels it. Zoomed (`Ctrl+W z` on
  the statement), the first `Esc` leaves the zoom and the status bar says
  the query still runs; the second cancels it.
- [ ] A dropped link (turn the VPN off, or `docker pause` the server's
  container): after a minute idle, F5 or F7 fails in about 5 s with "the
  server doesn't answer" and *connection lost* in red; during a query,
  `Esc` says the cancel didn't get through (orange) and `Esc` again stops
  waiting. Back online, the next run reconnects and the dot is green.
- [ ] *Connection lost*, then the server back without touching anything:
  within a few seconds the dot is green and the status bar says "The
  connection is back". A server stopped when Podėlis starts (the session
  reopened): F5 once it's up connects and runs, no restart needed.
- [ ] A server that's down: connecting to PostgreSQL and to MySQL says
  "can't reach …: connection refused" at once, not "pool timed out" after
  10 s (MySQL's `performance_schema.host_cache` shows no handshake errors
  afterwards).
- [ ] A long query in one tab, another tab (another connection) shown:
  `Esc` there doesn't stop it, it says "Tab “…” on <connection> is running a
  query: Alt+N goes to it, Esc there stops it" (N: that tab's number); in its own tab `Esc` stops it (MySQL: no
  "Unknown thread id").

### Scripts and result sets

- [ ] Run `select count(*) from a; insert …; select * from b where false;
  select 1` as one script: `RESULT 3/3` shows, and `<` / `>` (or clicking
  the RESULT tab) step through the three sets. The empty one shows its
  columns.
- [ ] Run three queries one after another, one of them failing: `#1`
  and `#2` show above the rows with the statement and `lines …`, and the
  failed one says why where its rows would be (the next run takes its
  place). `,` / `.` and clicking a number switch; clicking `lines …`
  selects the statement in the editor. On an earlier result, `c` edits
  its own table and `M` re-runs its own query (with its own `:param`
  values). `p` pins one: it stays after ten more queries.
- [ ] `podelis <conn> -e "select 1; select 2"` prints both tables; with
  `-f json` two arrays (`| jq -s length` says 2); with `-f csv` only the
  last one, and stderr says one earlier set was left out.
- [ ] Exit codes (`echo $?`): a SQL error 1, an unknown saved connection
  2, `drop table t` without `-y` 3, a host that doesn't answer 4, `select
  pg_sleep(…)` past the connection's timeout 5.

### Errors, hints and lint

- [ ] Paste a multi-megabyte script (a dump's `INSERT`s): typing, moving
  the cursor and scrolling stay smooth at the top and at the bottom, and
  hints still appear after a pause.

- [ ] A typo in a table name: after a pause the server's error is
  underlined (`SERVER`). Inside an open transaction, the parser's hint
  (`HINT`) is shown instead.
- [ ] `select * from t where x = null`, `delete from t`,
  `select * from a, b`, `… not in (select …)`,
  `… = (select id from t limit 1)`: each gets a `LINT` warning that points
  at the right words. `lint = false` turns them off.
- [ ] Several of them in one script: the label reads `LINT 1/3`, and
  `Ctrl+K e w` moves the cursor to each in turn, back to the first after
  the last.
- [ ] MySQL: `select 'a' || 'b'` gets a `pipes-or` warning and returns `0`,
  as in the `mysql` client. After `set sql_mode = 'ANSI'` and a pause, no
  warning, and it returns `ab`.
- [ ] MySQL 5.7 (`docker run -e MYSQL_ROOT_PASSWORD=pw -p 3307:3306
  mysql:5.7`): `explain analyze select 1`, `analyze select 1`, a `WITH`
  query, `select row_number() over (order by 1)`: the error (and the hint
  under the editor, after a pause) ends with what it needs ("EXPLAIN
  ANALYZE needs MySQL 8.0.18 or newer; this server is MySQL 5.7.44"). A
  typo elsewhere in the script, or a column named `lateral`, gets no such
  note. PostgreSQL 14: `merge …` the same way.
- [ ] Confirmations: `with d as (delete from t returning *) select * from d`
  (PostgreSQL) asks first; `explain delete from t` doesn't;
  `alter table t alter column c drop default` doesn't;
  `alter table t drop column c` does.

### Query plans

- [ ] F7 on `select * from events where user_id = 5`: the findings at the
  top point (`◀ 1`) at the sequential scan. After
  `create index on events (user_id)`, F7 again: the scan finding is gone.
- [ ] Ctrl+K a (EXPLAIN ANALYZE) on a join of big tables: the slowest step
  with its share of the time. After a big `insert` without `ANALYZE`, a row
  estimate far off the actual count.
- [ ] A sort bigger than `work_mem` (`set work_mem = '64kB'`, then sort a
  big table): "Sort spilled to disk".
- [ ] MySQL: F7 and Ctrl+K a on a full table scan of a big table.
- [ ] SQLite: F7 on a join without an index on the inner table: "Full scan
  of … for every row of the outer loop".
- [ ] A long plan: click a line, drag past the bottom (it scrolls, and stops
  at the last line), scroll back up, `y`: every selected line is copied, the
  ones out of sight too; `Shift+↓` extends, `Esc` lets go, `Y` copies all.

### Writes and safety

- [ ] On a production connection, an `update` asks first; `t` runs it in a
  transaction to review, then Ctrl+K x c commits or Ctrl+K x r rolls back.
- [ ] A read-only connection refuses writes, and the server enforces it too.
- [ ] Transaction modes (`Ctrl+K x x`): manual commit holds writes until Ctrl+K x c;
  rollback-only shows how many rows changed and rolls them back.
- [ ] Quitting or disconnecting with a transaction open asks first.
  Disconnecting (`Ctrl+K c d`) always asks, in orange when it would roll back
  a transaction or cancel the query running in that tab (and says so).
- [ ] Edit a cell (`c`), add a row (`a`), delete marked rows (`d`) on a
  table with a primary key.
- [ ] A connection's query timeout cancels a long query on the server.

- [ ] Sandbox on a SQLite file: the first write says it copies the file;
  meanwhile `sqlite3 file 'insert …'` from a shell works (not locked) and
  the original doesn't have the sandbox's rows; *run it for real* writes
  them there; `sandbox/` in the config folder is empty afterwards.
  `Ctrl+K x x` on PostgreSQL shows the locks it holds; left open 15 minutes,
  it says so once.
- [ ] Sandbox (`Ctrl+K x x s`) on PostgreSQL: three inserts, one failing
  (a duplicate key) in between: the footer counts the steps, the failed
  one is said and the others stay. From `psql` meanwhile the rows aren't
  there and an UPDATE of one waits (a row lock). `Ctrl+K x x`: `u` undoes the
  last, `s` puts the script in a tab, `r` runs it again in manual commit
  and asks to commit. Quitting with a sandbox open asks first. MySQL: an
  `ALTER TABLE` in a sandbox is refused with the reason.

### Comparing connections

Use two databases with the same tables, e.g. `pgbench -i -s 10 a` and
`pgbench -i -s 20 b`, then change one: add a column, an index and a table.

- [ ] Open both in tabs (`Ctrl+K c o`), then Ctrl+K, `/` and type "compare":
  "Compare the schema with …" lists what's only on one side and what
  differs, with the SQL to align the other side. `y` copies it; `e` opens
  it in a tab on the other connection, where running it makes the schemas
  match (compare again: they match).
- [ ] "Compare the query's rows with …" on `select * from pgbench_branches`
  after updating a row on one side: the changed pair (`≠`), and rows only
  on one side (`−` / `+`).
- [ ] Comparing a write is refused.
- [ ] A schema with hundreds of tables (MusicBrainz): how long the
  comparison takes.

### Long-query notification

- [ ] Run `select pg_sleep(15)` (MySQL: `select sleep(15)`) and switch to
  another window: when it ends, the terminal rings and shows a desktop
  notification. Staying in the terminal: no notification.
- [ ] Try it in each terminal below; note which show the notification.
- [ ] `long_query = 10` (`Ctrl+K ,`): a 15-second query says once in the
  status bar "Tab … on …: its query has run 0:10. Esc there cancels it",
  and notifies from another window; typing meanwhile (even `y`) goes into
  the editor and cancels nothing.
- [ ] `query_timeout = 5`: a 15-second query on a connection without a
  Timeout is cancelled at 5 s ("timed out"); `Ctrl+K s i` shows "5 s
  (query_timeout, for every connection)". With Timeout `0` on the
  connection, it runs to the end.

### Schema navigator and server tools

- [ ] A big catalog (Ensembl, MusicBrainz): the navigator loads and filters
  (`/`) quickly, the best matches first (`produc`: the names starting with
  it, `production_log` and `products`, then those with a word starting
  with it, `alternative_produce`, then the rest); expanding a table shows
  indexes and foreign keys; `d` shows definitions.
- [ ] SQLite: a mistyped file path in the form says it doesn't exist and
  creates nothing; Enter again creates and opens it. `podelis typo.db -e
  "select 1"` refuses without `--create` (`--yes` isn't enough). `Ctrl+T` on
  a missing file creates nothing. Delete a database file a session uses and
  restart: "doesn't exist (moved or deleted?)", and no empty file appears.
- [ ] System tables (`.` in the navigator): a SYSTEM section with
  `pg_catalog.*` and `information_schema.*` (PostgreSQL), the four system
  databases (MySQL) or `sqlite_schema` (SQLite); `.` again hides it. On a
  big PostgreSQL catalog, note how long loading takes with them shown;
  completion offers them only while shown.
- [ ] Follow a foreign key (`f`) on the employees database: the row shows
  in a pop-over (also from a join of two tables), `e` opens it in a tab;
  on a column that isn't one, the message lists those that are.
- [ ] A script of several statements: `Ctrl+K e v` (and right-click →
  *Select the statement*) selects the one under the cursor or pointer;
  `Ctrl+K e b` shows it alone, `F5` there runs only it, moving out of it
  shows the next, `Esc` returns. Run the script: the line above each result
  set shows the statement that made it, and a click there selects only
  that statement. Drag a selection up past the editor's top edge: it
  scrolls up and keeps selecting (past the bottom, down), and goes on
  scrolling with the pointer held still there. The mouse wheel
  scrolls the editor
  without losing a selection (click the statement line above a plan, then
  scroll).
- [ ] The activity monitor (`Ctrl+K s s`): sessions show, and cancelling or
  ending one works. A session waiting for a row another one's open
  transaction changed shows "blocked by" that one (PostgreSQL, MySQL).
- [ ] Connection info (`Ctrl+K s i`).
- [ ] Server load (`Ctrl+K s l`): each line a value, none "not readable", on every engine.
  On PostgreSQL and MySQL, the longest-running statements under them, or
  (no `pg_stat_statements`, MariaDB's `performance_schema` off) why they
  aren't kept.

### AI models and the gateway

With a real key (a few cents) and, if you have it, Ollama:

- [ ] `podelis gateway models` lists the models and where each key comes
  from; `podelis gateway test` answers in seconds; a wrong key says "the
  key was refused".
- [ ] `podelis gateway context prod "…"` on a big schema (TPC-H, IMDb):
  the tables are the ones the question needs, with their joins, in a few
  thousand tokens.
- [ ] `Ctrl+K q` in the app: on an empty line it writes `-- ? `; type a
  question, `Ctrl+K q` again: the answer's progress in the status bar, the
  SQL right under the question after `-- ↳ <model>`, not run; `F6` runs it.
  Ask the same line again: the answer is replaced, SQL of your own under
  a question isn't.
  `Esc` while asking stops it; switching tabs meanwhile still puts the SQL
  in the tab asked from.
- [ ] A provider's model with a question the words can't link to a table
  ("how much did the stores earn" on Pagila, no memory facts): it looks up
  `payment` itself, and the SQL's comment says "it also looked at:
  payment". `tools = false` on the model: it says what's missing instead.
- [ ] `podelis memory add customer also called client`, then ask "how
  many clients": `customer` is chosen (`podelis gateway context` shows
  why). `revenue defined as sum(payment.amount)`: "revenue per store"
  uses it.
- [ ] A fresh build (or a Homebrew update) on macOS, then `Ctrl+K q`: while
  the keychain's Allow dialog waits, the status bar says so.
- [ ] `Ctrl+K y y` on a statement (one with a wrong join, too): a pop-over
  says what it does, step by step, and what looks wrong, any query it
  suggests indented as written; the editor isn't touched and nothing runs.
  Closing the tab meanwhile doesn't stop it.
- [ ] A provider's model on a project that doesn't share its schema: the
  question to send it (`y` once, `a` always; `share_schema = "all"` saved).
- [ ] `podelis memory learn` on a real repository's migrations; a fact
  added with `podelis memory add` shows in `podelis gateway context` for a
  question about its table; a model's `-- assumed:` fact waits in
  `Ctrl+K y k` (orange) until `c`.
- [ ] An agent through `podelis mcp` (Claude Code): the tools work, a
  write is approved in the app, Agent activity shows the session. With the
  gateway stopped first, the agent's first call starts it.
- [ ] `podelis memory add customer excluded by default active = false`:
  "how many customers" leaves them out. A fact about
  `gone_table.col`: `podelis gateway context` lists it as maybe stale.
- [ ] A PostgreSQL connection shared as *write in a sandbox*: have an
  agent insert rows, update them, and read them back; from `psql` meanwhile
  nothing shows. One failing call (a duplicate key) leaves the rest. In
  the agent activity (`Ctrl+K`, then "agent") its calls say "in the sandbox", and `s` in its session gives
  the script. Close the agent: the transaction is gone (`pg_stat_activity`
  shows no idle-in-transaction session).
- [ ] Refusals say why, engine by engine: `PRAGMA table_info(t)` on SQLite
  ("describe_table tells…"), `SELECT load_file('/etc/passwd')` on MySQL
  ("reads a file on the server"), `SET …` anywhere (its own transaction),
  while a PostgreSQL column called `attach` reads fine. On MySQL, as a
  read-only agent: `SELECT 1 /*! INTO OUTFILE '/var/lib/mysql-files/x' */`
  is refused as an executable comment, and no file appears on the server;
  `SELECT 'it\'s'` is refused (write `'it''s'`). On PostgreSQL
  `SELECT set_config('standard_conforming_strings', 'off', false)` is
  refused.
- [ ] `podelis gateway status` after 30 min with nothing connected: not
  running.
- [ ] The status bar's right end: `AI off` with no `[[models]]`; `AI
  claude` with one; `AI claude · asks to share` on a project that keeps
  its schema to local models; gone while a message shows, back after.
- [ ] `Ctrl+K y k`, `e` on a fact: it opens whole, filled in; change its
  value and `↵`: the list shows it changed (and confirmed, if it was a
  model's guess), `podelis gateway context` uses the new wording, and
  `podelis memory list <new word>` finds it. `Esc` while changing keeps it.
  `podelis memory edit <n> …` does the same from the command line.
- [ ] `cargo test retrieval -- --nocapture`: a line per database
  (recall 100%, precision over 30%).
- [ ] A typo in a `[[models]]` entry (`api = "ollama"`): `podelis gateway
  models` shows the parse error, not "no models are set up".

### Tabs

- [ ] A 15-second query in one tab, another tab shown, the terminal in
  front: when it ends, a bell and a notification "Query 1: …".
- [ ] Two tabs on different connections (a PostgreSQL and a MySQL one):
  `select pg_sleep(20)` in one, `select sleep(20)` in the other, both at
  once; each tab's name gets the green `…`, `Ctrl+K g` shows both
  running, `Esc` in one stops only it. A third tab on the first one's
  connection: `F5` there says which tab holds the connection.

- [ ] `Ctrl+K c l` with three tabs on two connections (two on one): both
  listed with their tabs, the shown one marked `(this one)`; typing a
  tab's name finds its connection, `Enter` goes there. `Ctrl+D` on the
  other one asks (naming its tabs), `y` closes it: its tab stays,
  unconnected, and `F5` there doesn't reconnect by itself. With a
  transaction open the question says it's rolled back; with a query
  running it says to stop it first.
- [ ] Renaming a tab (`Ctrl+K t r`): `Ctrl+C` copies the name,
  `Ctrl+U` then `Ctrl+V` (and the terminal's own paste) puts text in.

- [ ] A dozen tabs with long names: the active one shows its whole name (up
  to 40 characters), the others shortened; `‹N` and `›N` say how many
  don't fit (a click on one lists every tab, to search by name and pick
  from, as `Ctrl+K g` does), and the active tab
  is always in sight (Ctrl+K [ / ] through them all). In a narrow
  window its name shortens too, and the `+` stays.
- [ ] `Ctrl+K g` while a query runs in one tab, a transaction is open in
  another and a third has no connection: each says so (`running 0:12`,
  `transaction open`, `no connection`), the time counting up; typing
  "open" finds tabs by name or SQL, not by that status.
- [ ] Closing: `Ctrl+K t c`, a middle click on a background tab (you stay on
  yours), *Close the tab* in the editor's menu. The last tab empties, and
  stays empty after a restart. While a query runs, a middle click leaves
  you where you were.
- [ ] Right-click a statement in a script, *Save the statement to the
  library*: only that statement is saved, the tab stays unsaved. `Ctrl+K l`:
  opens on Saved (on History with nothing saved), `[` `]` switch with
  the search kept, each tab's count matches its rows; History has
  Connection and When columns, and `Enter` on a run from another open
  connection opens a tab there (one that isn't open: here, said);
  `^R` renames a saved query; a drag over the preview picks a part and
  `^C` copies it (nothing picked: the whole query); rows show their time,
  the selected one's first five lines show under
  the list; `@today`, `@7d`, `@2026-10`, `@2026-10-01..` narrow it;
  click selects, double click opens, the wheel moves; `Ctrl+K e i` with no
  `snippets` group lists everything.
- [ ] ⌥↑ after two runs goes to the first (not the one just run); the
  note says `1/2 · ran … · <connection>`; Ctrl+K l opens History on it;
  ⌥↓ past the newest gives back what was typed, the note gone.
- [ ] `leader_menu = false`: `Ctrl+K` shows nothing, `Ctrl+K a` explains analyze,
  `Ctrl+K ?` shows the menu, `?` again every key. In kitty / WezTerm /
  Ghostty, `Ctrl+Shift+K` shows the menu at once.

### Terminals

Run the basics (connect, run, scroll, a popup, the mouse, copying with
`y` and `Ctrl+C`, pasting with `Ctrl+V` and the terminal's paste) in each:

- [ ] macOS Terminal, iTerm2, WezTerm, Ghostty, kitty, Alacritty
- [ ] A Linux desktop terminal
- [ ] Inside tmux, and over SSH (clipboard via OSC 52)
- [ ] Run a slow query (`select pg_sleep(5)`): RESULT shows at once; the
  editor's title doesn't say running, the results pane does. Edit the SQL
  and press F7: the editor's footer says the plan follows, and it does when
  the query ends. Click the editor's tab, then right-click there: the
  editor's menu.
- [ ] Run `select pg_sleep(10)`, then Ctrl+T: the new tab works (run
  something else there: it says the other tab is running), the first tab's
  name shows `…`, and when it ends the status bar says so; its results are
  in its own tab. With a tab on another connection too. A write
  (`insert … ; select pg_sleep(5)`) keeps the tabs where they are.
- [ ] F7 on PostgreSQL/MySQL during a slow query: the plan shows at once.
  After `set search_path …` (or `use …`) it waits for the query instead.
- [ ] Navigator: `y` on a table copies `schema.table`; results menu "Copy
  rows as CSV"; vim mode: `yy` then Cmd+V elsewhere pastes the line.
- [ ] Copy and paste: in the editor `Ctrl+C` copies the selection, or the
  cursor's line with none, and never quits (`Ctrl+Q` does); in the results
  it copies the row, or the marked rows a line each. `Ctrl+V` pastes in
  the editor and the connection form. Right-click the selection: it stays,
  and the menu offers Copy, Cut and Paste; right-click the results on the
  MESSAGES tab: a results menu, not the editor's.
- [ ] MESSAGES: `↑` selects the newest message, `Enter` shows it whole
  (`y` there copies it), `y` / `Ctrl+C` copy it, `Y` copies all; a click
  selects one, a double click opens it.
- [ ] macOS Terminal: Cmd+K clears the screen; `Ctrl+L` draws it all again
  (on the query screen, the projects and connections screens, over a
  window). `Ctrl+K r e` from the editor opens the export form.
- [ ] Ctrl+K's window: `Ctrl+K m` in the editor opens it on Query, in the
  results on Results, in the navigator on Schema, always in the same place.
  `←` `→` / `Tab` change tabs; `↑` `↓` move, `Enter` runs (the footer says
  no more than the key would); a dimmed item says why under the list and stays. A
  letter runs its Ctrl+K command (`n` in the Results tab toggles the
  navigator, not a results key). `y ►` in Query opens AI beside it; `←`
  closes. At 80×24 a long tab scrolls and its title says where you are.
  Lithuanian: the tabs fit.
- [ ] Menus: a right-click in each pane lists groups with
  separators, Delete last and apart; an item's key works in it, `Space` too;
  a dimmed item says why when chosen. On a read-only connection Edit, Add
  and Delete are dimmed. At 80×24 the longest menu still shows every item
  (no separators); shorter than that it scrolls and its title says where
  you are. A click takes the row it's on, scrolled or not.
- [ ] "Export every row" of a loaded result with a filter on writes every row.
- [ ] `C` opens the copy menu (`C` again or `Enter`: Markdown; pasting TSV into a
  spreadsheet gives columns); `e` opens the export form: to a file or the clipboard, its format and rows, starting from the last choice. Palette: `Ctrl+K /`,
  "filter" from the editor, then type: it goes in the filter, not the SQL.
- [ ] `F1` shows every key, anywhere; `↑↓`, `PgUp`/`PgDn` scroll it. `?`
  is just a character (outside a text, nothing).
- [ ] Ctrl+K groups: `Ctrl+K s` then `s`, `i`, `h`; `Ctrl+K y` then `y`,
  `k`. The group's menu after the pause, or with `?`. A letter not in it
  (`Ctrl+K s z`) runs nothing and shows the group;
  `Backspace` goes back, `Esc` closes. A key file with `zoom = "Ctrl+K s"`
  warns at startup that the group's keys won't work.
- [ ] `export ▾` opens the export form and `menu ▾` its menu, right of the results' tabs,
  under them; the status bar shows `m  menu · right-click` (`^K m` in the
  editor), not while a filter is being typed.
- [ ] Navigator: `/`, type a few letters, then click a table and press
  `d`: its definition shows, the filter keeps its letters.
- [ ] Editor: `Ctrl+←` / `Ctrl+→` move by word without selecting
  (`Ctrl+Shift` selects), in each terminal above. If one doesn't,
  `PODELIS_LOG=podelis=trace` logs each key as the terminal sent it.
- [ ] Panes: `Ctrl+W` shows its keys in a small menu (the status bar keeps its text); `w` / `W` go round,
  `h` `j` `k` `l` by direction (navigator left, editor above the results),
  `p` back to the pane before, `+ - < > =` move the borders and reset them.
  In each terminal above and inside tmux; while typing in the editor too.
  In a results filter or the tab list's search `Ctrl+W` deletes a word.
- [ ] Editor: `Tab` after `limit 100` indents (never leaves the editor);
  after `sel` it completes; `Shift+Tab` takes the line back out; with
  several lines selected both move them all.
- [ ] A narrow window (80 columns or less): the navigator hides and nothing
  overlaps; resize while a query runs
- [ ] `theme = "light"` on a light background; `editor_mode = "vim"`
