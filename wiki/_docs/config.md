---
title: Configuration
slug: config
date: 2026-12-05
---

Everything you set is under one command:

```bash
nit config show | edit                    # the config file
nit config agent ls | setup | status      # what the daemon finds installed, and nit's hooks in it
nit config prompt show | edit | reset     # what every worker's agent is told first
```

`nit config edit` opens `config.toml` in `$EDITOR`. A mistake is refused, not saved. The file is read at each spawn, so an edit needs no restart, except `mux`.

## The file

```toml
default = "opus"                 # the agent a spawn gets if it names none
max_workers = 3                  # the most picked-up workers at once
linear_key_file = "~/.config/nit/linear-key"
mux = "tmux"                     # where workers' sessions go: rex (if left out) or tmux

[harnesses.claude]
provider = "claude-code"

[harnesses.work]
provider = "claude-code"
config_dir = "~/.claude-work"    # the user's own, if left out

[agents.opus]
harness = "work"
model = "opus"                   # the harness's own, if left out
effort = "high"                  # low | medium | high | xhigh | max
permissions = "auto"             # what it does unasked: ask | edits | auto | all
args = ["--verbose"]             # added to every start
env = { FOO = "bar" }            # set for the session

[harnesses.agy]
provider = "antigravity"         # Google's `agy`; it has no config_dir
key_file = "~/.config/nit/gemini-key"   # its Gemini API key; keep it 0600

[agents.neon]
harness = "agy"
model = "gemini-4-neon-high"     # `agy models` lists them

[repos.app]
base = "origin/main"             # what new branches fork from
copy = [".env"]                  # untracked files to copy into a new worktree
on_create = "npm install"        # run in a new worktree, after the copy
agent = "opus"                   # which agent works on this repo
team = "KRO"                     # its Linear team
project = "app"                  # and project

[[repos.app.pickup]]             # see Linear and pickup
agent = "opus"
labels = ["bot"]
```

With no file there is one harness and one agent, both `claude`.

`effort` and `permissions` are nit's words, the same for every harness. Left out, they are the harness's own, but for Antigravity's permissions, which are `all`: `agy` cannot say it is waiting on you, so `ask` and `edits` are refused for it, and its `auto` can still stop on a command it judges unsafe without nit hearing of it.

Antigravity runs on the Gemini API by key, whatever its own settings say: the harness's `key_file`, else `GEMINI_API_KEY` in the daemon's environment, read at each start. It needs nit's MCP server installed (`nit config agent setup`), and `--settings` in its agent's `args` is not used: nit passes its own, and `agy` takes the last.

## Hooks

```bash
nit config agent setup            # adds nit's hooks and MCP server to every harness's settings
nit config agent status           # current | outdated | missing, per settings file
```

The hooks are how a worker reports what it is doing; they do nothing in a session nit didn't start. No worker starts or resumes without them.

## The environment

| Variable | What |
|---|---|
| `NIT_CONFIG_DIR`, `NIT_DATA_DIR`, `NIT_SOCKET` | where nit's files are (see [The daemon](/docs/daemon/)) |
| `NIT_MUX`, `NIT_MUX_SERVER` | the multiplexer, over the config's, and which of its servers |
| `NIT_NO_AUTOSTART` | commands never start a daemon themselves |
| `LINEAR_API_KEY`, `LINEAR_API_KEY_FILE` | the Linear key, for the daemon |
| `GH_TOKEN` | the GitHub token, for the daemon; else `gh auth token` |
