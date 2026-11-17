# nit

A server for coordinating coding agents, and a local tool for git
worktrees. `nit` is an interim name.

**Where this is going is in [ROADMAP.md](ROADMAP.md).** What exists today:
the CLI, sign-in, the procedure and MCP surface, local worktrees, and
shared context — the skills and conventions agents are given, as
versioned documents you edit from the CLI, the web client, or an agent.
(Specs and roadmaps live in Linear; see the roadmap.)

## Local worktrees

No server, no login. In any git repository:

```bash
nit wt create feat/login          # a new branch, in .nit/feat/login
nit wt create theirs              # or one that's on the remote: tracked
nit wt ls
cd "$(nit wt path feat/login)"
nit wt rm feat/login              # the branch is kept
```

A new branch forks from `--base`, else `nit.toml`'s base, else the
remote's default branch, else `HEAD`. Optional `nit.toml` at the repo
root:

```toml
[worktree]
base = "origin/main"       # what new branches fork from
copy = [".env"]            # untracked files to copy into a new worktree
on_create = "npm install"  # run in a new worktree, after the copy
```

## The server

```bash
make dev        # http://127.0.0.1:7410, dev sign-in, rebuilding on change
```

`make dev` needs [Trunk](https://trunkrs.dev) and cargo-watch
(`cargo install trunk cargo-watch`) and the wasm target
(`rustup target add wasm32-unknown-unknown`). It watches both halves: the
server restarts when its Rust changes, and the web client rebuilds when
its source does (reload the page to see it).

Open http://127.0.0.1:7410 for the web client. For the CLI, in another
terminal:

```bash
nit login --server http://127.0.0.1:7410   # a browser approves this machine
nit whoami
nit info
nit docs write skills/review.md -f review.md -t skill   # shared context
nit docs ls
nit docs edit skills/review.md             # in $EDITOR; every change is a version
nit docs history skills/review.md
nit mcp tools                              # what an agent would see
nit mcp config                             # the entry for an agent's MCP config
```

`make dev` builds with the `dev-login` feature and sets
`NIT_AUTH=dev-trust`: type any email to sign in. That provider does not
exist in a release build and refuses to start off loopback.

For real sign-in, set `NIT_AUTH=google` (the default) with
`GOOGLE_O_AUTH_CLIENT_ID`, `GOOGLE_O_AUTH_CLIENT_SECRET`, and
`NIT_ADMIN_EMAILS` (who may sign in). See `.env.example` and
`crates/nit-server/src/config.rs`.

## Layout

| Crate | What |
|---|---|
| `crates/nit` | The `nit` CLI |
| `crates/nit-core` | Local worktrees. Synchronous, no server. |
| `crates/nit-api` | The typed contract for every procedure, shared by server and clients |
| `crates/nit-server` | The server: accounts, workspaces, documents, `/rpc`, `/mcp`, `/auth/*` |
| `crates/nit-server/web` | The web client: a Yew + WASM app (its own workspace), embedded in the server |

## Development

```bash
make check      # fmt, clippy, tests — both server shapes, and the web client
make test
make web        # build the web client once (make dev does this for you)
make build      # release: the web client, then the server that embeds it
make install    # the nit CLI into ~/.cargo/bin
```

Conventions are in [docs/PATTERNS.md](docs/PATTERNS.md).
