# nit — project guide

A server for coordinating coding agents, and a local tool for git
worktrees. Read [ROADMAP.md](ROADMAP.md) first: it says what nit is for,
what is decided, and what is next.

## Quick reference

```bash
make check      # fmt, clippy, tests
make test
make dev        # the server on 127.0.0.1:7410, restarted on change
cargo run -p nit -- <args>
```

## Where things are

- `crates/nit` — the CLI. One struct per command, implementing `Op`.
- `crates/nit-core` — local worktrees. Synchronous; no server, no network.
- `crates/nit-api` — the wire contract: one file per procedure.
- `crates/nit-server` — the server. Subject modules (`auth`,
  `workspaces`, `docs`, `repos`, `workers`) own models and queries; `server/` delivers them
  over HTTP and never the other way round.

## Rules

Conventions are in [docs/PATTERNS.md](docs/PATTERNS.md). The ones that
matter most:

- **A new capability is a new procedure**, not a new endpoint. Its
  contract goes in `nit-api`, its execution in `nit-server`, and it is
  registered once.
- **Everything belongs to a workspace.** A new table carries
  `workspace_id`; a procedure acts in `ctx.workspace`.
- **There are no users.** A caller is an API key in a workspace
  (`ctx.api_key`). Keys are made on the server's machine
  (`nit-server key …`, `src/admin.rs`), never over HTTP.
- **`nit-core` stays local and synchronous.**
- **Imports go at the top of the file.** No fully-qualified paths inline.
- **Tests read as behaviour**: named for what a person or program
  observes, not for the function under test.

Some conventions are recorded as `NOTE(canonical)` doc comments on the
code they govern. Search for that before adding a new way to do something
that already has one.

## When a decision changes

Change ROADMAP.md in the same commit.
