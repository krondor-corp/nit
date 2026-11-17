# Documentation

| Doc | What |
|---|---|
| [../ROADMAP.md](../ROADMAP.md) | What nit is for, what is decided, what is built, what is next |
| [PATTERNS.md](PATTERNS.md) | How the code is put together: procedures, subjects, sign-in, the CLI, tests |
| [../README.md](../README.md) | Using it |

By source file:

| Touching | Read |
|---|---|
| `crates/nit-api/`, `crates/nit-server/src/server/procedures/` | PATTERNS.md § Procedures |
| `crates/nit-server/src/server/http/auth/`, `config.rs` | PATTERNS.md § Sign-in |
| `crates/nit-server/src/{auth,workspaces}/`, `migrations/` | PATTERNS.md § Subjects, § Workspaces |
| `crates/nit-server/src/docs/`, `crates/nit-api/src/docs/` | PATTERNS.md § Documents |
| `crates/nit/` | PATTERNS.md § The CLI |
| `crates/nit-server/web/`, `crates/nit-server/src/server/http/spa.rs` | PATTERNS.md § The web client |
| `crates/nit-core/` | README.md § Local worktrees |
