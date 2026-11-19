# nit

A server for coordinating coding agents, and a local tool for git
worktrees. `nit` is an interim name.

**Where this is going is in [ROADMAP.md](ROADMAP.md).** What exists today:
the CLI, API keys, the procedure and MCP surface, local worktrees, and
shared context — the skills and conventions agents are given, as
versioned documents you edit from the CLI or an agent.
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
make dev        # http://127.0.0.1:7410, restarted on change
```

`make dev` needs cargo-watch (`cargo install cargo-watch`). There is no
web client and no sign-in page: everything goes through the CLI, with an
API key.

Keys are made on the server's own machine, in a workspace. Once, in
another terminal:

```bash
cargo run -p nit-server -- workspace create dev
cargo run -p nit-server -- key create dev --name laptop   # prints the key, once
```

Then, on the machine that will use it:

```bash
nit login --server http://127.0.0.1:7410   # paste the key; it is checked, then saved
nit whoami
nit info
nit docs write skills/review.md -f review.md -t skill   # shared context
nit docs ls
nit docs edit skills/review.md             # in $EDITOR; every change is a version
nit docs history skills/review.md
nit mcp tools                              # what an agent would see
nit mcp config                             # the entry for an agent's MCP config
```

`nit login` also takes the key from `--api-key`, `NIT_API_KEY` or stdin.
On an installed server the commands are `nit-server workspace create`,
`nit-server key create | ls | revoke`. They read the same `NIT_DATA_DIR`
as the server and take effect at once. Anyone holding a key can do
everything in its workspace, so put a server that leaves your machine
behind TLS. See `.env.example` and `crates/nit-server/src/config.rs`.

## Layout

| Crate | What |
|---|---|
| `crates/nit` | The `nit` CLI |
| `crates/nit-core` | Local worktrees. Synchronous, no server. |
| `crates/nit-api` | The typed contract for every procedure, shared by server and clients |
| `crates/nit-server` | The server: workspaces, API keys, documents, `/rpc`, `/mcp`; and the operator's `nit-server workspace` / `key` commands |

## Development

```bash
make check      # fmt, clippy, tests
make test
make build      # release
make install    # the nit CLI into ~/.cargo/bin
```

Conventions are in [docs/PATTERNS.md](docs/PATTERNS.md).
