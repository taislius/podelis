# Configuration

[← Podėlis](../README.md)

Optional settings go in `config.toml` in the config folder (below). The
general ones can be changed in the app too, with `Ctrl+K ,`: each change
applies at once and is written into `config.toml`, the rest of the file
(your comments, its layout, the other settings) kept as it was. Key
bindings, viewers and models are set in the file itself.

```toml
row_limit = 1000            # rows kept in memory per result
theme = "dark"              # or "light" for light terminal backgrounds
language = "auto"           # the app's words: "en", "lt", or "auto" (the system's, from LC_ALL, LC_MESSAGES or LANG)
server_syntax_check = true  # check SQL with the server while typing
lint = true                 # warn about likely mistakes: = NULL, UPDATE without WHERE…
system_tables = false       # list pg_catalog, information_schema, sqlite_schema… in the navigator (`.` toggles)
editor_mode = "standard"    # or "vim"
hints = "minimal"           # status bar key hints: "minimal" (`^K keys` and the pane's menu key) or "full"
export_dir = "~/Downloads"  # where exports go (default: current directory)
restore_session = true      # reopen the last project's tabs and connections
mouse = true                # clicks and the wheel (false: terminal selection without Shift)
keepalive = 0               # seconds between checks of an idle connection (0: off)
connection_log = true       # keep connections.log here: what happened to the connections (yours alone, mode 600; no passwords, nor a password command's output)
leader_double_space = false # Space twice quickly in the editor opens the Ctrl+K menu
leader_menu = true          # Ctrl+K shows its menu after half a second without a letter (false: only `?` or Ctrl+Shift+K show it)
local_leader = "\\"         # in vim's Normal mode, the key before the editor's own commands: `\r` runs, `\f` formats… ("": off)
long_query = 600            # a query running this many seconds says, once, how to cancel it (0: never)
query_timeout = 0           # cancel any query after this many seconds, on connections without a Timeout of their own (0: off)
notify_after = 10           # a query running this many seconds rings and notifies when done (0: off); a hidden tab's too, with the terminal in front
guard_rows = 1000000        # on production, a read of a whole table this big asks first, agents' is refused (0: off)
export_min_free_gb = 5      # an export of every row stops and removes its file rather than leave less than this free (0: off; GB = 1024³ bytes)
export_ask_gb = 1           # an export expected to reach this asks first, and asks again at each multiple (0: off)
export_max_gb = 0           # the largest export file: stopped there without asking (0: no limit)
gateway_idle = 30           # minutes the gateway waits with no client before it stops (0: keeps running)

[viewers]                   # what opens result rows (`o`), by format; default: the system's app for the type (no desktop: $PAGER, else less -S)
csv = "libreoffice --calc"  # `{}` is the file, else it goes last; started on its own, Podėlis runs on
json = "code"                # also sql, txt (a text table) and ascii (an ASCII table; else txt's)
tsv = { command = "vd", terminal = true }  # runs in Podėlis's terminal until it exits (the old `viewer = "vd"` still works: this)

[keys]                      # rebind query-screen keys (replaces that action's defaults)
run = ["F5", "Ctrl+Enter"]
new_tab = "Ctrl+N"
```

A mistake in the file (a typo in a name, an unknown setting, a value of
the wrong kind) doesn't stop Podėlis: it starts with the defaults and
says which line is wrong. The AI features say it too, rather than
reporting no models set up: `podelis gateway models` and asking show the
error.

