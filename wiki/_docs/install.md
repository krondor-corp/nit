---
title: Install
slug: install
date: 2026-12-05
---

## From a checkout

```bash
gh repo clone krondor-corp/nit
cd nit
make install      # nit into ~/.cargo/bin; restarts a daemon running in the background
nit --version     # 0.1.0 (the commit it was built from)
```

## From a release

Releases are built for Linux x86_64 and macOS arm64 (Apple silicon). As the account that will run nit:

```bash
curl -fsSL https://raw.githubusercontent.com/krondor-corp/nit/main/install.sh | bash
```

It checks the download against its checksum, installs over the `nit` already on your `PATH` (else to `~/.local/bin`; `INSTALL_DIR` chooses), and restarts a daemon running in the background onto it. `NIT_VERSION=v0.1.0` installs that release instead of the latest, which is also how to go back to one.

## What it needs

On the `PATH` of whatever starts the daemon:

- `git`
- `gh`, signed in (`gh auth login`), or `GH_TOKEN` set for the daemon: how PRs are read and answered
- Claude Code (`claude`), 2.0.0 or later
- `rex` or `tmux`: where workers' sessions run. rex unless the config says `mux = "tmux"`

## First steps

```bash
nit config edit                 # agents, `mux`, each repo's Linear team and pickup rules
nit config agent setup          # nit's hooks and MCP server, into Claude Code's config
nit repo add app ~/code/app     # a repo to work in
nit                             # the terminal UI
```

Linear is optional. With no key, everything but issues works. See [Linear](/docs/linear/).

## Running the daemon

You don't have to start it: the first command that needs it starts one in the background. Or run it yourself in a terminal you keep, such as a tmux or Rex pane, where you see what it says:

```bash
nit serve
```

See [The daemon](/docs/daemon/) for status, restart and where its files live.

## Upgrading

Run the installer again. From the first release on, a newer nit carries the database forward: its schema only ever gains migrations. A database from an unreleased build that no release leads on from is refused, and the daemon prints the command to move it aside (threads and the record of workers go with it; worktrees and branches stay).
