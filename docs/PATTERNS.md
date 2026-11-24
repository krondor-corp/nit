# Patterns

How nit's code is put together, and why. The reference projects are
[zim](https://github.com/krondor-corp/zim) (structure, auth),
pack (procedures, MCP) and generic (the server runtime).

## Crates

| Crate | Depends on | Async? |
|---|---|---|
| `nit-api` | nothing of ours | no — data shapes only |
| `nit-core` | nothing of ours | no |
| `nit-server` | `nit-api`, `nit-core` | yes (tokio) |
| `nit` (the binary) | all three | no, except `nit serve` |

The async runtime stays in the daemon. Commands and `nit-core` are plain
synchronous Rust; the daemon calls `nit-core` inside `spawn_blocking`,
and `nit serve` is the one command that starts a runtime.

## The daemon and its socket

One nit serves one OS account. The daemon is `nit serve`, the same
binary as the commands, and it is always what does the work.

- **Every command is a call to the daemon.** A command never opens the
  database or reads nit's files itself. That is what lets the same
  command work against this account's daemon or one at an address, and
  what keeps "which machine am I on" out of every command.
- **The daemon is reached over a unix socket and nothing else**
  (`server::bind_socket`, mode 0600). Reaching it is being the account,
  so a call with no token is `Caller::Owner`. There is no port, and no
  key for a person to hold or manage.
- **A worker's session is the one other caller.** The daemon gives it
  a token; a call that brings one is that worker's (`Caller::Key`), and
  a token that is revoked or made up is refused, never taken for the
  account.
- **A command starts the daemon when nothing answers**
  (`cli/daemon.rs`), in the background, in its own process group, with
  its output in the data directory. `nit hook` never does: with no
  daemon there is nobody to tell.
- **One daemon per account**: it binds the socket before anything else,
  and a second one finds the first answering and stops.
- **Paths come from one place**, `nit_core::paths`, so the daemon and
  the commands agree on where the socket and the data are.

## Procedures

Every operation a command or an agent can ask the daemon for is a
**procedure**: typed input, typed output, one `run`.

1. **The contract**, in `nit-api`: an input struct implementing `Method`
   (`const NAME`, `type Output`), in its own file. The input struct *is*
   the method.
2. **The execution**, in `nit-server/src/server/procedures/`, mirroring
   that path: `impl Procedure for <Input>` — a description written for an
   agent choosing a tool, an input schema, and `run(self, ctx)`.
3. **Registration**, once, in `procedures::registry()`.
4. **For agents**, add its name to `MCP_CATALOGUE` in `state.rs`.

Two transports serve the one registry:

- `POST /rpc` — JSON-RPC 2.0; `method` is the procedure name, `result` is
  its output. What the CLI calls.
- `POST /mcp` — the catalogued procedures as MCP tools, with the
  `content` / `structuredContent` / `isError` envelope.

An input struct derives `JsonSchema`, and its schema is the procedure's
`inputSchema` (`input_schema_of::<Self>()`): the struct's doc comments are
the parameter descriptions an agent reads, so write them for that reader.

A procedure's error is one of three: `InvalidParams` (the caller's
mistake), `Failed` (a domain failure — over MCP this is an `isError`
result the agent can read, not a protocol error), `Internal`.

A procedure gets a `Ctx`: who is calling (`Caller::Owner` or
`Caller::Key`) and the app state. It never sees HTTP. One that only the
account may run says so first, with `ctx.owner_only(...)`.

Don't add a bespoke endpoint for something a procedure can do. The
only endpoint that isn't one is health.

## Subjects and delivery

`nit-server` is organized by **subject** — `auth`, `repos`, `worktrees` —
each owning its models and queries. `server/` is the delivery layer:
HTTP handlers and procedures. Delivery depends on subjects; a subject
never imports from `server/`.

Models have private fields and public getters. Queries are methods on the
model (`Repo::find`), taking `&Database`.

There are no workspaces and no users: what is in the database belongs to
the account the daemon runs as.

## Worker tokens

There are no user accounts, sessions, sign-in pages or API keys to
manage.

- **A token is for a worker's session**, so that what it reports is
  known to be its own. It is minted when an agent is started, reaches
  the session in a file only the account can read, and is revoked when
  the agent is started again or its worktree removed (`auth::ApiKey`).
- **Only its SHA-256 is stored.**
- **A procedure that only the account may run** says so first, with
  `ctx.owner_only(...)`: a worker cannot stop the daemon, change the
  config or the system prompt, or give nit a Linear key.

## Worktrees and workers

What nit tracks is a worktree it made, in a registered repo
(`src/worktrees/`). It is named by its repo and branch, and a branch has
one. An agent's session is something a worktree may have; one that has
is a **worker**.