Every action has one key by default: the running ones `F5`, `F6`, `F7`,
the panes' `Ctrl+W` then a key (as Neovim's windows), the rest mostly
Ctrl+K letters, those used less in a group named by its first letter
(`t` tab, `x` transaction, `c` connection, `p` project, `e` editor, `r`
results, `s` server, `y` AI). Every terminal sends these. Rebindable
actions (defaults in brackets): `run` (F5),
`run_statement` (F6), `explain` (F7), `complete` (Ctrl+Space),
`history_prev` / `history_next` (Alt+Up / Alt+Down), `undo` / `redo`
(Ctrl+Z / Ctrl+Y), `toggle_schema` (Ctrl+W n), `open_connection`
(Ctrl+K c o), `disconnect` (Ctrl+K c d), `new_tab` (Ctrl+T),
`close_tab` (Ctrl+K t c), `next_tab` / `prev_tab` (Ctrl+K ] / Ctrl+K [), `save_tab` (Ctrl+S), `rename_tab` (Ctrl+K t r), `library`
(Ctrl+K l), `commit` / `rollback` (Ctrl+K x c / Ctrl+K x r),
`find` (Ctrl+F), `comment` (Ctrl+K e -), `format` (Ctrl+K e f), `palette` (Ctrl+K), `explain_analyze` (Ctrl+K a),
`connection_info` (Ctrl+K s i), `activity` (Ctrl+K s s), `heartbeat`
(Ctrl+K s h), `server_load` (Ctrl+K s l), `check_connection` (Alt+R), `insert_snippet` (Ctrl+K e i), `menu` (Ctrl+K m), `zoom` (Ctrl+W z), `zoom_statement` (Ctrl+K e b), `select_statement` (Ctrl+K e v), `select_word` (Alt+W; a double click too), `projects` (Ctrl+K p p),
`transaction_mode` (Ctrl+K x x), `messages` (Ctrl+K Space), `next_warning` (Ctrl+K e w), `ask` (Ctrl+K q),
`ai_explain` (Ctrl+K y y), `memory` (Ctrl+K y k), `tab_list` (Ctrl+K g), `connection_list` (Ctrl+K c l),
`settings` (Ctrl+K ,), `save_statement` (Ctrl+K e s), `agents` (Ctrl+K y a),
`project_list` (Ctrl+K p l), `tab_connection` (Ctrl+K t o), `watch` (Ctrl+K r w),
`compare_rows` (Ctrl+K r c), `export` (Ctrl+K r e), `redraw` (Ctrl+L),
`window` (Ctrl+W), `pane_next` / `pane_prev` (Ctrl+W w / Ctrl+W W),
`pane_left` / `pane_down` / `pane_up` / `pane_right` (Ctrl+W h / j / k / l),
`pane_last` (Ctrl+W p), `pane_taller` / `pane_shorter` (Ctrl+W + / Ctrl+W -),
`pane_wider` / `pane_narrower` (Ctrl+W > / Ctrl+W <), `pane_reset` (Ctrl+W =).
After Ctrl+K or Ctrl+W a capital is a key of its own (`Ctrl+W W` goes back,
`Ctrl+W w` on). A key
of your own goes beside the default or instead of it: `format = ["Ctrl+K e f",
"F9"]`, `ai_explain = "F8"`; one written `~F9` works but isn't shown in
hints (for a key not every terminal sends). Keys are written like `F5`, `Ctrl+R`,
`Ctrl+Shift+PageUp`, `Ctrl+Space`; `Ctrl+K q` is a letter in the Ctrl+K
menu, `Ctrl+K s i` a letter in its group `s`, `Ctrl+W z` a key after Ctrl+W (a group goes no deeper, and has no `m` or `?`). Unknown actions or keys are reported at startup, as is a key that takes Ctrl+K or Ctrl+W from the keys after it (an old `close_tab = "Ctrl+W"` would), and the help screen
(`F1`) shows the keys in use.

Colours follow the terminal: 24-bit where supported (iTerm2, kitty, WezTerm,
Ghostty, Alacritty, VS Code…), otherwise the nearest of the 256 standard
colours (e.g. macOS Terminal).

## AI models

