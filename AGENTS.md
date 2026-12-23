# nit — project guide

Picks up issues, spawns coding agents on them in git worktrees, and
tracks them: one binary with a daemon behind it, for one OS account.
Read [ROADMAP.md](ROADMAP.md) first: it says what nit is for, what is
decided, and what is next.

## Quick reference

```bash
make check      # fmt, clippy, released migrations unchanged, tests
make test
make dev        # the daemon in the foreground, restarted on change
cargo run -p nit -- <args>
```

## Where things are

- `crates/nit` — the binary. One file per command, at
  `cli/commands/<noun>/<verb>.rs`.
- `crates/nit-core` — what needs no daemon: `names/` (every name is a
  type), `checkout/` (a repo and its worktrees), `config/` (everything
  the account sets). Synchronous.
- `crates/nit-api` — the wire contract: one file per procedure.
- `crates/nit-view` — what the CLI, the TUI and the web app all work out
  from the wire to show: a worker's timeline.
- `crates/nit-server` — the daemon, as a library. `database/` is the
  foundation; a subject (`repos`, `worktrees`, `linear`) owns its model,
  queries and side effects; `server/` delivers them and never the other
  way round.
- `skills/<name>/SKILL.md` — what nit teaches the agents connected to
  it: compiled into the daemon (`nit-server/src/skills.rs`) and served
  as MCP prompts. A new tool an agent should know how to use is written
  up there.
- `crates/nit-web` — the web app (Yew, its own workspace), built by
  Trunk (`make web`) and embedded by the daemon; `nit web` opens it.

## Rules

Conventions are in [docs/PATTERNS.md](docs/PATTERNS.md). The ones that
matter most:

- **Every command is a call to the daemon.** A command never reads or
  writes nit's state itself, so it does not matter which machine it runs
  on. (`nit serve` is the daemon itself.)
- **A new capability is a new procedure**, not a new endpoint. Its
  contract goes in `nit-api`, its execution in `nit-server`, and it is
  registered once.
- **One nit, one OS account.** There are no users, workspaces, keys or
  tokens. The socket is the only way in, and every call is the
  account's.
- **Everything the account sets is under `nit config`.**
- **A name is a type** (`nit-core/src/names/`), parsed once at the
  boundary. No strings standing in for one.
- **Operations live on the type**: `Worktree::ls`, not `ls_worktrees()`.
  Queries take `db` last.
- **Delete what the design no longer needs.** No dead code, nothing
  kept in case.
- **`nit-core` stays synchronous.**
- **Imports go at the top of the file.** No fully-qualified paths inline.
- **Tests read as behaviour**: named for what a person or program
  observes, not for the function under test.
- **Tests and experiments never touch the account's own daemon, agent
  settings or multiplexer.** Set `NIT_DATA_DIR`, `NIT_CONFIG_DIR`,
  `NIT_SOCKET` and `CLAUDE_CONFIG_DIR` to scratch paths, and use a
  multiplexer server of your own.

Some conventions are recorded as `NOTE(canonical)` doc comments on the
code they govern. Search for that before adding a new way to do something
that already has one.

## Commits and releases

- **Commits are conventional**: `feat(tui): …`, `fix: …`, `feat!: …`
  for a breaking change, else `refactor`, `docs`, `test`, `chore`, `ci`.
  The release PR bumps the version from them (before 1.0, breaking
  bumps the minor version, a feature or fix the patch), and only
  `feat`, `fix` and breaking commits make a release. The rest of the
  subject is written as before.
- **A released migration is never changed** (`make check` refuses it):
  a schema change is a new migration.
- Releasing is merging the open `chore(release)` PR:
  [docs/RELEASING.md](docs/RELEASING.md).

## When a decision changes

Change ROADMAP.md in the same commit.
