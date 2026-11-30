# nit roadmap

`nit` is an interim name. This file is the plan of record: what nit is for,
what has been decided, what is built, and what comes next, in order.
Change it when a decision changes.

Last updated: 2026-11-24.

## Direction, as of 2026-11-24

The scope narrowed again. Where this section and the rest of the file
disagree, this section wins; the sections below have not been rewritten
and still describe a central server with workspaces and shared context.

- **nit picks up issues, spawns workers on them, and tracks them.**
  That is the product.
- **One nit per OS user.** It is installed and run inside a user
  and is not shared across users. A bot is another user with its
  own nit, its own credentials and its own checkouts. Isolation is the
  operating system's, not a concept in nit's data.
- **No workspaces** (removed 2026-11-24). They were to separate a
  person's work from a bot's; separate users do that.
- **One binary, backed by a daemon.** The daemon is always what does
  the work and the CLI is only ever a client of it; the CLI starts it
  when nothing answers. It can also be installed as a service, for a
  box that must come back after a reboot.
- **The daemon is reached over a unix socket and nothing else**,
  trusted by file permission. No port, no keys, no tokens, no login
  (the TCP listener, key commands and worker tokens were removed
  2026-11-24): every call is the user's. It is still HTTP
  on that socket, so a port can be added back if another user's nit
  ever needs to be looked at.
- **Every command is a procedure.** The CLI never reads or writes state
  itself, so nothing depends on which machine a command runs on and
  networking can be turned on later without rewriting commands.
- **nit tracks the worktrees it made**, in the database, not by
  scanning repos. An agent's session is something a worktree may have.
  Worktrees made by hand are not nit's.
- **Agents**: a provider (what nit knows about one agent command line),
  a harness (a provider installed here, with a pointer to its config),
  an agent (a harness and a model). A spawn names an agent; it cannot
  carry a raw command.
- **Linear, specifically.** No generic issue-provider layer. nit reads
  issues and the Linear documents they link to, and gives them to
  agents. It is not a place to write documents.
- **No document store, no skills store** (removed 2026-11-24). Project
  context and skills live in the repo; planning documents live in
  Linear.
- **No web client, no user accounts, no sign-in.** Unchanged.
- **Feedback is threads** (decided 2026-11-24, see "The feedback
  loop"): GitHub reviews, CI, conflicts and your own diff comments are
  all threads in nit's database, kept for good. The agent must answer
  every one it is given, through nit.
- **Hooks are installed once per harness**, into its own settings.

- **Everything the user sets is under `nit config`**: the config
  file, agents and hooks, the system prompt. Secrets are not: the
  Linear key is a file the config names (`linear_key_file`), read at
  each use, or the daemon's `LINEAR_API_KEY`; one per nit, stored by
  nit nowhere (decided 2026-11-30).
- **The schema is one initial migration while nit has one user**, who
  wipes and resets a server at will (decided 2026-11-30): a change is
  made to it, not added after it, until there is data worth keeping.
- **The daemon picks issues up; a person does not trigger it.** `nit
  issue pickup` shows what the rules would do.

Deferred, not dropped: several machines each picking up work, and one
view across them. Keeping every command a procedure over HTTP is what
leaves that open.

Built from this list (2026-11-24): the single binary, the daemon on a
unix socket with no login, auto-start, `nit daemon` and `nit key`,
agent config and hook install behind the daemon, and worktrees as the
tracked record with the agent optional (`nit wt` is a daemon command;
a spawn uses the worktree that is there).

Linear, in part (2026-11-24): named connections, reading issues and
their linked documents, and `nit spawn --issue`.

Pickup (2026-11-24): rules in the one config (`nit config edit`),
`nit issue pickup`, a look on a schedule, the cap, and moving a
picked-up issue to started.

The system prompt (2026-11-24): what every worker's agent is told
first is a template the user can read, edit and reset (`nit config prompt`),
added to the agent's system prompt.

The code was reorganised to the conventions in `docs/PATTERNS.md`
(2026-11-24): names as types, a database foundation, operations on the
type, one file per command, a `config` module, and jig's command
context for the CLI.

Background jobs (2026-11-24), on Apalis as in generic: a worktree's
setup, moving an issue to started, a look for issues to pick up, and
pruning the queue are jobs in the daemon's own SQLite. A setup
interrupted by the daemon stopping is finished by the next one (about
20s after it starts); moving an issue is retried when Linear fails. A
scheduler enqueues the periodic ones. Plain jobs, not step-based
execution (as Inngest does): that is for later, if a job grows steps
worth resuming one by one.

nit's MCP server (2026-11-24): `nit mcp serve` bridges an agent's stdio
to the daemon's `/mcp`; every worker gets it on its command line, and
`nit config agent setup` installs it in each harness for the user's
own sessions, beside the hooks. Checked with Claude Code itself
(`claude mcp list`: connected).

The thread model (2026-11-24): threads on a worker, a file or lines of
a snapshot; reviews; delivery as the agent stops (the Stop hook keeps
it going), typed when it is idle, or as a new conversation when its
session is gone; the agent's MCP tools to answer; a stop with
unanswered threads held three times, then escalated; the inbox. Tested
with the stand-in harness; not yet with a real Claude session.

The terminal UI, first version (2026-11-24): `nit` alone opens it. The
inbox and workers; a worker's diff from a snapshot taken when you open
it, unified and syntax-coloured, with a mark on every line a thread is
on; the thread under the cursor below it. Vim keys; `v` selects lines,
`c` comments (on the line, lines, file or worker), `C` on the worker,
`R` starts and sends a review; reply (reopening a closed thread),
resolve, ignore, mark read; `s` shows what changed since the snapshot
on screen; `o` opens the worker's session (Rex focuses it; tmux
switches to it, or attaches and gives the screen back on detach). It
reads the daemon every second. Driven end to end with the stand-in
agent in tmux. A thread on lines of an earlier snapshot is shown on its
file's header until comments follow code as it moves (not built).

