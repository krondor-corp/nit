---
title: Overview
slug: overview
date: 2026-12-05
---

nit runs coding agents in git worktrees and keeps the conversation about their work in one place.

You give it work: a task you write, or a Linear issue. An agent takes it in a worktree of its own, commits, and opens a pull request. From then on, anything said about that work reaches the agent as a **thread** it has to answer: a comment you make in the terminal, a review comment on GitHub, a failing check, a conflict. Its answers come back to you, and to GitHub.

## The pieces

- **One binary, `nit`, with a daemon behind it.** The daemon runs as you, on your machine, and does the work. Every command is a call to it over a unix socket only you can open.
- **Workers.** A worker is a worktree with an agent running in it, in a tmux or Rex session you can open at any time.
- **Threads.** Comments on a worker, a file, or lines of a diff. Each is delivered to the agent, which must answer before it stops.
- **GitHub.** The agent opens its own PR. nit watches it once a minute and turns review threads, failing checks and conflicts into threads; the agent's answers are posted back.
- **Linear.** Issues are read with their linked documents, started by hand or picked up by rule, and filed from the terminal or by agents.
- **A terminal UI** over all of it: `nit`.

## What it is not

- **Not a hosted service.** One nit serves one OS user. A bot is another user with its own nit.
- **Not a session player.** nit keeps a record of what a worker's agent did and said (its steps, and Claude Code's transcript once a session ends), but it doesn't drive the session: it makes sure the worker is running, hands it threads, and makes sure they are answered. You watch the session in your multiplexer.
- **Not an editor.** Anything you write opens in `$EDITOR`.

## Where to go next

- [Install](/docs/install/) it and start the daemon.
- Read the [concepts](/docs/concepts/): workers, threads, snapshots, reviews.
- Learn the [terminal UI](/docs/tui/).
