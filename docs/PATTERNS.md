# Patterns

How nit's code is put together, and why. The reference projects are
[zim](https://github.com/krondor-corp/zim) (structure, auth),
pack (procedures, MCP) and generic (the server runtime).

## Crates

| Crate | Depends on | Async? |
|---|---|---|
| `nit-api` | nothing of ours | no — data shapes only, compiles to wasm |
| `nit-core` | nothing of ours | no |
| `nit-server` | `nit-api` | yes (tokio) |
| `nit` (CLI) | `nit-api`, `nit-core` | no — a blocking HTTP client |
| `nit-web` (`crates/nit-server/web`) | `nit-api` | the browser's — its own workspace, wasm only |

The async runtime stays in the server. The CLI and `nit-core` are plain
synchronous Rust.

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

A procedure gets a `Ctx`: the user, the workspace the call acts in, the
API key if one was used, and the app state. It never sees HTTP.

Don't add a bespoke endpoint for something a procedure can do. The
endpoints that aren't procedures are the ones that can't be: the sign-in
flows and health.

## Subjects and delivery

`nit-server` is organized by **subject** — `auth`, `workspaces`, `docs` — each
owning its models and queries. `server/` is the delivery layer: HTTP
handlers and procedures. Delivery depends on subjects; a subject never
imports from `server/`.

Models have private fields and public getters. Queries are methods on the
model (`User::find_by_email`), taking `&Database`.

## Workspaces

Everything that isn't an account belongs to a workspace. New tables carry
`workspace_id`. A call acts in exactly one workspace: an API key's, or
for a browser session the one named in `x-nit-workspace` (else the
caller's first).

A workspace separates data. It does not isolate execution; see
ROADMAP.md.

## Documents

Shared context is text at a path in a workspace, with tags
(`crates/nit-server/src/docs/`). Three rules:

- **Every change is a version.** `documents` holds the latest;
  `document_versions` holds all of them, each with its author and what it
  came through. Changes go only through `docs::write`, `edit` and
  `remove`.
- **Deleting keeps the history.** The row is marked, not removed.
- **A write can name the version it expects** (`expect_version`; 0 for
  "nothing there"). Anything that reads then writes — an editor, an agent
  — passes it, and gets a conflict instead of overwriting.

Paths and tags are checked once, into `DocPath` and `Tag`; a bad one is
the caller's mistake (`InvalidParams`), not a domain failure.

## Sign-in

- **Providers** are a list (`NIT_AUTH`). Each mounts its own routes; a
  disabled one 404s. Configuration fails closed: an unknown provider,
  missing credentials, or a loopback-only provider on a public host
  refuses to start.
- **`dev-trust`** exists only in `--features dev-login` builds.
- **One place mints sessions** (`http/auth/session.rs`), whichever
  provider asserted the email. An account belongs to the provider that
  created it; they are never linked.
- **`next`** carries where the visitor was going through sign-in, and is
  always a same-origin path (`http/auth/return_to.rs`).
- **Extractors** by what they demand: `OptionalUser`, `RequireUser`
  (a browser; redirects to sign in), `Caller` (the API; answers with
  status codes, never redirects).
- **The CLI** logs in by device authorization: it never sees a password,
  and gets an API key bound to a workspace.

The sign-in pages are the only server-rendered HTML (askama, in
`crates/nit-server/templates/auth/`). Everything else is the web client.

## The web client

A Yew app in `crates/nit-server/web`, after zim's. It is its own cargo
workspace (wasm32 only), so the host `cargo build` never touches it.

- **Build and serving.** Trunk builds it into `web/dist`. The server
  embeds that with `rust_embed` (`server/http/spa.rs`) and serves it as
  the router's fallback: hashed assets are public; the app itself goes
  only to a signed-in user, and anyone else is sent to sign in and back.
  Paths under the server's own prefixes (`/auth`, `/rpc`, `/mcp`,
  `/_status`) are never the app. A debug server reads `dist` from disk,
  so a client rebuild needs no server restart; a release build embeds
  it, so `make build` builds the client first. The server's `build.rs`
  only makes sure `dist` exists — it can't run Trunk, which would
  deadlock on cargo's lock.
- **Structure.** `api/` (the typed client) · `util/` · `components/`
  (presentational) · `layouts/` (page shells) · `pages/` (route targets)
  · `routes.rs` · `session.rs` (who is signed in, the workspace in use).
- **Calls.** Only through `api::call` with a `nit_api::Method`, over
  `/rpc`. The session cookie authenticates; the workspace in use is named
  in `x-nit-workspace`. A 401 means the session ran out: go sign in.
- **A document's content is untrusted.** People and agents write
  documents. The preview is the one place content becomes HTML, and it
  goes through `util::markdown::render`, which shows raw HTML as text and
  lets links go only to http(s), mail, anchors and relative paths.
- **Document links** are built by hand (`routes::doc_href`): the router
  would percent-encode the `/` inside a path.
- **Policy.** Every response carries a Content-Security-Policy: this
  origin only, plus what wasm needs to start.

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
  `a_device_can_only_be_approved_into_your_own_workspace`.
- `nit-core`: real git, in temp repos.
- `nit-server`: the real router over an in-memory database
  (`tests/common`). `tests/flow.rs` needs `--features dev-login`. These
  don't depend on the web client having been built.
- `nit-web`: its pure functions on the host (`cargo test` in `web/`);
  `make check-web` also lints it for wasm.
- A test for a bug is run against the unfixed code first, to see it fail.
- Both feature sets must pass: `make test` runs each.
