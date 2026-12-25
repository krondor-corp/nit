---
title: GitHub
slug: github
date: 2026-12-05
---

A worker's agent opens its own PR, with `gh`, as you. nit holds no GitHub token: it borrows yours, from `gh auth token`, or `GH_TOKEN` in the daemon's environment.

## PR mode

How the PR is opened is the worker's **PR mode**, set by its spawn (`--draft`, or `d` in new work) or the pickup rule that took its issue (`draft = true`):

- **ready** (the default): opened ready for review. Its review threads, failing checks and conflicts reach the agent for as long as it is open.
- **draft**: opened as a draft, and heard only while it is one. Mark it ready for review and it is people's: nothing more goes to the agent.

## What nit watches

Once a minute nit looks at each worker's PR, found by its branch. `f` in the terminal UI looks now.

- **Review threads.** Each unresolved one becomes a thread for the worker, from the reviewer's login, on the lines it is on. What is said in it later follows.
- **Failing checks**, with the tail of the failing job's log, and **conflicts** with the base: said in the worker's task thread, once for each commit they are about.
- **A merged PR** ends its worker: its session, its worktree and its local branch go. Its threads stay.

Conversation comments on the PR, and the summary a reviewer writes when submitting a review, are not read yet. Only review threads are.

## Answers go back

The agent answers a GitHub thread like any other. nit posts its answer there as a reply, and resolves the conversation when the agent resolves the thread.

Replies go up under your login, so each is signed with who answered:

> — *opus in Claude Code, via [nit](https://nit.krondor.org)*

What nit is to post waits in an outbox and goes up once each, in order. A post GitHub refuses is tried again each minute; after five tries nit says so in the thread.

## Linear

Linear's own GitHub integration moves the issue to In Review and Done. nit moves it to In Progress, when a worker starts on it. An issue completed while the PR is open leaves the worker to the merge; one closed with no open PR [ends its worker](/docs/linear/#when-an-issue-is-closed).