Workers as continued runs, and a semantics suite (2026-11-25): a
worker records the agent and harness it was started with and the
session id nit started it under (`--session-id`); an agent that exited
is resumed in that session (`--resume`), never replaced, whatever the
config says now. The MCP bridge says which worker's session it is in,
and an agent answers only its own worker's threads. `cargo test -p nit
--test semantics` drives all of it through procedures against a real
daemon, real tmux and the real hooks and MCP bridge, with a mock agent
in place of Claude Code. Not yet checked with a real Claude session.

The TUI on one repo, and new work from it (2026-11-30): the TUI is on
one repo at a time (the one it is run in, else the last one opened),
`p` picks another, and what waits in other repos is counted in the
title. `S` opens new work for the repo: a task (a branch, then a
prompt in your editor) or any of its open Linear issues, with ◆ on
those pickup would start by itself; `a` picks the agent. The daemon's
`repo_issues` lists a repo's open issues with what pickup would do with
each.

Threads as conversations (2026-11-30): every message keeps a snapshot
of the worktree as it was said, so what changed by each message (from
the one before; the first, from the base) and since the last, up to
now, can be shown. A reply may quote lines and stays in its thread. The
TUI shows a repo's workers as tabs, and for one worker its threads
(those waiting on you first), a thread as its messages with what
changed by each, and a message's changes as a diff; `c` writes a new
thread or the next message by where you are.

The task is a thread (2026-11-30): a spawn with a prompt (or an issue's
brief, said by nit) opens a thread on the worker marked as its task,
given to the agent with the prompt, which must answer it as any thread
before it stops. `nit worker send` is the next message in it, delivered
as threads are (typed when idle, at its stop when working, resuming an
ended session), not typed at once. A spawn on a worker that has one
says its prompt there.

Procedures settled (2026-11-30): thread_say and thread_close are both
yours and the agent's, the caller deciding who said it; worktree_diff
snapshots now when given no `to`; snapshots outlive their worker until
`nit repo prune`; a client refuses a daemon serving another
`API_VERSION`. The TUI still reads every thread each second: it should
ask for its repo's (thread_ls takes one).

Not built yet: the service install; moving an issue past started;
GitHub as a source of threads (see "The feedback loop"); a worker's
open PR in the TUI.

## Next: Linear, then the GitHub loop

Agreed in outline 2026-11-24. jig did both
(`crates/jig-core/src/{issues,github}/` there) and what it learned is
folded in.

### Linear

Linear specifically: no provider trait between nit and its API.

Built: one key, from the daemon's environment, `nit issue ls
| show` with linked documents, `nit spawn --issue` (Linear's branch
name, the issue and its documents as the prompt, the issue recorded on
the worktree, one worktree per issue).

Built as settled 2026-11-24: repo and pickup config held by the daemon
in the one config file; a rule as an agent, conditions that must all
hold and `any` alternatives; eligibility fixed at unstarted and
unblocked; first matching rule wins; `max_workers` per nit counting
only what pickup starts, in Linear's board order; the editable
system prompt.

Still to do here:

1. **nit moves the issue** as work progresses. Picking up moves it to
   started; which states follow, and when, is to be defined.
2. ~~nit's MCP server is installed by `nit config agent setup`~~, beside
   the hooks: built.
3. ~~The repo's `nit.toml`~~: its settings (`base`, `copy`,
   `on_create`, `agent`) are its section of the config, and nothing is
   read from a repo (decided 2026-11-30).

Not in this version: prompts you manage and attach (roles such as "a
UI specialist"), and per-repo instructions held by nit. A repo's own
agent docs already do the second. Two users taking the same issue
is not being guarded against.

From jig: resolve "me" through `viewer`; triage agents (a read-only
pass that enriches a new issue) were useful and can come later.

### The GitHub loop

1. **Find the PR** for a worktree's branch and record it. Through the
   `gh` command line, with jig's client ported: it uses the user's
   own GitHub login, so nit holds no token, and agents use `gh` too.
2. **Poll it** for what the agent should hear about: a failing check, a
   conflict, an unresolved review thread. While it is a draft only; once
   it is ready for review a person has it.
3. **Deliver**, queued until the agent is idle (its hooks say when),
   and once: what was delivered is recorded.
4. **Answer through nit.** `nit pr reply` and `nit pr resolve`, from the
   worker's session, so nit knows which comments are the agent's own.
5. **Merged** is the end of a worktree's work; what is cleaned up then
   is to decide.

## What nit is for

One person coordinating many coding agents, mostly on a remote machine,
from wherever they are. The work is:

1. **Create work.** Well-scoped tickets are the control plane. They live
   in Linear.
2. **Run it.** A server spawns agents on tickets, each in its own worktree
   and environment, and runs each ticket once.
3. **Review it.** Look at what an agent changed, say what's wrong with a
   specific piece of it, talk it through with the agent that wrote it, see
   what it does about it, repeat. This is where the friction is today, and
   it is the centre of the product.
4. **Get better at it.** The server keeps those conversations, and they
   feed back into the prompts and skills agents are given.

Alongside that, `nit` stays a plain local tool for git worktrees that
needs no server.

## Where this came from

nit follows [jig](https://github.com/krondor-corp/jig), which did the
orchestration half as a local CLI with a helper daemon. Three things
learned there shape nit:

- **The work moved to a server.** jig assumed you worked on the machine
  the agents ran on. In practice one remote machine runs the agents and
  several machines are sat at. That is client and server, not a mesh of
  equal peers — jig's peer "fleet" solved a symmetry that doesn't exist.
- **Getting into an agent's terminal is the multiplexer's job.** jig tried
  to own attaching to sessions across machines and multiplexers, and it
  got complicated fast. Rex and herdr already reach sessions on other
  machines. nit starts sessions, types into them, and knows if they're
  alive; it does not carry terminals.
- **State in files doesn't scale to this.** jig rebuilt each worker's
  state by folding an append-only event log. Everything nit wants to do
  (an API, a web client, "what needs me", conversations) wants a database.

nit is a new codebase. It does not link or port jig's code. What carries
over is what jig learned; see "Lessons to carry over" below.

## Decisions

Settled. Reopen one by changing this section, not by drifting.

| Decision | Choice |
|---|---|
| Codebase | New repo, from scratch. No jig code. |
| Shape | A server with clients: a CLI, an MCP surface for agents, later a terminal UI. No web client. |
| Structure | zim's: a CLI crate, a typed API crate, a core crate, a server crate. |
| Web client | None (removed 2026-11-19). The server serves no pages. |
| Procedures | Every operation is a typed procedure, served over `/rpc` and (when catalogued) `/mcp` — pack's pattern. No bespoke endpoints. |
| Database | SQLite. Postgres only if embeddings earn it. |
| Callers | No user accounts. An API key acts in one workspace and is the whole of a caller's identity. Keys are minted, listed and revoked by commands on the server's machine; `nit login` saves one. |
| Workspaces | In the data model from the start. A workspace holds the connections (Linear, GitHub) and the profiles and repos under them; a key acts in one. Made by the operator. |
| Tickets | Linear stays the tracker. nit keeps only what Linear can't know (which worker has a ticket, its PR). |
| Planning documents | Specs, roadmaps and design notes live in Linear, not in nit and not in version control. A ticket's linked documents travel with it into the agent's context. |
| Shared context | Narrowed (2026-11-17): a small set of **harness skills** — prefilled instructions for working inside nit's harness, which you can edit. Not a general skills library and not a document store. See "Skills, narrowed". |
| Repos | Named on the server, under a workspace. Not identified by remote URL. |
| Spawning | `spawn` means "on the server". |
| Local worktrees | Stay a first-class, serverless part of the CLI. |
| Conversations | Owned by the server, not by GitHub. GitHub reviews (bots, people) are still pulled in and answered. |
| Stacked PRs | First-class. You state a preference (stack this, or don't); the agent decides how to split the work into layers. |
| Coordination | One coordinating agent owns a piece of work end to end. Whatever it fans out to reports back to it. |
| Terminals | Not carried by nit. No full-terminal relay. Rex is the main multiplexer; others can host sessions. |
| Name | `nit` for now. The intent is to take over the `pack` name. |
| Workers | (2026-11-25) A worker is one continued agent run: its worktree, its harness as it was when it started (name, provider, program, config dir), and its session id, which nit makes and starts the harness with. A worktree has at most one: no agent clobbers another's work. It lasts until it is removed; a session that ended is resumed, never replaced. The agent config is a recipe for starting one, so changing it affects only workers started after. Reviewing another agent's work runs elsewhere (a copy, or the repo's root), later. `/clear` in a worker's session is not supported. |

## Built

Phase 0, the foundation. Everything here is tested and has been run end to
end.

- **CLI** (`crates/nit`): the `Op` pattern, results on stdout (`--json`),
  progress on stderr.
- **Local worktrees** (`crates/nit-core`, `nit worktree` / `nit wt`):
  create (an existing branch, one on the remote, or a new one from a
  base), list, path, remove. Worktrees live under `.nit/`, kept out of
  `git status` without touching `.gitignore`. A repo's section of
  the config can copy files in and run an `on_create` command. No server, no login, no network.
- **Server** (`crates/nit-server`): one process, SQLite, graceful
  shutdown.
- **Keys**: `nit-server workspace create | ls` and `nit-server key create
  | ls | revoke` on the server's machine; a token is shown once and only
  its hash is kept. `/rpc` and `/mcp` take it as a bearer token.
- **`nit login`**: given a key (a prompt that doesn't echo, stdin, or
  `--api-key`), checks the server accepts it, saves it.
- **Workspaces**: made by the operator; keys bound to one; the call
  context carries it.
- **Procedures**: the registry, `/rpc` (JSON-RPC 2.0), and `/mcp` (an
  opt-in catalogue as MCP tools). Two procedures so far: `whoami` and
  `server_info`.
- **MCP from the CLI**: `nit mcp config` prints an agent's config entry;
  `nit mcp tools` shows what an agent would see.

Phase 1, shared context — done:

- **Documents** (skills and conventions; see "Two kinds of document"
  below): text at a path in a workspace, with tags. Every change is
  a version, kept forever, with who made it and through what; deleting
  keeps the history. A write can name the version it expects, so two
  editors don't silently overwrite each other.
- **Six procedures** — `doc_ls`, `doc_cat`, `doc_write`, `doc_edit`,
  `doc_rm`, `doc_history` — all catalogued for MCP, so an agent can read
  and change shared context. Their input schemas come from the input
  structs' doc comments.
- **`nit docs`** in the CLI, including `nit docs edit` in `$EDITOR`.
- **The dev loop** (`make dev`): the server restarts on a Rust change.

Phase 2, repos and running work — the core is built (2026-11-20); what
is left is listed under the phase below:

- **Repos** (`nit repo add | ls | rm`): a checkout on the server's
  machine, by name, in a workspace.
- **Workers** (`nit spawn`, `nit worker ls | send | rm`): a worktree made
  by the same code as `nit wt create`, and an agent in a multiplexer
  session there, given the spawn's prompt. State is a row in the
  database. A spawn returns at once; setup runs in two recorded phases
  (worktree, session), and a failure keeps what was made and what was
  said. A branch has one worker. A worker's base can be any ref and it
  can have a parent worker.
- **The multiplexer contract**: start, type, alive, kill. Rex and tmux,
  chosen by `NIT_MUX`. In Rex a repo is a session and a worker a window
  in it (2026-11-20); in tmux a worker is a session. Run end to end against both (a Rex server and a
  tmux server started for the purpose).
- **Hooks**: `nit agent setup | status | remove` installs Claude Code
  hooks user-wide; `nit hook working | idle | waiting` reports to the
  server with the worker's own key. A worker reads as working, idle or
  waiting on you. A session that has ended is seen as exited when the
  worker is next listed.
- **Harnesses and agents** (2026-11-23): a harness is a provider nit
  knows (Claude Code) plus a pointer to its config; an agent is a
  harness and a model. Both are listed per machine in `config.toml`
  (`nit agent ls | edit`). A worker runs the agent its spawn names, else
  the repo's (in its section of the config), else the default, and
  records which. A
  harness that is missing or older than the provider's minimum fails
  the spawn. A spawn cannot carry a raw command any more. Hooks are
  installed once per harness.

A web client (a Yew + WASM document editor) was built in this phase and
removed on 2026-11-19; it is in the history at `7066d8a`.

## Next, in order

The order is by what depends on what, then by value. Each phase should end
with something usable.

### Two kinds of document

Decided 2026-11-17, after Phase 1 was built. Documents come in two kinds,
and they want different homes:

| | Context given to agents | Planning documents |
|---|---|---|
| Examples | The harness skills (see "Skills, narrowed") | Specs, roadmaps, design notes |
| Read by | Every agent, automatically, at spawn | You and an agent, working on it; tickets point at it |
| Needs | Exact versions, so a correction can be traced to the text that caused it | A good editor, and links to and from tickets |
| Home | nit | Linear |

Why Linear for the second kind (checked against Linear's docs):

- A document attaches to a project, initiative, team, issue or cycle, so
  a loose spec has a home (a team's documents, added June 2026).
- It is mentioned from an issue's description or comments with `@`, and
  mentions issues the same way.
- It has a collaborative editor, inline comments, and a version history
  you can revert from; an agent's edits are recorded as checkpoints.
- Agents reach it today through Linear's MCP server, and its API reads
  and writes a document's content as Markdown.

What nit adds is in Phase 3: a ticket's documents go into its worker's
context.

Not verified: whether the API refuses a write against a stale version
(nothing suggests it does — an agent's write could overwrite an edit made
at the same moment, recoverable from history), and whether earlier
versions can be read through the API.

This ties nit to Linear more closely: with another tracker there would be
no planning documents.

### Skills, narrowed

Decided 2026-11-17: shipping a general skills store in Phase 1 was hasty.
There is no use for a free-form library of skills yet.

What is wanted instead is what `jig init` does today, made editable:

- **A prefilled set of harness skills.** The instructions an agent needs
  to work inside nit's harness — how to check its work, open a draft PR,
  find and update its ticket, respond to review. jig seeds four
  (`check`, `draft`, `issues`, `review`) plus `AGENTS.md`; that set is
  the starting point.
- **They ship with nit and are there from the start**: a new workspace
  has them without anyone writing anything.
- **You can edit them**, per workspace, and get back to the shipped
  version.
- **They are installed into a worktree at spawn** (Phase 2).

What this means for what Phase 1 built:

- The store, its versioning, the procedures, `nit docs` and the web
  editor stay as they are. They become the place the harness skills are
  kept and edited, and versions still matter: Phase 7 traces a correction
  back to the text an agent was given.
- No code changes yet. When Phase 2 needs skills, the work is: ship the
  defaults, seed them into a workspace, add "reset to the shipped
  version", and decide whether free-form paths and tags stay or the store
  is closed down to the known set.
- Until then, nothing depends on the store, and nothing more should be
  built on it.

### Phase 1 — Shared context (done)

Documents, their procedures and the CLI are built; see "Built" above. Left over, for the phases that need them:

- **Shipping and seeding the harness skills** (see "Skills, narrowed"):
  the defaults, seeding a workspace, resetting one to its shipped
  version. That also answers which documents go into a worktree: the
  harness skills, all of them.

Prior art: the old `krondor-corp/pack` repo (document and tag model, the
editor, the MCP tool list) and jig's `docs/knowledge-platform-spec.md`.

### Phase 2 — Repos and running work (core done)

Repos, workers, `nit spawn`, the multiplexer contract and hooks are
built; see "Built" above. Left:

- **Profiles.** A repo sits directly under a workspace; there is no
  profile in the data model yet, and no `nit workspace edit` /
  `nit profile edit`.
- **The harness skills** installed for a worker, with the versions
  recorded against it. Following Rex, the likely shape is a stub skill
  installed once per user whose text comes from the `nit` binary.
- **MCP for a worker's agent.** Nothing registers nit's MCP server with
  a spawned agent. A user-wide entry would be broken in every
  session that isn't a worker's; passing a per-worker config at launch
  is the other option. Not chosen.
- **Other agents' hooks.** Claude Code only.
- **Real Claude under it.** The whole path has been run with a stand-in
  agent command, not with a Claude session: the hook events chosen
  (`UserPromptSubmit`, `PostToolUse`, `Stop`, `Notification` on a
  permission prompt) are untested against the real thing.

### Phase 3 — Tickets and the PR loop

- Linear as the source of tickets: spawn from a ticket, by rule or on
  request, once.
- **A ticket's documents travel with it.** When a worker is spawned on an
  issue, the Linear documents the issue links or mentions (and its
  project's) are read and put in the agent's context, beside the skills.
  The worker gets Linear's MCP server too, so it can update the spec it
  is working from.
- GitHub through `gh`, as you, so nit holds no token: PRs, checks,
  reviews.
- The PR loop: CI failures, conflicts and review comments reach the
  worker.
- The polling as jobs on the scheduler (`tasks/`, `scheduler.rs`).
- **Don't hard-code the flat case** (for Phase 5): a PR's base may be
  another PR's branch.

### The feedback loop (decided 2026-11-24)

GitHub and the review loop are one thing: feedback, held as threads.
The model is built first, with GitHub as its first source and your own
diff comments next. This replaces jig's nudges, which re-sent a failing
check on a timer for as long as it failed, whatever the agent did.

- **One record per item**: a review thread, a failing check on a commit,
  a conflict, your comment on a diff. Each has its history and a status.
  Nothing in a thread is deleted: messages, what was delivered and when,
  and the outcome (the commit that answered it, the reason it was
  ignored) are the record Phase 7 learns from. Session transcripts are
  left for Phase 7.
- **What is watched**: the PRs of nit's workers only.
- **CI**: a failure is raised once for the commit it happened on. A new
  failing commit raises it again; nothing else does.
- **Conflicts and a moved base**: nit rebases when that applies cleanly.
  Only a real conflict becomes a thread.
- **Delivery**: when the agent stops working. A review (from GitHub or
  from nit) arrives as one unit; single comments go as they come, with
  whatever else is waiting.
- **The agent must answer every item it is given**, through nit's
  tools: reply, resolve with a reason, ignore with a reason, or escalate
  to your inbox with a note. nit's Stop hook does not let a turn end
  while an item it was given is unanswered. If the agent cannot answer
  (its tools are broken, say), nit escalates for it after a few blocked
  stops, saying so.
- **Nothing is delivered again on a timer.** An item is delivered once;
  you can reopen anything (an ignored flake, a resolved thread) and it is
  delivered again with your note. You can resolve or ignore too.
- **GitHub threads stay GitHub threads**: the agent's reply is posted
  back there, and the thread resolved there when nit's is. The agent
  never posts to GitHub itself, so nit knows its own comments. On the
  PR: a reply is a reply in that review thread; resolving replies with
  the commit that addressed it and marks the conversation resolved;
  ignoring replies with the reason and leaves it open, so you can
  overrule it; escalating posts nothing. A new comment on the PR thread
  reopens nit's and is delivered. nit posts through `gh`, so as you, and
  every post carries a marker ("*(agent, via nit)*") so reviewers can
  tell it is not you typing. (Decided 2026-11-24.)
- **Live work can be commented on**, before any PR, through snapshots
  (below).
- **nit delivers; it does not own the session.** It never records,
  mirrors or exposes an agent's session: you attach through your
  multiplexer when you want to take over. nit makes sure the worker's
  session is running and its worktree exists, sends it threads, and sees
  that each gets a response.
- **Answers come only through nit's MCP tools.** Nothing is read from
  an agent's turn or transcript. Any harness that runs nit's MCP server
  works the same way.
- **A session that is gone** when a thread is due: nit resumes the
  worker's session (decided 2026-11-25, see "Workers"), with the threads
  as its prompt. The agent keeps its context.
- **An agent answers only its own worker's threads.** The MCP bridge
  says which worker's session it is in; a thread tool on another
  worker's thread is refused. A session nit didn't start (no worker) can
  read threads and not answer them. This keeps agents in their lane; it
  is not a wall: the socket is the boundary.
- **How threads start**: a standalone comment; a review; and, later, a
  plain message with no anchor, for general feedback.
- **A comment is on** nothing (the worker), a file, or a line or lines.
  A line comment is written against what you were looking at: a snapshot
  of the worktree, uncommitted changes included. The comment quotes the
  code, so it stays readable whatever happens to the branch.
- **Snapshots are internal.** Each view of a diff is one: a commit object
  of the worktree made off to the side (as `git stash create` does),
  held by a ref under `refs/nit/`. The TUI draws from it and diffs it
  against now; the agent never has to resolve one.
- **A review is a set of threads** written and delivered together. Each
  is answered and resolved on its own; a review is done when all of them
  are. What you say about the review as a whole is a thread in it with
  no anchor. Reviews are started with a key; outside one, each comment
  goes on its own.
- **The agent can say which commit addressed a thread**, so you can open
  exactly that change.
- **The terminal UI** (decided 2026-11-24): `nit` with no command opens
  it. The first version is workers, diffs, threads and the inbox; issues
  and each worker's open PR come next. Unified diffs, syntax-highlighted
  (ratatui, crossterm and syntect, as octorus); vim keys. A worker's
  diff is against its base, from a snapshot taken when it is opened.
  The inbox holds answered threads, escalations, ignored items and
  workers that stopped. A key opens a worker's session in its
  multiplexer. It sees this user's nit only.
- **The TUI is on one repo at a time** (decided 2026-11-30): work
  rarely crosses repos, and up to about five are in use at once. It
  opens on the repo it is run in, else the last one opened; a picker
  switches. What waits in the others is counted, not listed. Spawning
  from it (ad hoc tasks, mostly) and starting an issue are one screen,
  where every open issue is listed and those pickup would take are
  marked.
- **The task is the worker's first thread** (decided 2026-11-30), and
  nudges are messages in it: the agent answers both as any thread, and
  each answer shows what changed for it. Other threads stay separate:
  each is a concern resolved on its own.
- **Threads are linear conversations about change** (decided
  2026-11-30): a thread is listed by worker, read as its messages in
  order, and each message opens what had changed by then. A reply
  quoting lines is the next message, never a sub-thread. One key writes
  (`c`); where you are says whether it starts a thread or continues
  one.
- **Where you see it**: the terminal UI (moved up from "Later"), whose
  inbox is the only notification for now. Notifications on other
  devices come later.

### Phase 4 — The review loop

*The centre of the product. Its model is the hard part: prototype it
before building much on top.*

- **Snapshots**: the server records a worktree's exact state (committed or
  not) as a git object, so a comment has something fixed to point at.
- **Threads**: anchored to a snapshot, file and lines; open, answered,
  addressed, resolved; from you, a GitHub reviewer, or a bot.
- **Delivery**: a comment goes, with its code, into the session of the
  agent that wrote it.
- **Answers**: through nit's MCP tools only (see "The feedback loop").
- **What changed since**: the diff between the snapshot you commented on
  and now.
- **An inbox**: threads waiting on you, across every worker.
- **The terminal UI** (octorus-inspired, ratatui): workers, diffs,
  threads, the inbox. Built with this phase, not later.
- **The harness adapter**: deliver a message, know when a turn ends and
  what was said, expose tools. Claude Code first.
- **Don't hard-code the flat case** (for Phase 5): a thread can be routed
  to a worker other than the one whose diff it was written on.

### Phase 5 — Stacks and coordination

*jig can't make stacked PRs in a first-class way, and when one agent fans
work out to others, their feedback never gets back to it. Both are fixed
by the same two ideas: workers form a tree, and a stack is a thing the
server knows about.*

- **A stack**: an ordered chain of branches, each based on the one below,
  each with a PR targeting the one below.
- **You state a preference, the agent decides how.** A ticket or a spawn
  can say "stack this" (or "one PR"); how the work splits into layers is
  the coordinating agent's call.
- **One coordinating agent** owns the work. It may write every layer
  itself or spawn a worker per layer; either way it is their parent.
- **Feedback goes up the tree.** A child's events — PR opened, CI failed,
  a review comment, finished — are delivered into the coordinator's
  session, by the same mechanism as a review comment.
- **The coordinator works through MCP**: spawn a worker, read its threads,
  reply, with permission over its own children only.
- **Restacking**: when a lower layer changes, everything above is rebased.
  Done mechanically where it applies cleanly; a layer's owner is told
  when it doesn't.
- **Routing a comment to the right layer**: a comment on layer 3 whose fix
  belongs in layer 1 goes, by default, to whichever layer introduced the
  code it is anchored to. The coordinator can overrule that.
- **Merging bottom-up**, retargeting the PRs above as each lands — and
  rebasing them when the merge was a squash.

Tickets' blocked-by relation gets a second reading here: jig read it as
"wait until the blocker has merged"; in a stack it means "start on top of
the blocker's branch now".

### Phase 6 — merged into the feedback loop

GitHub reviews are the feedback loop's first source (above).

### Phase 7 — Learning from the conversations

- Record which context versions each worker had.
- **Promote a correction**: one action on a thread turns it into an edit
  to a skill.
- **Spot patterns**: the same correction across workers and repos.
- **Draft the fix**: an agent proposes the skill edit; a person accepts.
- The MCP surface is the way in for all of it: an external agent (and
  later an internal one) reads conversations and proposes changes through
  the same tools.

This changes jig's earlier "curation is human-only" decision to "agents
propose, a person decides".

### Later

- **Notifications elsewhere**: on a phone, another app, for a nit on a
  machine you are not at.
- **Isolation**: sandboxing agents beyond a worktree. Needed before
  giving a key to anyone you don't fully trust (see below).
- **People**: accounts, roles and scoped keys, if the server is ever
  shared with someone who shouldn't have everything.
- **Keys from the CLI**: `nit logout` revoking the key, not only
  forgetting it.
- **Shell integration**: `cd` into a worktree from `nit wt`.
- **One binary**: `nit server run`, instead of a separate `nit-server`.

## Not doing

- A web client.
- Carrying a full terminal through the server.
- A peer mesh between orchestrating machines, or assigning tickets to
  machines.
- Remote attach for tmux or herdr.
- Being an issue tracker.
- Identifying repos by their remote URL.

## Open questions

- **Stacks: who restacks?** The server, mechanically, or each layer's
  agent? And what happens to layers above while a lower one is being
  reworked?
- **Stacks: one session or several?** Does the coordinator write all the
  layers itself by default, spawning children only when the work is
  parallel?
- **The harness skill set**: exactly which skills ship, and whether the
  store stays free-form or is closed to that set.
- **Linear overlap**: Linear now has its own agent, shareable agent
  skills, and diffs for pull requests. How much of the review loop
  (Phase 4) and of skills should lean on those rather than be built here
  is worth a look before Phase 4 starts.
- **What a profile holds**, exactly, and whether a repo can sit under
  more than one.
- **How a worker is named.** Today by repo and branch, as two arguments.
- **A spawn on a branch that already has a worktree** is refused. Should
  a worker be able to adopt one made by hand?
- **Removing a worker forgets it.** Its row is deleted; nothing records
  that it ran. Phase 3 will want to know a ticket was already worked.
- **The review loop (Phase 4)**: in the current span, or after the
  orchestration engine works.
- **The worktree-only build**: a cargo feature, or just the same binary
  used without a server.
- **`nit spawn` with no server configured**: refuse, or run locally and
  unmonitored?
- **Rex**: is the client an integration with Rex (actions, a block), or
  just something you run inside it? And does a session on a remote Rex
  server show up in the local app the way this plan assumes?
- **The name**: taking `pack` means archiving or renaming the old repo and
  site first.

## Known limits

- **A workspace separates data, not execution.** Once the server runs
  agents, every workspace's workers will run as the same user on the same
  machine, with the same credentials. Give keys only to people you trust
  until isolation exists.
- **A key is all-or-nothing.** Whoever holds one can do everything in its
  workspace; there are no roles or scopes, and no record of which person
  used it beyond the key's name.
- **Keys travel in the clear unless you add TLS.** The server speaks
  plain HTTP; off loopback it belongs behind a reverse proxy.
- **A worker's key can do everything in its workspace**, like any key:
  spawn workers, remove them, type into other sessions.
- **An agent stuck before its hooks load looks like one that is
  running.** Claude Code's trust prompt in a new worktree comes before
  any hook fires, so that worker reads `running` with no activity, not
  `waiting`.
- **Making a key needs a shell on the server.** There is no way to mint
  one remotely.

## Lessons to carry over from jig

Requirements, so they aren't rediscovered:

- Worktree setup has phases (create, copy files, run the hook, launch the
  agent). Each can fail, and the failure must be recorded and shown, with
  its output, not lost.
- A worktree whose setup failed is kept, so it can be looked at.
- A ticket must run once. Two things deciding to spawn it at the same
  moment must not both win.
- State a long-running process reads at startup goes stale. jig's daemon
  never noticed repos added after it started. Read it when it's needed.
- An agent stuck on a prompt (a trust dialog) looks exactly like an agent
  that is thinking. "Needs you" has to be detected, not assumed.
- Hooks are the reliable signal of what an agent is doing. Scraping a
  terminal is not.
- Tests that start real processes need their own config, data and ports,
  or they collide with each other and with the developer's own setup.
