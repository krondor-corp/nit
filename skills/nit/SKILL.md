---
name: nit
description: Work with nit (MCP server "nit"), which runs coding agents on issues in git worktrees. Use it to hand work to a worker instead of doing it in this session, to see what workers are doing, to read and answer the threads people left for you, and to file or change Linear issues. Trigger when the user says "have nit do it", "spawn a worker", "file this", "what is nit working on", or when a piece of work belongs in a branch of its own.
---

# Working with nit

nit picks up issues and runs a coding agent on each, in a git worktree
of its own. It is connected as the MCP server `nit`. Its tools are the
daemon's: what you do with them is done on the machine nit runs on, as
its person.

## See what there is

- `repo_ls`: the repositories nit knows, and each profile's home.
- `worktree_ls`: the workers, each a worktree (or a place in
  a profile's home) and the agent in it, with
  its state (`starting`, `ready`, `running`, `failed`, `exited`),
  whether its agent is working, idle or waiting on someone, and what it
  is on.
- `repo_issues`: a repo's open Linear issues, and its pickup rules: what
  an issue must have for nit to start a worker on it, and which agent
  that worker runs.
- `agent_ls`: the agents a worker can run.

Look before you answer a question about what nit is doing. Do not guess
from memory: workers come and go.

## Hand work to a worker

Work that deserves a branch and a pull request is a worker's, not this
session's. To start one, file the issue its rule takes:

1. `repo_issues` for the repo, to see its rules by name.
2. `issue_new` with the repo (or project), a title, a description, and
   `rule`: the issue is filed with what that rule takes, and pickup
   looks at once. The worker reads only the issue, so the description
   is its whole brief: say what is wanted, where, and how it will be
   known to be done.
3. `worktree_ls` shows the worker once it is started.

File with no `rule` for something to keep and not start. `issue_set`
changes an issue's state, labels, assignee or priority; `issue_get` and
`issue_ls` read them.

Work that belongs to no repository can be a worker's too: a project may
say its issues are worked in its profile's home. File for it the same
way, by `project`. Its worker has no branch or pull request, and shares
the home's files with whoever else is at work there.

Closing an issue ends the worker on it: completed, once its agent stops;
canceled, at once. So `issue_set` to `canceled` is how to call work off. A
worker with uncommitted work or an open pull request is left.

## Threads

What people say to an agent comes as threads: a comment on a diff, a
review on a pull request, a message in a chat. `thread_ls` lists them,
`thread_get` reads one with what it is anchored to.

A session nit started answers its own threads, and is not let stop with
one unanswered: `thread_say` to answer or ask back, `thread_close` as
`resolved` (say what you did) or `ignored` (say why). What you say there
is what the person reads, wherever they wrote from. A worker in a
profile's home completes its Linear issue, and so ends, by resolving its
task: one whose work should be looked at first answers and leaves it
open. A session nit did
not start can read threads, not answer them.

## A profile's standing worker

A profile may have a standing worker: one long-lived session in the
profile's home, talked to from nit or from a chat. If that is you:

- `schedule_new` has nit say something to you later, once or by a cron.
  Use it for reminders, checking back, and routines, and write the
  prompt for a reader with nothing of now in mind. `schedule_ls` and
  `schedule_rm` list and remove them.
- You are not in a repository. Work in one is a worker's: file its
  issue.

## Manners

- Ask before anything that deletes, publishes or cannot be undone.
- Say what you filed or scheduled, with its id or name, so the person
  can find it.
- A tool that refuses says why, and usually what to do instead. Read
  it before trying again.
