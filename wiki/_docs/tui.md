---
title: The terminal UI
slug: tui
date: 2026-12-05
---

`nit` with no command opens the terminal UI on one repo: the one you run it in, else the last one you were on. `?` lists every key.

## Workers

It opens on the repo's workers, one card each: its branch and issue, what it is doing, what waits, its PR, and its last commit.

| Key | Does |
|---|---|
| `enter` | into the worker |
| `space` `w` | back to the workers, from anywhere |
| `p` | another repo (type to narrow) |
| `S` | new work |
| `o` | open the worker's session |
| `P` | open its PR in your browser |
| `f` | look at its PR on GitHub now |

## A worker's tabs

`tab` goes through four:

**Threads**, in groups: **ready** (back with you), **working** (with the agent: queued, given, read, on it, or held in your review), and **resolved**, folded until you open it. `enter` opens a thread.

**Steps**, what its agent did and what was said, turn by turn, as it happens: a line for each tool call (`✓ Bash make check`), the running one last with how long it has run. On the last line you follow along; `enter` on a message opens its thread.

**Changes**, from the worker's base to now, uncommitted work included: a list of files, each with what happened to it (A, M, D, R), lines added and removed, and the open threads on it. `t` shows a tree of folders. `enter` opens one file's diff; `]` and `[` go to the next and previous file.

**Reviews**, the newest first, each with how many comments it holds and where they are now.

## In a file's diff

Each thread is shown whole under the lines it is on. Open ones are unfolded; resolved ones are folded to what was said last.

| Key | Does |
|---|---|
| `v` or `V` | select lines |
| `c` | comment: a new thread on the selection, the file's header, or a reply when you are in a thread |
| `x` / `i` | resolve / ignore the thread you are in |
| `enter` | fold or unfold a thread; on a message, open the conversation |
| `esc` | back to the files |

## A conversation

A thread's messages in order, each with how much changed in the worktree since the one before (`2 files +3 -1`). `enter` on a message opens those changes. In a message's changes, `c` starts a new thread on code and `r` replies in the thread you came from, quoting the lines.

## Reviews

On a worker's changes:

| Key | Does |
|---|---|
| `R` | start a review: comments are held until you send it |
| `s` | send it: the agent gets them together |
| `X` | throw it away (press twice) |

## New work

`S` opens new work:

- **task**: name a branch, choose an agent, then write what to do in your editor.
- **issue**: choose a status, then a pickup rule (or none), then write `issue.md`: a header (`title`, `status`, `rule`) and the description.
- Below, every open Linear issue of the repo. ◆ marks those pickup would start by itself. `enter` starts one; `a` changes the agent, `d` toggles a draft PR.
