---
title: Commands
slug: commands
date: 2026-12-05
---

`nit <command> --help` says more about each. `--json` prints results as JSON; `--plain` drops colour and symbols.

| Command | What |
|---|---|
| `nit` / `nit tui` | the terminal UI |
| `nit spawn <repo> [branch] [prompt]` | start a worker: `--agent`, `--issue`, `--draft`, `--base`; in a profile's home, `nit spawn <profile> [name] [prompt]` |
| `nit worker ls` / `watch` / `send` / `rm` | the workers: list, follow what one does, say something in a task thread, remove |
| `nit wt create` / `ls` / `path` / `rm` | worktrees with no agent |
| `nit repo ls` / `issues` / `prune` | the repos the config declares; `prune` clears removed workers' snapshots |
| `nit issue ls` / `show` / `new` / `pickup` | Linear issues: list, read, file, and what pickup would do |
| `nit config show` / `edit` | the config file |
| `nit config agent ls` / `setup` / `status` / `remove` | harnesses, agents, and nit's hooks in each harness |
| `nit config prompt show` / `edit` / `reset` | what every worker's agent is told first |
| `nit schedule ls` / `new` / `rm` | what a profile's standing worker is told at set times |
| `nit daemon status` / `start` / `stop` / `restart` | the daemon |
| `nit serve` | the daemon, in the foreground |
| `nit info` | what the daemon is, and every procedure it serves |
| `nit mcp serve` / `tools` | nit's tools for agents, over MCP |
| `nit version` / `nit --version` | the version, and the commit it was built from |

## For agents

Agents reach nit through its MCP server, which `nit config agent setup` adds to the harness. The tools they have:

| Tool | What |
|---|---|
| `thread_ls` | list its own worker's threads |
| `thread_get` | read a thread it was given |
| `thread_say` | answer, or ask back |
| `thread_close` | resolve (what it did, and the commit) or ignore (why) |
| `issue_get`, `issue_ls` | read Linear issues and their documents |
| `issue_new` | file an issue, for a pickup rule or none |
| `issue_set` | change an issue: state, title, description, assignee, labels, priority |
| `repo_issues` | a repo's open issues and its pickup rules |
| `repo_ls`, `worktree_ls`, `agent_ls`, `server_info` | what is there |

An agent can list and write only in its own worker's threads.