- **State is the row.** `worktrees` is updated as things happen
  (`enter`, `fail`, `ready`, `started`, `report`); there is no event
  log, and nothing is inferred by scanning a repo. A worktree made by
  hand is not nit's.
- **Making one returns at once**, `starting`. Setup runs in a task
  (`worktrees::spawn::run`) through its phases: `worktree`, then, if an
  agent was asked for, `session`. Without one it ends `ready`. A failure
  is recorded with the phase and what was said, and what was made is
  kept.
- **A spawn uses the worktree that is there.** `worker_spawn` on a
  branch nit already tracks starts the agent in that worktree without
  running its setup again, as long as no agent is running in it
  (`Worktree::want_agent`: `ready`, `exited`, or failed at the
  session). Otherwise it makes one first.
- **Only one request for a branch wins**: the table's unique constraint
  decides, not a check before the insert.
- **The worktree is made by `nit-core`** (`worktree::create`). The
  daemon does not have its own.
- **nit only removes a worktree it made.** One that was already there
  fails the setup and is left alone.
- **Liveness is asked when a worktree is read** (`Worktree::observe`),
  not kept by a timer: a session that ended is seen as `exited` on the
  next `worktree_ls`.
- **A session calls back with its own key**, minted when the agent is
  started and revoked when it is started again or the worktree is
  removed. `NIT_SOCKET`, `NIT_API_KEY` and `NIT_WORKER` reach it
  through a file under the data directory that only the account can
  read, which the session sources; the key is never on a command line.
- **Nothing is flat**: a worktree's base is any ref, and a worker can
  report to another.
- **A repo can be named or found**: procedures take `repo`, or a `path`
  inside one on the daemon's machine (`procedures::repos::resolve`).
  Making a worktree by path registers a repo that isn't yet.

## The system prompt

What nit tells every worker's agent before its task (`src/system prompt.rs`).

- **It is a template the account owns**, a file beside `config.toml`;
  with none, the shipped `DEFAULT` is used. `prompt_get`,
  `prompt_set` and `prompt_reset` are how it is read and changed.
- **It names only what nit can fill in** (`PLACEHOLDERS`). A template
  with any other `{word}` is refused when it is saved, not when a
  worker starts.
- **It is rendered per worker into a file** under the data directory
  and handed to the harness as an addition to its system prompt
  (`Provider::system_prompt_words`), so it holds for the whole session. How
  that is said is the provider's business.
- **It is not the task.** The prompt (a spawn's own, or an issue and
  its documents) is still the agent's first message.

## Linear

Linear specifically (`src/linear/`): there is no provider layer between
nit and its API.

- **The client is jig's, ported** (`linear/client/`): one file per
  operation, each a `LinearRequest` (query text, variables, the answer's
  shape, what is taken from it), run by `Client::execute`. Add an
  operation by adding a file.
- **One query reads issues** (`ListIssues`, marked canonical). Getting
  one issue is that query with a filter and `first: 1`, so the fields an
  issue has are chosen in one place.
- **A connection is a key by name** (`linear_connections`). A key
  reaches one Linear workspace, so an account can have several. A key
  is kept only after Linear has accepted it, and never sent back.
- **Rules go by a state's kind, not its name**: `state_type` is Linear's
  own (`unstarted`, `started`, …); a team can call its states anything.
- **An issue can be found from where a command is run**: `issue_get`
  with a `path` and no id takes the issue nit recorded for the worktree
  there, else the one the branch's name contains.
- **An issue's documents** are the ones attached to it and the ones its
  description links to (`linked_documents`), fetched with their text.
- **Tests use a stand-in Linear** (`tests/common::linear`), reached
  through `NIT_LINEAR_URL` / `Place::linear_url`. A server made without
  one points at a port nothing listens on.

## Pickup

