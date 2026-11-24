# nit

Picks up issues, spawns coding agents on them in git worktrees, and
tracks them. `nit` is an interim name.

**Where this is going is in [ROADMAP.md](ROADMAP.md).** What exists
today: one binary with a daemon behind it, repos, the worktrees nit
makes in them, and starting an agent in one (a worker, in a Rex or tmux
session) whose state you can see and whose session you can type into.
Picking up issues is not built yet.

## How it runs

One nit serves one OS account. It is installed and run inside that
account and is not shared: a bot is another account with its own nit.

There is one binary, `nit`, and a daemon behind it that does the work.
You don't start the daemon: the first command that needs it does, in
the background, and it keeps running.

```bash
nit daemon status      # running or not, its version, socket, data and log
nit daemon restart     # after upgrading nit: a running daemon is the old binary
nit daemon stop        # workers' sessions carry on
nit serve              # or run it yourself, in the foreground
```

Commands reach the daemon over a unix socket only this account can
open, so there is no key and no login. Every command is a call to the
daemon; nothing reads or writes nit's state itself.

A daemon started in the background has the environment of the shell
that first needed it: its `PATH`, its groups, its `CLAUDE_CONFIG_DIR`.
Installing it as a service, for a machine that must come back after a
reboot, is not built yet.

## Worktrees

nit tracks the worktrees it makes. In any git repository:

```bash
nit wt create feat/login          # a new branch, in .nit/feat/login
nit wt create theirs              # or one that's on the remote: tracked
nit wt ls                         # every worktree nit tracks, in every repo
cd "$(nit wt path feat/login)"
nit wt rm feat/login              # the branch is kept
```

The repo is the one the current directory is in (`--repo` names another);
the first worktree made in a repository registers it, under its
directory's name. A new branch forks from `--base`, else `nit.toml`'s
base, else the remote's default branch, else `HEAD`. Setup runs in the
daemon and `create` waits for it. A worktree made by hand with git is
not nit's: it is not listed and never removed.

## Spawning work

What a worker runs is an **agent**: a **harness** and a model. A harness
is an agent command line installed on this machine (a provider nit
knows, Claude Code so far) and a pointer to its config. Both are listed
in `config.toml`, in the account's nit config directory:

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

With no file there is one harness and one agent, both `claude`.

```bash
nit config edit            # config.toml in $EDITOR; a mistake is refused, not saved
nit agent ls               # each harness's version and hooks, and the agents
nit agent setup            # adds nit's hooks to every harness's settings
nit agent status           # current | outdated | missing, per settings file
```

The hooks are how a worker reports what it is doing; they do nothing in
a session nit didn't start. The file is read at each spawn, so an edit
needs no restart. A worker runs the agent its spawn names (`--agent`),
else the repo's (`nit.toml`), else the default; a harness that isn't
installed, or is older than nit can work with, fails the spawn saying
so. The file and each harness's settings are the daemon's to read and
write; these commands ask it to.

```bash
nit repo add app ~/code/app        # a checkout on this machine, by name
nit spawn app fix/login "the login form loses its error on resubmit"
nit spawn app fix/slow "the list page is slow" --agent sonnet
nit worker ls                      # starting, running (working | idle | waiting on you), failed, exited
nit worker send app fix/login "also cover the empty-password case"
nit worker rm app fix/login        # ends the session, removes the worktree, keeps the branch
```

A spawn starts the agent in the worktree nit tracks for the branch,
making one first if there is none. An agent that has exited can be
spawned again in the same worktree. In Rex each repo is a session, `nit-<repo>`, and each
worker a window in it named for its branch; with `NIT_MUX=tmux` each
worker is a session, `nit-<repo>-<branch>`. Attach to one with the
multiplexer itself. A setup that fails is recorded on the worker with
what was said, and what it made is kept.

Optional `nit.toml` at a repo's root:

```toml
[worktree]
base = "origin/main"       # what new branches fork from
copy = [".env"]            # untracked files to copy into a new worktree
on_create = "npm install"  # run in a new worktree, after the copy

[agent]
name = "opus"              # which agent works on this repo
```

## The briefing

Every worker's agent is told the same things first, added to its system
prompt: where it is working, what it can call, and how to proceed. It
is a template, and yours to change:

