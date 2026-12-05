---
title: Threads and reviews
slug: threads
date: 2026-12-05
---

A thread is how you tell an agent something about its work, and how it tells you what it did.

## Writing one

In the terminal UI, `c` writes, and where you are decides what:

| Where | `c` writes |
|---|---|
| A worker's threads | a thread on the worker |
| A file in its changes | a thread on the file |
| A file's diff, lines selected with `v` | a thread on those lines, quoted |
| Inside a thread | the next message in it |

From the command line, `nit worker send <repo> <branch> "…"` says something in the worker's task thread.

## Delivery

A thread goes to the agent when it next stops, or straight away if it is idle. If the agent's session has ended, it is resumed with the thread. nit hands the agent one line naming the threads; the agent reads and answers them through nit's MCP tools.

The agent can:

- **say** something: an answer, or a question back. The thread is then `answered`, and back with you.
- **close** it as `resolved`, saying what it did and naming the commit, or as `ignored`, saying why.

An agent can't stop with a thread unanswered. After three tries nit hands the thread back to you.

## Closing and reopening

`x` resolves a thread and `i` ignores it. Writing in a closed thread reopens it and sends your message to the agent.

## Reviews

A review holds comments until you send them:

1. On a worker's changes, `R` starts a review.
2. Comment as usual. Each is held, not delivered.
3. `s` sends it: the agent gets them together, and answers each on its own. `X`, twice, throws the review away.

A worker's **reviews** tab lists the ones you have sent.

## What is kept

Threads are kept for good, with their repo and branch, after their worktree is removed. Their snapshots are kept until `nit repo prune`.
