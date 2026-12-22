---
title: Spawning work
slug: spawning
date: 2026-12-05
---

```bash
nit repo ls                        # the checkouts the config declares (`[repos.<name>]`)
nit spawn app fix/login "the login form loses its error on resubmit"
nit spawn app fix/slow "the list page is slow" --agent sonnet
nit spawn app fix/ux "first pass at the form" --draft   # its PR opens as a draft
nit spawn app --issue KRO-12       # a Linear issue, on the branch Linear names for it
```

A spawn starts the agent in the worktree nit tracks for the branch, making one first if there is none. The prompt becomes the worker's task thread, which the agent must answer.

## Workers

```bash
nit worker ls                      # starting, running (working | idle | waiting on you), failed, exited
nit worker watch app fix/login     # what its agent does, a line each as it does it
nit worker send app fix/login "also cover the empty-password case"   # said in its task thread
nit worker rm app fix/login        # ends the session, removes the worktree, keeps the branch
```

A worker keeps the agent and harness it was started with. Changing them in the config changes the workers you start after.

In Rex each repo is a session, `nit-<repo>`, and each worker a window named for its branch. In tmux each worker is a session, `nit-<repo>-<branch>`. Attach with the multiplexer itself, or `o` in the terminal UI.

## Worktrees alone

nit also makes worktrees with no agent in them:

```bash
nit wt create feat/login          # a new branch, in .nit/feat/login
nit wt ls
cd "$(nit wt path feat/login)"
nit wt rm feat/login              # the branch is kept
```

A new branch forks from `--base`, else the repo's `base` in the config, else the remote's default branch.

## What every agent is told

Every worker's agent is told the same things first, added to its system prompt: where it is working, what it can call, and how to proceed. It is a template, and yours to change:

```bash
nit config prompt show      # {repo}, {branch}, {worktree}, {issue} are filled in
nit config prompt edit
nit config prompt reset     # back to the one nit ships
```

The task itself is given after it.