```bash
nit briefing show      # what agents are told; {repo}, {branch}, {worktree}, {issue} are filled in
nit briefing edit      # in $EDITOR; one that names something nit can't fill in is refused
nit briefing reset     # back to the one nit ships
```

A worker keeps the briefing it started with. The task itself (your
prompt, or a Linear issue and its documents) is given after it.

## Linear

nit reads issues from Linear, and the documents they link to, through
API keys you give it. A key reaches one Linear workspace, so there can
be several, each under a name:

```bash
nit linear connect krondor     # asks for the key (or reads it from stdin); Linear must accept it
nit linear ls
nit issue ls --team KRO --project zim --state unstarted --label bot
nit issue show KRO-12          # the issue, what blocks it, and its linked documents in full
nit spawn zim --issue KRO-12   # an agent on the issue, on the branch Linear names for it
```

A spawn on an issue gives the agent the issue and the text of every
Linear document attached to it or linked from its description, then
anything added with `-p`. The worktree records the issue, and an issue
is worked in one worktree. An agent can read any issue again with `nit
issue show`.

### Picking issues up

A repo can take issues on by itself. In the config (`nit config edit`),
a repo names where its issues are and lists rules; each rule gives the
issues it matches to an agent:

```toml
max_workers = 5                      # top of the file; counts only what pickup starts

[repos.zim]
linear = "krondor"                   # may be left out with one connection
team = "KRO"
project = "zim"

[[repos.zim.pickup]]                 # the first rule that matches takes the issue
agent = "opus"
any = [
  { labels = ["hard"] },
  { min_priority = "high" },
]

[[repos.zim.pickup]]
agent = "sonnet"
labels = ["bot"]                     # every alternative needs this
not_labels = ["needs-design"]
any = [
  { assignee = "none", max_priority = "low" },
  { assignee = "me" },
]
```

The conditions on a rule must all hold; `any` lists alternatives of
which one must. Conditions are `labels`, `not_labels`, `assignee` (`me`,
`none`, `any`, or a person's email or name), `min_priority` and
`max_priority` (`none`, `low`, `medium`, `high`, `urgent`).

What can be picked up at all is fixed: an issue in an unstarted state
(Todo, not Backlog), with nothing open blocking it, that nit has no
worktree for. When there are more than `max_workers` allows, they go in
the order they sit on the Linear board. A worker you spawn by hand is
never counted.

```bash
nit pickup ls      # what the rules would do with each unstarted issue; changes nothing
nit pickup run     # pick up now; otherwise the daemon looks once a minute
```

Picking an issue up starts a worker on it and moves it to the team's
first started state (In Progress). Moving it further as the work
progresses is not built yet.

## Another account's nit

A daemon listens only on its socket unless it is given an address:

```bash
LISTEN_ADDRESS=127.0.0.1:7410 nit daemon restart
nit key create --name laptop          # prints the key, once
nit key ls
nit key revoke nit_abc
```

From somewhere else, `--server` (or `NIT_SERVER`) names it and a key
says who is calling:

```bash
nit --server http://127.0.0.1:7410 login    # paste the key; it is checked, then saved
nit --server http://127.0.0.1:7410 worker ls
nit --server http://127.0.0.1:7410 mcp config   # the entry for an agent's MCP config
```

Anyone holding a key can do everything but manage keys and stop the
daemon, so put an address that leaves the machine behind TLS. The
daemon's settings are in `.env.example` and
`crates/nit-server/src/config.rs`.

## Layout

| Crate | What |
|---|---|
| `crates/nit` | The `nit` binary: the commands, and `nit serve` |
| `crates/nit-core` | Worktrees, harnesses and agents, paths. Synchronous. |
| `crates/nit-api` | The typed contract for every procedure |
| `crates/nit-server` | The daemon, as a library: keys, repos, workers, the multiplexer contract, `/rpc`, `/mcp` |

## Development

```bash
make check      # fmt, clippy, tests
make test
make build      # release
make install    # nit into ~/.cargo/bin, and restarts a running daemon
make dev        # the daemon in the foreground, restarted on change
```

Conventions are in [docs/PATTERNS.md](docs/PATTERNS.md).