The models the gateway may use (see [the gateway](command-line.md#the-gateway)),
in `config.toml`, the first being the default:

```toml
[[models]]
name = "claude"                    # what it's called here
api = "anthropic"                  # Anthropic's API
model = "claude-opus-5-5"
# effort = "high"                  # low … max; "" sends none; default: high where the model takes it

[[models]]
name = "local"
api = "openai"                     # OpenAI's format: GPT, and local servers (Ollama, llama.cpp, LM Studio, vLLM)
url = "http://localhost:11434/v1"  # Ollama's; without url, the provider's own address
model = "qwen3:8b"

[[models]]
name = "gpt"
api = "openai"
model = "gpt-5"
key_command = "pass show openai"   # a command that prints the key
# max_tokens = 4000                # the longest answer
# tools = true                     # may look for more tables when asked (default: on for providers' models, off on this machine)
```

- **Keys** are looked for in this order: the OS keychain (stored with
  `podelis gateway key <name>`), the model's `key_command` (run without a
  shell, as a connection's password command; it gets the model's name in
  `PODELIS_MODEL`), then `ANTHROPIC_API_KEY` or `OPENAI_API_KEY` for a
  model at the provider's own address. A model on this machine needs
  none. A keychain that can't be read (none on a server, or locked) is
  skipped, not an error. What a `key_command` prints is kept for 15
  minutes, so a password manager isn't asked on every question; a key
  the provider refuses is forgotten at once, so a fixed one is used next
  time. Only the gateway reads keys; they're never logged or shown. The
  variables are read from the gateway's own environment, which it gets
  from whatever started it: after setting one, `podelis gateway stop` so
  the next use starts it with the variable.
- **Addresses** must use `https`; plain `http` only to this machine
  (`localhost`, `127.0.0.1`, `::1`), so a key never travels unencrypted.
- **Anthropic models** that take it (Opus from 4.5, Sonnet from 4.6, Haiku
  from 5, Fable) get `effort = "high"` unless set (writing SQL is work
  where depth pays); older ones refuse it, so none is sent to them unless
  you set one. The newest ones (Opus 5.5 and 5, Sonnet
  5.5, Fable 5.1) are sent with Anthropic's server-side fallback on: if
  the model declines a request, Anthropic answers it with another model.
- A busy or failing provider (429, 5xx, 529) is asked again up to twice,
  honouring its `retry-after`, as long as no part of the answer has
  come yet.
- The gateway reads these on each request: an edit counts without
  restarting it.
- **Whose schema a model may see:** a project's schemas (table and column
  names, comments) go only to models on this machine unless the project
  says `share_schema = "all"` (in `connections.toml`; `podelis ask` offers
  to set it the first time a provider's model would see them).

## Files

Everything lives in the `podelis` folder of your OS config directory (e.g.
`~/Library/Application Support/podelis` on macOS, `~/.config/podelis` on
Linux), or in `$PODELIS_CONFIG_DIR` if set (keep that path short: the
gateway's socket, `gateway/gateway.sock` in it, can be at most 103
characters long):

- `connections.toml` — projects and their connections. If it can't be
  parsed, it is moved aside to `connections.toml.bak-<timestamp>` rather
  than overwritten.
- `history/<project-id>.jsonl` — each project's query history: the last
  500 queries, up to 16 MB in all (a query over 1 MB isn't kept), each
  with when it ran (on a line of its own before it, which older versions
  skip).
- `drafts/<project-id>.json` — each project's open tabs, their text,
  connections and cursors, and the rest of the session (written a moment
  after you stop typing, so a crash loses little).
- `queries/<project-id>.json` — each project's saved-query library, each
  query with when it was saved or its SQL last changed.
- `agents/<project-id>.jsonl` — what AI agents ran in the project through
  `podelis mcp` (see [For AI agents](agents.md)), up to about 5 MB; and
  `agents/<project-id>.seen`, when you last looked at it.
- `config.toml` — settings (optional, never written by the app).
- `podelis.log` — only with `PODELIS_LOG=debug` (or another
  [filter](https://docs.rs/tracing-subscriber/latest/tracing_subscriber/filter/struct.EnvFilter.html)
  like `podelis=trace`): what the app and the database driver did,
  **including the SQL run**; `podelis=trace` also logs each key as the
  terminal sent it, for a key that doesn't do what it should. Off by default.
- `crash.log` — if Podėlis ever crashes, what happened (with a backtrace);
  please attach it to a bug report. A crash in a background task is logged
  too and shown in the status bar, without taking the app down.
- `opened/` — result rows opened (`o`), one file each: those a day old are
  removed the next time rows are opened, one shown in the terminal as soon
  as its viewer exits. `open.log` holds what the last app started said, if
  it failed.
- `memory/<project-id>.db` — each project's facts for models
  (`podelis memory`), in SQLite.
- `gateway/` — the gateway's socket and lock file while it runs, and
  `calls.jsonl`: each call to it (when, which client, which method, the
  outcome; for a model, its name and the tokens), never what was asked
  or answered, up to about 1 MB.

### Who can read them

Files are created readable only by you (`0600`: they can contain SQL and
connection details), folders likewise (`0700`), and Podėlis makes the
`podelis` folder itself yours alone when it starts, if it was left open to
others (not a symlink's target, nor a `PODELIS_CONFIG_DIR` folder). Only the memory is SQLite (`memory/<project-id>.db`, and the
journal SQLite makes beside it while writing, with the same rights); the
library, history and tabs are JSON. Passwords and model keys are never in
these files: they're in the OS keychain.

What that does and doesn't stop:

- **Other users of the machine** can't read your memory, saved queries,
  history or tabs. An administrator (root) can.
- **Programs you run, as you** (an AI agent with a shell, a script, a
  malicious package) can read them, as they can read anything else of
  yours. What `podelis mcp` lets an agent do (the connections you share,
  read-only, approvals) holds only for what it does *through Podėlis*.
  The keychain is different: on macOS a program other than Podėlis that
  asks for its passwords gets the keychain's own Allow dialog.
- **A lost laptop or a copied disk:** use the OS's disk encryption
  (FileVault, LUKS); the files aren't encrypted by Podėlis.
- **Backups and synced folders:** the config folder goes wherever your
  backups go (Time Machine, a synced home folder). Keep it out of a folder
  shared with others; with `PODELIS_CONFIG_DIR` pointing into one,
  Podėlis leaves that folder's rights as they are.

A team that shares facts and saved queries does it on purpose: `podelis
memory export` writes the facts as text to review and keep in git, and a
team's gateway (planned) keeps them on a server, each person seeing what
their role allows.

Passwords are stored in the OS keychain under the service `podelis`, keyed
by project id and connection name, so renaming a project doesn't affect
them. A connection with a password command keeps no password there. On
Linux any Secret Service works: gnome-keyring, KWallet, KeePassXC (with its
Secret Service integration on) or oo7; `secret-tool search service podelis`
lists what's stored.

Upgrading from a version without projects: existing connections (and query
history) are moved into a project named `Default` on first start. Their
saved passwords keep working, and move to the new keychain key the next
time you save the connection with `Ctrl+S` or move it with `m`.
