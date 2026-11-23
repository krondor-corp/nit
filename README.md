# nit

A server for coordinating coding agents, and a local tool for git
worktrees. `nit` is an interim name.

**Where this is going is in [ROADMAP.md](ROADMAP.md).** What exists today:
the CLI, API keys, the procedure and MCP surface, local worktrees, and
spawning work on the server: a worktree and an agent in a Rex or tmux
session, whose state you can see and whose session you can type into.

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

[agent]
name = "opus"              # which of the server's agents works on this repo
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

## Spawning work

What a worker runs is an **agent**: a **harness** and a model. A harness
is an agent command line installed on the server's machine (a provider
nit knows, Claude Code so far) and a pointer to its config. Both are
listed in `agents.toml`, in that account's nit config directory:

```toml
default = "opus"                 # the agent a spawn gets if it names none

[harnesses.claude]
provider = "claude-code"

[harnesses.work]
provider = "claude-code"
config_dir = "~/.claude-work"    # the account's own, if left out

[agents.opus]
harness = "work"
model = "opus"                   # the harness's own, if left out
args = ["--verbose"]             # added to every start
env = { FOO = "bar" }            # set for the session
```

With no file there is one harness and one agent, both `claude`. On the
server's machine:

```bash
nit agent edit             # agents.toml in $EDITOR; a mistake is refused, not saved
nit agent ls               # each harness's version and hooks, and the agents
nit agent setup            # adds nit's hooks to every harness's settings
nit agent status           # current | outdated | missing, per settings file
```

The hooks are how a worker reports what it is doing; they do nothing in
a session nit didn't start. The file is read at each spawn, so an edit
needs no restart. A worker runs the agent its spawn names (`--agent`),
else the repo's (`nit.toml`), else the default; a harness that isn't
installed, or is older than nit can work with, fails the spawn saying
so. Then, from anywhere that is logged in:

```bash
nit repo add app /srv/code/app     # a checkout on the server's machine
nit spawn app fix/login "the login form loses its error on resubmit"
nit spawn app fix/slow "the list page is slow" --agent sonnet
nit worker ls                      # starting, running (working | idle | waiting on you), failed, exited
nit worker send app fix/login "also cover the empty-password case"
nit worker rm app fix/login        # ends the session, removes the worktree, keeps the branch
```

A spawn makes the worktree as `nit wt create` would (`nit.toml`'s copy
and `on_create` included), then starts the agent. In Rex each repo is a
session, `nit-<repo>`, and each worker a window in it named for its
branch; with `NIT_MUX=tmux` each worker is a session,
`nit-<repo>-<branch>`. Attach to one with the multiplexer itself. A setup that fails is recorded on
the worker with what was said, and what it made is kept.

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
| `crates/nit-server` | The server: workspaces, API keys, repos, workers, the multiplexer contract, `/rpc`, `/mcp`; and the operator's `nit-server workspace` / `key` commands |

## Development

```bash
make check      # fmt, clippy, tests
make test
make build      # release
make install    # nit and nit-server into ~/.cargo/bin
```

Conventions are in [docs/PATTERNS.md](docs/PATTERNS.md).
