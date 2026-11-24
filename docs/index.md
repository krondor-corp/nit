# Documentation

| Doc | What |
|---|---|
| [../ROADMAP.md](../ROADMAP.md) | What nit is for, what is decided, what is built, what is next |
| [PATTERNS.md](PATTERNS.md) | How the code is put together: the daemon, procedures, subjects, keys, worktrees and workers, multiplexers, the CLI, tests |
| [../README.md](../README.md) | Using it |

By source file:

| Touching | Read |
|---|---|
| `crates/nit-api/`, `crates/nit-server/src/server/procedures/` | PATTERNS.md § Procedures |
| `crates/nit-server/src/{daemon,config}.rs`, `src/server/mod.rs`, `crates/nit/src/cli/{daemon,ctx,client}.rs`, `crates/nit-core/src/paths.rs` | PATTERNS.md § The daemon and its socket |
| `crates/nit-server/src/server/http/auth.rs`, `src/auth/`, `src/admin.rs` | PATTERNS.md § Keys |
| `crates/nit-server/src/auth/`, `migrations/` | PATTERNS.md § Subjects |
| `crates/nit-server/src/{repos,worktrees}/`, `crates/nit-api/src/{repos,worktrees,workers}/` | PATTERNS.md § Worktrees and workers |
| `crates/nit-server/src/system prompt.rs`, `crates/nit/src/cli/commands/system prompt/` | PATTERNS.md § The system prompt |
| `crates/nit-server/src/linear/`, `crates/nit-api/src/linear/`, `crates/nit/src/cli/commands/{linear,issue}/` | PATTERNS.md § Linear |
| `crates/nit-core/src/pickup.rs`, `crates/nit-server/src/pickup.rs`, `crates/nit/src/cli/commands/{pickup,config}/` | PATTERNS.md § Pickup |
| `crates/nit-server/src/mux/` | PATTERNS.md § Multiplexers |
| `crates/nit-core/src/{harness,agents}.rs`, `crates/nit-server/src/server/procedures/agents/` | PATTERNS.md § Harnesses and agents |
| `crates/nit-core/src/hooks.rs`, `crates/nit/src/cli/commands/{agent,hook.rs}` | PATTERNS.md § Agent hooks |
| `crates/nit/` | PATTERNS.md § The CLI |
| `crates/nit-core/src/worktree/` | README.md § Worktrees |
