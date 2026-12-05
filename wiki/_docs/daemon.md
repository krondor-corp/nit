---
title: The daemon
slug: daemon
date: 2026-12-05
---

One daemon runs as you and does the work. Commands reach it over a unix socket only you can open: there is no port, no key and no login.

```bash
nit serve              # the daemon, in the foreground: ctrl-c stops it
nit daemon status      # running or not: its version, foreground or background, socket, data
nit daemon start       # in the background, if it isn't running
nit daemon restart     # after upgrading nit: a running daemon is the old binary
nit daemon stop        # workers' sessions carry on
```

## Foreground or background

The first command that needs a daemon starts one in the background, with the environment of the shell that ran it: its `PATH`, its `CLAUDE_CONFIG_DIR`, its `LINEAR_API_KEY`. It logs to `daemon.log` in its data directory.

Or run `nit serve` yourself in a terminal you keep, such as a tmux or Rex pane. A daemon in the foreground is restarted where it runs, not by `nit daemon restart`: one started from another shell would have that shell's environment.

With `NIT_NO_AUTOSTART=1` set, commands never start one themselves.

## Only one

A daemon holds `daemon.lock` in its data directory for as long as it runs. A second one on the same data says which pid has it and stops.

## Where things live

| What | Where |
|---|---|
| Config: `config.toml`, `prompt.md` | `$NIT_CONFIG_DIR`, else `$XDG_CONFIG_HOME/nit`, else `~/.config/nit` |
| Data: the database, `daemon.log`, `daemon.lock`, workers' files | `$NIT_DATA_DIR`, else `$XDG_DATA_HOME/nit`, else `~/.local/share/nit` |
| The socket | `$NIT_SOCKET`, else `nit.sock` in the data directory |
| Worktrees | `.nit/<branch>` in each repo |

A shell and the daemon must agree on these. A command run where they differ finds no daemon on its socket and starts another on its own data. `nit daemon status` says which socket it asked.

## Versions

`nit --version` and `nit daemon status` say the version and the commit it was built from. When they differ, the daemon is an older build: restart it.
