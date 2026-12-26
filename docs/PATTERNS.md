# Patterns

How nit's code is put together, and why. It follows
[zim](https://github.com/krondor-corp/zim) and generic: where this file
is silent, do what they do.

## Crates

| Crate | What | Depends on |
|---|---|---|
| `nit-api` | The wire: one typed contract per procedure | nothing of ours |
| `nit-core` | What needs no daemon: names, a checkout, the config | `nit-api`, for a wire type it produces |
| `nit-view` | What every client works out from the wire to show it; no clock, no I/O (the web app is wasm) | `nit-api` |
| `nit-server` | The daemon, as a library | `nit-api`, `nit-core` |
| `nit` | The binary: the commands, and `nit serve` | all four |

`nit-core` is synchronous. The daemon calls it inside `spawn_blocking`,
and `nit serve` is the one command that starts an async runtime.

## Names

A name is a type, not a string (`nit-core/src/names/`): `RepoName`,
`Branch`, `AgentName`, `HarnessName`, `ConnectionName`, `TeamKey`,
`IssueId`.

- **One file per type.** A tuple struct with a private field, `parse`,
  `FromStr`, `Display`, and its own error whose message says what is
  allowed.
- **Checked once, where it comes in.** The wire stays strings; a
  procedure parses each into its type first thing, and a name that
  doesn't parse is the caller's mistake (`InvalidParams`).
- **Everything past that boundary takes the type.** A function that
  wants a branch takes `&Branch`, so a repo's name cannot be passed in
  its place and nothing downstream re-validates.
- **A new kind of name is a new file there**, not a `String` with a
  comment.

## Operations live on the type

`Worktree::create`, `Worktree::ls`, `Worktree::ls_by_repo`,
`Checkout::add_worktree`, `SystemPrompt::load`, `Hooks::install`,
`Survey::take`. Not `create_worktree()` and not loose functions in a
module.

- **A struct is for holding state, or for naming a group of
  operations.** `Hooks` holds a settings file it read; `Draft` holds
  text being edited; `Revision` names what a text is.
- **Free functions are for the two or three leaf helpers** a module
  keeps to itself (`git::git`, `sh::quote`).
- **Getters are bare nouns** (`name()`, `branch()`), never `get_`.

## The daemon and its socket

One nit serves one OS user. The daemon is `nit serve`, the same
binary as the commands, and it is always what does the work.

- **Every command is a call to the daemon.** A command never opens the
  database or reads nit's files itself.
- **The daemon is reached over a unix socket and nothing else**
  (`server::bind_socket`, mode 0600). Reaching it is being the user,
  so every call is the user's: there is no port, key, token or
  notion of a caller.
- **A browser comes in through `nit web`** (`crates/nit/src/web.rs`): a
  loopback port that relays to the socket only requests holding the
  token it made, one per connection. The daemon answers a request that
  says it is from a browser (`Origin`, `Sec-Fetch-Site`) only from its
  own page on a loopback name (`http/origin.rs`), so no other page, and
  no name rebound to the port, can call it. Through a tunnel (`nit web
  --url`), the relay makes the same check against the tunnel's address,
  then passes the request on as from the page on loopback.
- **A command starts the daemon when nothing answers**
  (`cli/daemon.rs`). `nit hook` never does.
- **One daemon per user**: it binds the socket before anything else.
- **Paths come from one place**, `nit_core::paths::AppPaths`, resolved
  once in `main` and handed down.
- **What the daemon is started with is `Environment`**
  (`environment.rs`); what the user sets is `nit_core::config`.

## The database

`nit-server/src/database/` is the foundation every model stands on.

- **`Database`** is the pool (`Database(SqlitePool)`, with `Deref`). A
  query runs on `&**db`.
- **`database/types/`** is how a field is stored, one file per type:
  `DbUuid` for ids, `DbText<T>` for anything with a text form. A model's
  field is `DbText<RepoName>`, not `String`, so what is read back is the
  checked type and a row that doesn't parse fails where it is read.
- **Migrations** are `YYYYMMDDHHMMSS_<verb>_<table>.up.sql`, one per
  table, each opening with a comment on why. Ids are UUIDs as TEXT,
  timestamps RFC 3339 TEXT. **A released migration is never changed**:
  a schema change is a new migration after it (`make migrations`).

## Models

A subject owns its model, its queries and its side effects (`repos/`,
`worktrees/`, `linear/`). They do not live under `database/`.

- **Private fields, getters that hand out the domain type.**
- **Queries are associated functions with `db: &Database` last**:
  `create`, `find_by_*` (an `Option`), `ls`, `ls_by_*`, `delete`. One
  that must find something says so in its name (`Repo::named`,
  `Worktree::tracked`) and returns the subject's error.
- **Raw SQL** through `sqlx::query_as`, no compile-time macros.
- **A change of state is a method** on the model (`enter`, `fail`,
  `ready`, `started`, `report`), and each writes then reloads.
- **One file per type**: `repos/repo.rs`, `worktrees/worktree.rs`,
  `linear/{connection,issue,document,workspace}.rs`. `mod.rs` holds the
  `//!` and a flat `pub use`.

## Procedures

Every operation a command or an agent can ask the daemon for is a
**procedure**: typed input, typed output, one `run`.

1. **The contract**, in `nit-api`: an input struct implementing `Method`
   (`const NAME`, `type Output`), in its own file.
2. **The execution**, in `nit-server/src/server/procedures/`, mirroring
   that path: `impl Procedure for <Input>`.
3. **Registration**, once, in `procedures::registry()`.
4. **For agents**, add its name to `MCP_CATALOGUE` in `state.rs`.

- **`POST /rpc`** is JSON-RPC over the registry; **`POST /mcp`** is the
  catalogued procedures as MCP tools.
- **A procedure parses, calls the model, converts.** Wire types are
  built with `From<&Model>` beside the procedures that return them.
- **Three errors**: `InvalidParams` (the caller's mistake), `Failed` (a
  domain failure, which an agent reads as a result), `Internal`.
- **A read then a write carries a `Revision`**, so a change made in
  between is refused.

## Worktrees and workers

What nit tracks is a worktree it made, in a registered repo. A
worktree may have a **worker**: one continued agent run, at most one at
a time, lasting until it is removed. The worker is the worktree, its
`AgentRun` (the agent and harness it was started with, as they were
then) and its session in the harness.

- **A worker is resumed, never replaced.** Its first start mints the
  session id and passes it (`Provider::session_words`, `--session-id`);
  every later start resumes it (`--resume`) in the `AgentRun`'s line,
  whatever the config says now. A session never used (no hook has
  reported from it: the agent was told nothing, so the harness never
  kept it) is started again under the same id. nit's table decides,
  never the harness's own files, whose layout is theirs to change.
- **No worker starts without nit's hooks, current** (`Hooks::require_current`):
  a spawn checks what would start before it makes anything
  (`check_start`), and every start checks again, a resume included.
- **The config is a recipe for starting workers.** Changing an agent's
  harness affects workers started after; a spawn that names another
  agent for an existing worker is refused.

- **State is the row.** Nothing is inferred by scanning a repo, and a
  worktree made by hand is not nit's.
- **Making one returns at once**, `starting`. `Worktree::set_up` runs
  in a job (`SetUpWorktree`) through its phases: `worktree`, then, if an agent was asked
  for, `session`. Without one it ends `ready`.
- **A spawn uses the worktree that is there** if no agent is running in
  it (`Worktree::want_agent`), without running its setup again.
- **Only one request for a branch wins**: the unique constraint decides.
- **The checkout is made by `nit-core`** (`Checkout::add_worktree`).
- **Liveness is asked every few seconds, and when worktrees are read**
  (`Worktree::observe_running`: one multiplexer listing for every
  running worker), and before a delivery or an open (`Worktree::observe`).
- **A change is said once it is committed** (`changes.rs`): a worktree
  or thread that was written says so as it reads itself back, and
  `GET /events` passes it on. Clients read again with procedures; a
  step comes whole but for its input and output, and is merged
  (`nit_view::Timeline`), in whatever order it and a read arrive.
- **A session is told where to report and which worker it is**
  (`SessionFiles`): the socket, its id, and its system prompt, in files
  it reads as it starts.

## Config

Everything the user sets is `nit-core/src/config/`, and everything
that sets it is under `nit config`.

- **`Config`** is `config.toml`: harnesses, agents, and each repo's
  pickup rules. It is checked whole when read, so a mistake is refused
  there, not found at a spawn.
- **A provider is code, a harness is an install, an agent is a harness
  and a model.** `Provider` is the one place a harness's command line
  is known; `Config::line` is the one place an agent becomes one.
- **`SystemPrompt`** is what every worker's agent is told first: a
  template that names only what nit can fill in.
- **`Hooks`** are nit's hooks in a harness's own settings: loaded,
  installed or removed, saved. What a hook does lives in the binary
  (`nit hook`), so upgrading nit upgrades the hooks.
- **`Mcp`** is nit's MCP server in a harness's config, installed for
  the user's own sessions by the harness itself (`claude mcp
  add-json`, `agy mcp add`): nit reads that file and never writes it.
  Workers get the server on their command line where the harness has
  words for that (`Provider::mcp_words`), and otherwise need it
  installed (`Mcp::require_current`). Both run `nit mcp serve`, the
  stdio bridge to the daemon's `/mcp`.
- **The files are the daemon's.** `config_get`/`config_set`,
  `prompt_*` and `agent_hooks` read and write them; a command asks.

## Linear

Linear specifically (`linear/`): no provider layer.

- **The client is jig's, ported** (`linear/client/`): one file per
  operation, each a `LinearRequest`.
- **One query reads issues** (`ListIssues`, marked canonical).
- **A key is a profile's** (`nit_core::config::Profile`): a call on a
  repo takes its profile's (`AppState::linear_for_repo`), one naming
  only an issue finds it by team (`AppState::linear_for_team`), and is
  refused where two profiles could be meant.
- **Rules go by a state's kind** (`unstarted`, `started`), not its name.
- **A closed issue ends its worker** (`issues.rs`): one query a profile a
  minute (`IssueNews`, apart from the canonical one because it is asked
  that often). `worktrees.issue_state` is the last state acted on, so a
  closing that has to wait is seen again by the next look. What ends a
  worker with an open PR is `prs.rs`, never this.
- **A worker hears its issue** by the same query: comments and edits go
  in its task thread (`Thread::say_in_task`). `IssueTold`, on the
  worktree's row, is what its agent was last told: set by the brief, by
  each look, and by the agent's own `issue_set`. It is written after what
  is new is said, so a look that fails is made up for by the next.
- **An issue's documents** are the ones attached to it and the ones its
  description links to (`DocumentSlug::linked_in`).

## Pickup

Taking issues on without being asked (`pickup.rs`; the rules are
`nit-core/src/config/pickup.rs`).

- **What is eligible is not a rule's to say**: unstarted, nothing open
  blocking it, no worktree for it.
- **A rule is AND with an OR inside**, tried in order; the first match
  takes the issue.
- **A rule is defined once, by name** (`[rules.<name>]`), and a project
  (or its profile) lists the ones it uses; the order is the list's.
  Names are found when the config is read (`pickup::attach`), so nothing
  after has a name that might not be there.
- **A setting the config no longer has is refused by name**, with what
  replaces it written out from the file (`config/removed.rs`), never
  read as the new one quietly.
- **`Survey::take` decides, `Survey::act` acts.** `nit issue pickup`
  shows a survey, so the dry run cannot disagree with what happens.
- **Acting spawns through `worker_spawn`**, marks the worktree picked
  up, then moves the issue to started.
- **The cap counts only picked-up workers**; order is Linear's board.

## Threads

Feedback for a worker is a thread (`threads/`): on the worker, a file,
or lines of a file as they were in a snapshot.

- **nit delivers; it never owns the session.** It hands the agent one
  line naming the threads; the agent reads and answers them through
  nit's MCP tools (`thread_ls`, `thread_get`, `thread_say`,
  `thread_close`), which
  are the same procedures you call: who is
  calling decides who said it. No answer is read from the agent's
  turn or transcript (its transcript is read for steps alone).
- **How it is delivered depends on the agent** (`Delivery`): as it
  stops, by the Stop hook keeping it going; typed into its idle session;
  as the prompt its session is resumed with when that has ended. A
  working agent gets them when it stops. Delivering is a job
  (`DeliverThreads`).
- **What a worker is doing is its own agent's turn** (`Doing`). Its
  subagents' hooks run in its session, and may after its turn has ended:
  what they do is kept as steps, and changes nothing but while one has a
  permission prompt open, when the worker is waiting and nothing is typed
  (it would answer the prompt).
- **Every thread given is answered.** A stop with unanswered threads is
  held, up to `MAX_HELD` times in a row; then nit hands them back
  to you as answered, saying so.
- **A thread is kept for good**, with its repo and branch, and quotes the
  code it is on: removing a worktree only unlinks it.
- **Yours and the agent's are separate procedures**, so who did what is
  always known: you comment, follow up, close and read; the agent
  replies, resolves and ignores.
- **A review holds its threads** until it is sent; each is answered on
  its own.
- **Snapshots are commits made off to the side** (`Snapshot`), under
  `refs/nit/snapshots/<worktree>/`, forgotten with the worktree.

## Jobs

What is slow, or can fail and be tried again, is a job (`tasks/`), on
Apalis over the daemon's own SQLite, as in generic.

- **One file per task type**, `tasks/<subject>/<verb>.rs`: a serde
  struct, `impl Task` (`WORKER_NAME`, `register`), and
  `handler(task, Data<AppState>)`. Add a line to `TaskWorker::run`.
- **A worker that ends is started again** (`tasks/keep.rs`), under a new
  name, with a wait that grows, once the jobs it had in hand have
  finished (`InHand`). Apalis ends one at the first write of its own that
  fails. One that can't be kept running stops the daemon with an error,
  for a service manager to start it again.
- **Enqueue with `state.tasks.push(…)`.** Storage is always built with
  `tasks::config::<T>()`, so a job and its worker agree on the queue.
- **The row is the truth; the job moves it.** A job never decides what
  a worktree is: it reads the row, does the work, writes the row. One
  run twice finds the row already moved and does nothing.
- **Return `Err` only for what trying again could fix** (Linear down, a
  write that failed), and only for a moment: Apalis tries again at once,
  five times at most. What must outlast an outage is queued anew for
  later (`tasks.push_in`, as `CompleteIssue` does). A failure that
  would repeat is recorded on the row and the job succeeds.
- **When is the scheduler's** (`scheduler.rs`): one interval per
  periodic job, which only enqueues, and only if none is waiting
  (`push_periodic`).
- **A job running when the daemon stops is run again** by the next one,
  once its worker has been silent `ORPHANED_AFTER`. Workers are named per
  start for that reason. So a job's work must be safe to
  repeat: a worktree's setup is resumed (`Checkout::resume_worktree`),
  and runs `on_create` again.
- **The Apalis migrations are copied** into `migrations/`, unchanged,
  and run by the one migrator. Apalis and its crates are pinned to
  generic's versions in `Cargo.lock`: see the workspace `Cargo.toml`.

## Multiplexers

nit does not carry terminals. `Multiplexer` (`mux/`) is what it needs
from one: start a session, type into it, tell if it's alive, end it,
and say how a person gets into it (`open`, an `Opening`: a command the
person runs, never nit). Rex and tmux implement it; `Memory` remembers
what it was asked, for tests.

## The CLI

Ported from jig's, whole: every subcommand is a struct implementing
`Op`, which says what it runs against and builds it before it runs.

```rust
impl Op for Create {
    type Context = Ctx;
    type Error = WorktreeError;
    type Output = Output<Made>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, WorktreeError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, WorktreeError> { … }
}
```

- **`main` builds `AppCtx` once**: `AppPaths::from_env()` (the one place
  nit reads where its files are), `Flags` from the top-level CLI, then
  `set_globals()`. Then `build_context`, then `run`, then the output is
  printed if it is not empty.
- **Pick the context the command needs** (`crate::context`):
  - `()` — nothing (`version`).
  - `AppPaths` — nit's files but no daemon (`daemon …`, `serve`): a
    context that connects would start the daemon they are about.
  - `Ctx` — the daemon. `Ctx::connect(app)` starts it if none answers;
    `Ctx::as_is(app)` never does (`hook`).
  - `AppCtx` — passed straight through, by a group.
- **A group is a struct** holding its `Command`, a module-local
  `command_enum!`, and an `Op` with `Context = AppCtx` that forwards.
- **One file per command**, at `cli/commands/<noun>/<verb>.rs`, in this
  order: the args struct, its output's `Render`, its error, `impl Op`.
  Directories follow the command tree. Help text is the doc comment on
  the variant, or on the struct for a top-level command.
- **Everything the user sets goes under `nit config`**, never a new
  top-level command.
- **stdout carries the result and nothing else** (JSON under `--json`);
  progress and errors go to stderr, through `ui`.
- **`Op::log_sink`** decides where tracing goes: `warn` to stderr by
  default, `info` for `nit serve`.
- **Editing is a `Draft`**: what was typed is kept until it is saved.
- **Tests run the binary against a `Sandbox`** (`tests/common`): its own
  config and data roots, the user's daemon never reached.

## The web app

`crates/nit-web` is a Yew app, its own workspace (kept out of the host
build), built by Trunk (`make web`) into `crates/nit-web/dist`, which
`nit-server` embeds (`http/app.rs`; a debug build reads it from disk).
It is a client like the TUI: it shows and does nothing a procedure
doesn't.

- **Calls go through `api::call` with a `nit_api::Method`**, as the
  CLI's `Client::call` does.
- **A page reads with `use_live`**: now, every few seconds, and at once
  after you change something; an older answer never overwrites a newer.
- **What anyone wrote is Markdown with no HTML** (`markdown.rs`): HTML
  in it is shown as text, and links go only to the web. The page's CSP
  runs only the daemon's own scripts.
- **It says what the TUI says**: a thread's status and group are the
  TUI's words (`status.rs`).

## The terminal UI

`nit` alone, in a terminal, is the TUI (`crates/nit/src/tui/`): a client
like the CLI, over the same `Client`. It shows and does nothing a
procedure doesn't.

- **The screen never waits on the daemon for what it shows.** `Feed` is
  read every second on a thread of its own and handed in; the TUI reads
  it again at once after you change something. Snapshots and actions
  are calls made as the key is pressed.
- **`App` is state and keys; `render/` only draws it.** `App::handle`
  turns an `Action` into calls, and hands back an `Outside` for what
  can't happen on its screen (your editor, a session that takes the
  terminal), which the loop runs with the terminal lent (`Screen::lend`).
- **Keys are one table** (`keys.rs`): `action` maps a key, `HELP` is the
  same table for the help screen, and a test checks every key on it does
  something.
- **A diff is rows** (`diff/`): the worker's own row first, then each
  file's header, hunks and lines, each line with its old and new
  numbers. What a comment is on (`Anchor`) comes from the selected rows'
  new numbers, in the snapshot shown.
- **Lines belong to their snapshot.** A thread on lines of another
  snapshot is shown on its file's header, never on whatever code has
  those numbers now.
- **Writing is your editor** (`Draft`), with what you write against
  below git's scissors line. A draft the daemon refuses is kept, and
  where is said.
- **It is on one repo, and one worker** (`App::repo`, `App::worker`):
  the picker (`p`) changes the repo. It shows a `Page`: the workers
  (where it opens, and `space w` from anywhere: `space` is a leader,
  whose next key is its), a worker's threads, a thread
  (`Conversation`), or a diff (`DiffPage`, the worker's or one
  message's). Keys mean what
  fits the page: `c` is a new thread from the worker, and the next
  message inside a thread.
- **Every message keeps a snapshot** of the worktree as it was said;
  what changed by a message is `worktree_diff` from the one before (the
  first, from the base). A reply may quote lines of the snapshot shown;
  it never starts a thread of its own. Where it was (the repo, and the
  worker in each) is the TUI's own memory (`tui/memory.rs`, `tui.json`
  beside the daemon's data), the one thing it keeps itself; anything of
  nit's is a procedure.
- **Typing is a mode**: while the picker or a branch is being typed,
  keys go to `App::type_key` as text, not through `keys.rs`.
- **Tests draw it**: `render/` tests draw a canned feed into ratatui's
  `TestBackend` and read the screen.

## Errors

- **One `thiserror` enum per module**, named `<Thing>Error`, in the
  file of the type it belongs to.
- **Messages are lowercase with no trailing period**, and say what a
  person can do about it.
- **`#[from]` and `#[error(transparent)]`**, never `#[source]`. A field
  that carries a cause is `error`, and the message includes it once.
- **Typed payloads**: `NotFound(RepoName)`, not `NotFound(String)`.

## Code conventions

- **Every file opens with a `//!`** saying what it is.
- **Imports at the top**, in three groups: std, external crates, ours.
  No fully-qualified paths inline.
- **`NOTE(canonical)`** in a doc comment marks the one place something
  is done. Search for it before adding a second.
- **No dead code, no `#[allow(dead_code)]`**, nothing kept "in case".
  What the design no longer needs is deleted.
- **Comments say why.**

## Tests

- **Named for the behaviour, as a sentence**:
  `a_spawn_uses_the_worktree_nit_already_tracks_for_the_branch`.
- **Unit tests in the file**; a big suite in a sibling `tests.rs`.
- **`nit-core`**: real git, in temporary repositories.
- **`nit-server`**: the real router and job workers over a database in a
  temporary directory (`tests/common`), with real git repos, a stand-in
  harness, a stand-in Linear and the remembering multiplexer.
- **`nit`**: the binary, run against a `Sandbox` of its own.
- **`nit`'s semantics** (`tests/semantics/`, `harness = false`): a real
  `nit serve`, a private tmux server, nit's hooks installed by `nit
  config agent setup`, and a **mock agent** in place of Claude Code.
  The mock is the test binary itself (run with `NIT_MOCK_AGENT`): it
  runs the installed hooks when Claude would, calls tools through the
  `nit mcp serve` its `--mcp-config` names, takes typed lines as
  prompts, and keeps sessions as Claude does. It decides nothing; the
  test tells it what to do over a socket. Everything is driven through
  procedures; the TUI is not. Add a test there for any change to how
  workers, delivery or the agent's tools behave.
- **Nothing a test touches is the user's own**: its daemon, its
  harness settings, its multiplexer.
