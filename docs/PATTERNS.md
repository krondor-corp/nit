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
| `nit` (CLI) | `nit-api`, `nit-core` | no — a blocking HTTP client |

The async runtime stays in the server. The CLI and `nit-core` are plain
synchronous Rust; the server calls `nit-core` inside `spawn_blocking`.

## Procedures

Every operation a client or an agent can ask the server for is a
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

A procedure gets a `Ctx`: the API key that is calling, the workspace it
acts in, and the app state. It never sees HTTP.

Don't add a bespoke endpoint for something a procedure can do. The
only endpoint that isn't one is health.

## Subjects and delivery

`nit-server` is organized by **subject** — `auth`, `workspaces`, `docs`,
`repos`, `workers` — each
owning its models and queries. `server/` is the delivery layer: HTTP
handlers and procedures. Delivery depends on subjects; a subject never
imports from `server/`.

Models have private fields and public getters. Queries are methods on the
model (`Workspace::find_by_slug`), taking `&Database`.

## Workspaces

Everything belongs to a workspace. New tables carry `workspace_id`. A
call acts in exactly one workspace: its API key's.

A workspace separates data. It does not isolate execution; see
ROADMAP.md.

## Documents

Shared context is text at a path in a workspace, with tags
(`crates/nit-server/src/docs/`). Three rules:

- **Every change is a version.** `documents` holds the latest;
  `document_versions` holds all of them, each with the key it came
  through. Changes go only through `docs::write`, `edit` and
  `remove`.
- **Deleting keeps the history.** The row is marked, not removed.
- **A write can name the version it expects** (`expect_version`; 0 for
  "nothing there"). Anything that reads then writes — an editor, an agent
  — passes it, and gets a conflict instead of overwriting.

Paths and tags are checked once, into `DocPath` and `Tag`; a bad one is
the caller's mistake (`InvalidParams`), not a domain failure.

## Keys

There are no user accounts, sessions or sign-in pages.

- **A caller is an API key.** A key acts in one workspace, and holding it
  is the whole of the authority. `Caller` (`server/http/auth.rs`) is the
  one extractor: a live bearer token, or a 401.
- **Keys are made on the server's machine**, never over HTTP:
  `nit-server workspace create`, `nit-server key create | ls | revoke`
  (`src/admin.rs`, wired in `main.rs`). They open the database directly;
  being able to run them is being able to read it. A running server sees
  the change at once.
- **A token is shown once.** Only its SHA-256 is stored; `key ls` shows
  the first characters, which is also what `key revoke` takes.
- **The CLI** (`nit login`) is given a key, checks the server accepts it,
  and saves it. It never mints one.

## Workers

A worker is one line of work: a worktree of a registered repo, and an
agent in a multiplexer session there (`src/workers/`). It is named by
its repo and branch, and a branch has one worker.

- **State is the row.** `workers` is updated as things happen
  (`Worker::enter`, `fail`, `started`, `report`); there is no event log.
- **A spawn returns at once**, with the worker `starting`. Setup runs in
  a task (`workers::spawn::run`) through two phases, `worktree` then
  `session`. A failure is recorded with the phase and what was said, and
  what was made is kept.
- **Only one spawn of a branch wins**: the table's unique constraint
  decides, not a check before the insert.
- **The worktree is made by `nit-core`**, the same call `nit wt create`
  makes. The server does not have its own.
- **A worker only removes a worktree it made.** One that was already
  there fails the spawn and is left alone.
- **Liveness is asked when a worker is read** (`Worker::observe`), not
  kept by a timer: a session that ended is seen as `exited` on the next
  `worker_ls`.
- **A session calls back with its own key**, minted at spawn and revoked
  at removal. `NIT_SERVER`, `NIT_API_KEY` and `NIT_WORKER` reach it
  through a file under the data directory that only the account can
  read, which the session sources; the key is never on a command line.
- **Nothing is flat**: a worker's base is any ref, and it can have a
  parent worker.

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

Harnesses and agents are listed per machine in `agents.toml`
(`nit-core/src/agents.rs`), in the account's nit config directory, and
checked whole when read: a mistake is refused there, not found at a
spawn. `Agents::line` is the one place an agent becomes a command line.

The server reads the file at each spawn, so an edit needs no restart. A
worker runs the agent its spawn names, else the repo's, else the
default; the choice is recorded on the worker. The harness is run for
its version before the session starts. A spawn does not carry a command
of its own.

## Agent hooks

Hooks are how nit knows what an agent is doing; a terminal is not
scraped. Following Rex's `rex skill setup`:

- **Installed once per harness** into its own settings
  (`nit agent setup | status | remove`), not written into each worktree.
  The rest of the file is left as it was, and setup is safe to repeat.
- **A hook cannot fail or print**, and outside a worker's session
  (`NIT_WORKER` unset) it does nothing without starting `nit`.
- **What a hook does lives in the binary** (`nit hook <activity>` →
  `worker_report`), so upgrading nit upgrades the hooks. The list of
  hooks is `HOOKS` in `commands/agent/claude.rs`.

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
- **Local commands** (`nit worktree`) use `nit-core` and never touch the
  network. **Server commands** go through `client::Client::call` with a
  `nit_api::Method`.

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
  (`tests/common`), with real git repos in a temp directory and the
  remembering multiplexer. One test starts a real tmux session, on a
  tmux server of its own that it ends.
- A test for a bug is run against the unfixed code first, to see it fail.