Taking issues on without being asked (`nit-server/src/pickup.rs`; the
rules are `nit-core/src/pickup.rs`, part of the machine's config).

- **What is eligible is not a rule's to say**: an issue of the
  `unstarted` kind, with nothing open blocking it, that nit tracks no
  worktree for. A rule only says which agent gets it.
- **A rule is AND with an OR inside**: the conditions on it must all
  hold, and one of its `any` alternatives if it lists any. Rules are
  tried in order and the first match takes the issue (`rule_for`).
- **A survey decides, a run acts.** `survey` reads Linear and says what
  would happen to each issue and why; `pickup_ls` shows exactly that.
  `run` is a survey acted on. There is one decision path, so the dry
  run cannot disagree with what happens.
- **A run spawns through `worker_spawn`**, the same procedure a
  person's `nit spawn --issue` calls, then marks the worktree
  `picked_up` and moves the issue to started. Moved after spawning: an
  issue is never left started with nobody on it.
- **The cap counts only picked-up workers** that are starting or
  running. A person spawning in a worktree clears the mark.
- **Order is Linear's** (`sortOrder`): moving an issue up the board
  makes it go sooner.
- **The config is read at each run**, so an edit needs no restart, and
  a repo that cannot be looked at (not registered, no connection) is an
  error on that repo, not on the run.

## Multiplexers

nit does not carry terminals. What it needs from a multiplexer is the
`Multiplexer` trait (`src/mux/`): start a session, type into it, tell if
it's alive, end it. Rex and tmux implement it by running their command
lines; `Memory` starts nothing and remembers what it was asked, for
tests. The server uses one, chosen by `NIT_MUX`.

A launch names a group (the worker's repo) and a label (its branch).
Rex keeps a group together: one session per repo, a window per worker,
and the session goes when its last worker does. tmux makes a session per
worker.

## Harnesses and agents

Three levels, and only the first is code:

- **A provider** is what nit knows about one agent command line
  (`nit-core/src/harness.rs`, `Provider`): its program, the oldest
  version nit works with, how it is told its model and its config
  directory. Adding one is adding a variant; nothing else spells out a
  harness's arguments.
- **A harness** is one install of a provider on a machine: the program
  and a pointer to its config.
- **An agent** is a harness and a model, with optional extra arguments
  and variables. It is what a worker runs, by name.

Harnesses and agents are listed per machine in `config.toml`
(`nit-core/src/agents.rs`), in the account's nit config directory,
beside each repo's pickup rules, and checked whole when read: a mistake is refused there, not found at a
spawn. `Agents::line` is the one place an agent becomes a command line.

Both files are the daemon's to read and write (`procedures/agents/`):
`agent_ls`, `agent_config`, `agent_configure` and `agent_hooks`. `nit
agent edit` fetches the text, opens the editor, and sends it back with
the revision it read, so a mistake or a change made meanwhile is
refused and what was typed is kept.

The server reads the file at each spawn, so an edit needs no restart. A
worker runs the agent its spawn names, else the repo's, else the
default; the choice is recorded on the worker. The harness is run for
its version before the session starts. A spawn does not carry a command
of its own.

## Agent hooks

Hooks are how nit knows what an agent is doing; a terminal is not
scraped. Following Rex's `rex skill setup`:

- **Installed once per harness** into its own settings
  (`nit config agent setup | status | remove`), not written into each worktree.
  The rest of the file is left as it was, and setup is safe to repeat.
- **A hook cannot fail or print**, and outside a worker's session
  (`NIT_WORKER` unset) it does nothing without starting `nit`.
- **What a hook does lives in the binary** (`nit hook <activity>` →
  `worker_report`), so upgrading nit upgrades the hooks. The list of
  hooks is `HOOKS` in `nit-core/src/hooks.rs`.

## Services

Anything long-running implements `runtime::Service` and is spawned with a
clone of the shutdown receiver. `ShutdownHandle` turns SIGINT/SIGTERM
into that signal and waits for services to drain. One service today:
`HttpServer`.

## The CLI

Every subcommand is a struct implementing `Op` (`run(&self, ctx) ->
Result<Output, Error>`); `command_enum!` stitches them into one enum.

- Results go to **stdout**; under `--json`, as JSON. A result type
  implements `Render` for its human form.
- Progress and errors go to **stderr**, through `ui`.
- **Commands go through `client::Client::call`** with a
  `nit_api::Method`. `Ctx::client()` gives the client for the daemon,
  starting it if it isn't running.
- **Everything the account sets is under `nit config`**: the config
  file, agents and hooks, the system prompt, Linear connections. A new thing
  to configure goes there, not at the top level.

## Code conventions

- Imports at the top of the file; no fully-qualified paths inline.
- Errors are `thiserror` enums per module, with messages a person can act
  on. A lower-level error is a `#[source]`, not flattened into a string.
- `NOTE(canonical)` in a doc comment marks the one place something is
  done. Search for it before adding a second.
- Comments say why, or what isn't obvious. Not what the next line does.

## Tests

- Named for the behaviour, in plain words:
  `a_revoked_key_stops_working_at_once`.
- `nit-core`: real git, in temp repos.
- `nit-server`: the real router over an in-memory database
  (`tests/common`), with real git repos in a temp directory, a stand-in
  harness and the remembering multiplexer. `Server::local` calls as the
  account does, `Server::rpc` with a worker's token. One test starts a real tmux session, on a
  tmux server of its own that it ends.
- A test for a bug is run against the unfixed code first, to see it fail.
