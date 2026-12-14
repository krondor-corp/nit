---
title: Concepts
slug: concepts
date: 2026-12-05
---

## Repos and worktrees

A **repo** is a checkout on your machine that nit knows by name, declared in the config (`[repos.app]` with its `origin` and `path`). nit makes **worktrees** in it, one per branch, under `.nit/<branch>`. A worktree made by hand with git is not nit's: it is never listed and never removed.

## Agents and harnesses

A **harness** is an agent command line installed on the machine (Claude Code, or Google's Antigravity) and a pointer to its config. An **agent** is a harness and a model. Both are named in the config, and a worker runs the agent its spawn names, else the repo's, else the default.

## Workers

A **worker** is a worktree with an agent running in it. A worktree has one worker, which lasts until you remove it. If its agent exits, the next spawn on the branch, or the next comment for it, resumes the same session, so the agent keeps what it knew.

A worker is `starting`, `running` (working, idle, or waiting on you), `failed` or `exited`.

## Threads

A **thread** is a conversation about a worker's work. It is on:

- the worker as a whole,
- a file, or
- lines of a file, as they were in a snapshot. The lines are quoted in the thread.

A worker's task is its first thread. Everything said in a thread is a **message**, from you, the agent, nit, or a GitHub login.

A thread is `pending` (to be delivered), `delivered` (with the agent), `answered` (back with you), `resolved` or `ignored`. Every change of state is recorded: who, from what, to what, when.

**Every thread given to an agent is answered.** An agent that tries to stop with one unanswered is kept going. After three tries nit hands the thread back to you and says so.

## Snapshots

A **snapshot** is the worktree exactly as it was at one moment, uncommitted work included, kept as a git commit off to the side. Every message keeps one, which is how nit shows what changed between two messages. A comment on lines is pinned to the snapshot you were looking at; later, the thread is followed to where those lines are now, or marked outdated if they changed.

## Reviews

A **review** holds your comments on a worker until you send it. The agent then gets them together, and answers each on its own.

## Pickup

A repo can take Linear issues on by itself. Rules in the config say which issues go to which agent. See [Linear](/docs/linear/).
