# Documentation

| Doc | What |
|---|---|
| [../ROADMAP.md](../ROADMAP.md) | What nit is for, what is decided, what is built, what is next |
| [PATTERNS.md](PATTERNS.md) | How the code is put together |
| [RELEASING.md](RELEASING.md) | Cutting a release, the install script, and the doc site (`wiki/`) |
| [../README.md](../README.md) | Using it |

By source file:

| Touching | Read |
|---|---|
| `crates/nit-core/src/names/` | PATTERNS.md § Names |
| `crates/nit-server/src/database/`, `migrations/` | PATTERNS.md § The database |
| `crates/nit-server/src/{repos,worktrees,linear}/` | PATTERNS.md § Models, § Worktrees and workers, § Linear |
| `crates/nit-api/`, `crates/nit-server/src/server/procedures/` | PATTERNS.md § Procedures |
| `crates/nit-server/src/{daemon,environment}.rs`, `src/server/mod.rs`, `crates/nit/src/context/`, `crates/nit-core/src/paths.rs` | PATTERNS.md § The daemon and its socket |
| `crates/nit-core/src/config/`, `crates/nit/src/cli/commands/config/` | PATTERNS.md § Config |
| `crates/nit-core/src/checkout/` | PATTERNS.md § Worktrees and workers |
| `crates/nit-server/src/pickup.rs` | PATTERNS.md § Pickup |
| `crates/nit-server/src/threads/`, `crates/nit-core/src/checkout/snapshot.rs` | PATTERNS.md § Threads |
| `crates/nit-server/src/{tasks/,scheduler.rs}`, Apalis migrations | PATTERNS.md § Jobs |
| `crates/nit-server/src/mux/` | PATTERNS.md § Multiplexers |
| `crates/nit/src/tui/` | PATTERNS.md § The terminal UI |
| `crates/nit-web/`, `crates/nit/src/web.rs`, `crates/nit-server/src/server/http/{app,origin}.rs` | PATTERNS.md § The web app, § The daemon and its socket |
| `crates/nit/tests/semantics/` | PATTERNS.md § Tests |
| `crates/nit/` | PATTERNS.md § The CLI |
| anything | PATTERNS.md § Operations live on the type, § Errors, § Code conventions |
