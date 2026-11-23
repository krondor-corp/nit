# Documentation

| Doc | What |
|---|---|
| [../ROADMAP.md](../ROADMAP.md) | What nit is for, what is decided, what is built, what is next |
| [PATTERNS.md](PATTERNS.md) | How the code is put together: procedures, subjects, keys, workers, multiplexers, the CLI, tests |
| [../README.md](../README.md) | Using it |

By source file:

| Touching | Read |
|---|---|
| `crates/nit-api/`, `crates/nit-server/src/server/procedures/` | PATTERNS.md § Procedures |
| `crates/nit-server/src/server/http/auth.rs`, `src/auth/`, `src/admin.rs`, `main.rs` | PATTERNS.md § Keys |
| `crates/nit-server/src/{auth,workspaces}/`, `migrations/` | PATTERNS.md § Subjects, § Workspaces |
| `crates/nit-server/src/docs/`, `crates/nit-api/src/docs/` | PATTERNS.md § Documents |
| `crates/nit-server/src/{repos,workers}/`, `crates/nit-api/src/{repos,workers}/` | PATTERNS.md § Workers |
| `crates/nit-server/src/mux/` | PATTERNS.md § Multiplexers |
| `crates/nit-core/src/{harness,agents}.rs` | PATTERNS.md § Harnesses and agents |
| `crates/nit/src/cli/commands/{agent,hook.rs}` | PATTERNS.md § Harnesses and agents, § Agent hooks |
| `crates/nit/` | PATTERNS.md § The CLI |
| `crates/nit-core/` | README.md § Local worktrees |
