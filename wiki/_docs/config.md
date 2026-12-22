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
args = ["--verbose"]             # added to every start
env = { FOO = "bar" }            # set for the session

[harnesses.agy]
provider = "antigravity"         # Google's `agy`; it has no config_dir
key_file = "~/.config/nit/gemini-key"   # its Gemini API key; keep it 0600

[agents.neon]
harness = "agy"
model = "gemini-4-neon-high"     # `agy models` lists them

[repos.app]                      # a checkout, set here and nowhere else
origin = "acme/app"              # the repo on its host: `owner/name` on GitHub, or a URL
path = "~/code/app"              # its checkout on this machine; cloned there if nothing is
base = "origin/main"             # what new branches fork from
copy = [".env"]                  # untracked files to copy into a new worktree
on_create = "npm install"        # run in a new worktree, after the copy
agent = "opus"                   # which agent works on this repo

[profiles.acme]                  # a Linear workspace: see Linear and pickup
key_file = "~/.config/nit/linear-acme"   # its API key; keep it 0600
team = "ENG"

[rules.bot]                      # a pickup rule, defined once
agent = "opus"
labels = ["bot"]

[projects.app]                   # where issues are in Linear
linear_project = "App"
repo = "app"                     # where they are worked
pickup = ["bot"]                 # its rules, by name
```

With no file there is one harness and one agent, both `claude`.

A setting the config no longer has (`linear_key_file`, or `team`, `project` and `pickup` in a repo's section) is refused, and the message writes out what replaces it.

`effort` is nit's word, the same for every harness; left out, it is the harness's own.

An Antigravity worker is never asked anything: `agy` cannot say it is waiting on you, so nit starts it with every permission prompt skipped (`--dangerously-skip-permissions`).

Antigravity runs on the Gemini API by key, whatever its own settings say: the harness's `key_file`, else `GEMINI_API_KEY` in the daemon's environment, read at each start. It needs nit's MCP server installed (`nit config agent setup`), and `--settings` in its agent's `args` is not used: nit passes its own, and `agy` takes the last.

## Hooks

```bash
nit config agent setup            # adds nit's hooks and MCP server to every harness's settings
nit config agent status           # current | outdated | missing, per settings file
```

The hooks are how a worker reports what it is doing, and each step it takes (a prompt, a tool call with its input and output, a stop), which nit keeps; they do nothing in a session nit didn't start. No worker starts or resumes without them. After upgrading nit, run `nit config agent setup` again to install the hooks a new nit adds.

## The environment

| Variable | What |
|---|---|
| `NIT_CONFIG_DIR`, `NIT_DATA_DIR`, `NIT_SOCKET` | where nit's files are (see [The daemon](/docs/daemon/)) |
| `NIT_MUX`, `NIT_MUX_SERVER` | the multiplexer, over the config's, and which of its servers |
| `NIT_NO_AUTOSTART` | commands never start a daemon themselves |
| `NIT_TELEGRAM_URL` | Telegram's Bot API, for a stand-in; a bot's token is a file its profile names |
| `GH_TOKEN` | the GitHub token, for the daemon; else `gh auth token` |
