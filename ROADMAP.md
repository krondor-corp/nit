# nit roadmap

What nit is, what is built, what is next, and what is known not to
work. Rewritten 2026-12-03; decisions keep their dates. The README says
how to use what is built; `docs/PATTERNS.md` says how the code is kept.

## Direction

- **nit picks up issues, spawns coding agents on them in git worktrees,
  and tracks them through review.** That is the product.
- **One nit per OS user**, installed and run as that user, never as
  root. A bot is another user with its own nit, credentials and
  checkouts: isolation is the operating system's. (Decided 2026-11-24.)
- **One binary, backed by a daemon.** The daemon does the work; the CLI
  and the TUI are clients, and the first command that needs the daemon
  starts it. Every command is a procedure: nothing reads or writes nit's
  state but the daemon.
- **The daemon is reached over a unix socket and nothing else**,
  trusted by file permission: no port, no keys, no login. It is HTTP on
  that socket, so a port can come back if a machine's nit ever needs to
  be looked at from another.
- **nit tracks the worktrees it made or was given**, in its database,
  never by scanning repos: a worktree made outside nit is tracked because
  someone attached it (2026-12-14, KRO-359). A worktree has at most one
  worker: an agent's session, continued (resumed, never replaced) until
  the worktree is removed. An attached worker ends as any other, when its
  PR merges or its issue is closed; the main checkout is never attached: nit always works in a
  worktree, and a conversation had in the main checkout comes in through
  a new one (KRO-366). Pack `/nit/roadmap/attaching-worktrees.md`.
- **Agents**: a provider (an agent command line nit knows: Claude Code,
  Antigravity), a harness (one installed here, with its config
  directory), an agent (a harness and a model). A worker keeps the agent
  and harness it was started with.
- **What an agent is set to is said in nit's words** (2026-12-10):
  `model` and `effort` mean the same for every provider, which turns
  each into its own arguments; left out, they are the harness's own.
  `args` and `env` are for what has no word yet. What an agent may do
  unasked is not one of them: nit has no concept of permissions.
- **Antigravity workers never wait** (2026-12-10): `agy` has no hook
  for a permission prompt, so its workers skip every one
  (`--dangerously-skip-permissions`; its auto mode still stops on what
  it judges unsafe, and nit would not hear of it), their worktree
  trusted and nit's tools allowed for that session only. It has one
  config, the account's: no `config_dir`, so one Antigravity harness.
  Where two daemons share a harness's MCP config (as they must for
  Antigravity), a non-default daemon binds the installed `nit` entry to
  its own paths via `env`; the last daemon to run `nit config agent
  setup` wins, and any other reports the entry as `outdated`
  (2026-12-11).
- **Antigravity runs on the Gemini API, by key, only** (2026-12-10):
  nit says so in each session, over the account's own settings. The key
  is a file its harness names, or the daemon's environment.
- **One daemon, several Linear workspaces** (2026-12-11): a Linear
  profile is a key, a default team and default pickup rules. Two
  daemons on one account were only ever for two keys. Rules defined
  once by name came with it (KRO-348), then repos declared in the
  config (KRO-352) and projects (KRO-349); then the old places for
  these settings were removed outright, with no warning period
  (KRO-350, 2026-12-14, pack `/nit/roadmap/profiles-projects-rules.md`):
  a config still using one is refused, the message writing out what
  replaces it. A Linear key is only a profile's `key_file`: the
  daemon's `LINEAR_API_KEY` is not read (2026-12-14).
- **Projects, apart from repos** (2026-12-11, KRO-349): a project is
  where issues are in Linear (a profile, a team, a Linear project, its
  own rules or its profile's, never merged), and may name the repo they
  are worked in, by the name nit knows it by: never found by searching
  checkouts. Several may share a repo. One with no repo on this machine
  files and changes issues, is never spawned for, and pickup shows it as
  away, not failed. Issue procedures take a `project`; a `repo` still
  works where it has one project. `linear_project` may be left out, for
  the team's every issue (2026-12-14).
- **A profile owns its rules, its repos and its default agent**
  (2026-12-22, KRO-374, pack `/nit/roadmap/agents-over-directories.md`):
  a profile is who works. `[[profiles.<name>.rules]]` are its rules, in
  the order tried; `[profiles.<name>.spawn]` the repos it works in, each
  with its Linear project and, to narrow, some of those rules; `agent`
  what a spawn in them runs when neither it nor the repo names one. A
  repo under `spawn` is read as a project of the repo's name, and a repo
  is one profile's. `[rules]`, `pickup` and `[projects]` are still read,
  for a profile that uses neither `rules` nor `spawn`; they go next
  (KRO-375), and with them a project with no checkout here and several
  projects in one repo.
- **A profile has a standing worker** (2026-12-22, KRO-376): with a
  `home`, one long-lived session in that directory, with `dirs` beside
  it and `prompt_file` as its standing instructions. Its home is a place
  nit knows beside the repos, by the profile's name (a row in `repos`
  with `home_of` set), and its worker a row on the branch `home` there:
  so threads, delivery, steps, the TUI and the CLI reach it as
  `<profile> home` with nothing of their own. It starts at the first
  thing said to it and is resumed from then on; its agent is the
  profile's, and does not change (rotation, later). A home is no
  checkout: no snapshot, diff or PR in it, and nit never removes it,
  whichever worker in it ends. What it may touch is whatever the directories hold: a broad parent
  for now, permissions within it later.
- **Work that belongs to no repo is worked in a profile's home**
  (2026-12-24, KRO-389): a project may say `home = true` in place of a
  `repo` (or an entry of the profile's `spawn` may), and its issues get
  workers as any other's do, by a rule or by hand, except that each sits
  in the home: no branch, worktree or PR, and nothing set up. Any number
  may be there at once, beside the standing worker. Each is one more row
  in `worktrees` under the home's row in `repos`, its `path` the home and
  its name in `branch` (the issue's id, `kro-400`): `path` is not unique,
  so `sessions` needed no key of its own, and threads, delivery and steps
  work as they are. Two questions are kept apart in the code: whether a
  worker is in a home (`Worktree::home_of`: nothing of git's, and its
  directory is never removed), and whether it is the standing one
  (`Worktree::standing_for`: Telegram, schedules and its prompt). Linear
  is reached through the profile. They share files, and are told so:
  nothing isolates one from another. One ends with its issue.
- **A worker follows its Linear issue's status** (2026-12-25, KRO-390,
  pack `/nit/roadmap/closing-workers-from-linear.md`): once a minute nit
  asks each profile's Linear, in one query, where the issues its workers
  are on are, and acts on one that has closed since it last looked
  (`worktrees.issue_state`, first set by the spawn; so a worker started
  on a closed issue is left). It polls: a webhook would need a public
  address. Completed ends the worker once its agent is out of its turn
  and owes no answer; canceled or duplicate ends it at once. A repo's
  worker is never ended over uncommitted work, nor with an open PR, which
  is the PR watch's to end it by (Linear's GitHub integration completes
  an issue as its PR merges, and only the merge deletes the branch): it
  is left, and its person told once in its task thread where nothing else
  will end it. An issue Linear doesn't return is not closed. The other
  way, an agent in a home that resolves its task thread completes its
  issue (`CompleteIssue`), since there is no merge to; one that wants its
  work looked at answers and leaves the thread open. The move is queued
  again each minute until Linear takes it.
- **A worker hears edits to its issue, and comments on it** (2026-12-25,
  KRO-391): the same query brings them, and each is said once in its task
  thread, so it reaches the agent as anything said there does. A comment
  is its Linear author's (`Author::Linear`), never `You`: anyone in the
  workspace can comment. Bots' and integrations' are left out, and so is
  what the agent changes itself; what anyone else changes through nit
  (`nit issue set`) is said. What was there at the start is in the brief,
  which now has the comments. The agent's answers stay in nit: posting
  them to Linear is a decision not made.
- **Telegram is how a standing worker is reached from a phone**
  (2026-12-22, KRO-377, KRO-380): one bot per profile (`telegram =
  { token_file, user }`), held by the daemon, which long-polls
  `getUpdates` so nothing reaches the machine. It is bound to a user id,
  not a chat: only that user's private messages are taken in, as the
  next message in one thread (`source = telegram`) on the standing
  worker; the rest are dropped and logged. What the agent says in that
  thread goes back through the outbox, like a reply to GitHub. The bot
  shows as typing while the worker is at work. Text only. The chat
  holds several threads: nit keeps which thread each message in it is in
  (`telegram_messages`), sends an answer as a reply to what it answers,
  and says a reply to one of the bot's messages in that message's
  thread; a plain message goes on in the main one.
- **A profile's schedules are said to its standing worker** (2026-12-22,
  KRO-379): `[[profiles.<name>.schedules]]`, each a name, a `cron` (five
  fields, read by nit itself, the host's time) and a `prompt` or
  `prompt_file`. There is one kind: when due, nit says the prompt to the
  profile's standing worker, so every run is in its one context. A run
  is a row in `schedule_runs` (profile, schedule, minute), which is what
  makes it happen once; the scheduler looks twice a minute. Each run is
  a thread of its own, from Telegram when the profile has a bot, so the
  answer reaches the phone, else in nit. A minute
  the daemon was down for is skipped. Repo work from a schedule waits on
  the standing worker being able to start workers (KRO-378).
- **A standing worker schedules itself, in the database** (2026-12-22):
  `schedule_new`, `schedule_ls` and `schedule_rm` are procedures, shown
  to agents. A made schedule is a row in `schedules`, said once (`at`,
  or minutes from now; the row is taken out to say it, and one that
  came due while the daemon was down is said late) or by a cron (claimed
  in `schedule_runs`, as the config's are). A standing worker makes and
  removes only its own profile's; you do the same with
  `nit schedule`. The config's schedules stay, and keep their
  names. This is the first of what the account sets to be kept by the
  daemon and not the file: more of the config is expected to follow it.
- **nit ships skills, served as MCP prompts** (2026-12-22): a skill is
  `skills/<name>/SKILL.md` at the repo's root, in the Agent Skills
  format, compiled into the daemon and offered on `/mcp` as
  `prompts/list` and `prompts/get`, which a harness shows as slash
  commands. It is how an agent that works with nit learns to, in a
  session nit started or not, without a file being installed. The
  system prompt stays what a worker must do; a skill is how to do one
  kind of thing well. The account's own skills are not yet: they wait
  on where the account's settings are kept (the database).
- **A worker keeps to its own profile** (2026-12-11, KRO-354): its
  project is its repo's (the one in its issue's team, where the repo
  has several). It files there when it names no project, may name
  another of the same profile, and is refused a project, issue or team
  of another. A guard against mistakes, not a boundary: a worker says
  who it is. Any other caller is as before, and with several profiles
  must name where it files: there is no default profile.
- **Linear, specifically.** No issue-provider layer. Issues and the
  Linear documents they link to are given to agents; nit is not a place
  to write documents. An issue's state is one enum, `IssueState`:
  Linear's fixed state `type` (triage, backlog, unstarted, started,
  completed, canceled). A team's own named states stay inside the
  Linear client, which finds the team's first state of a type when it
  writes one. An opinionated workflow of nit's own, that tells In Review
  from In Progress, is KRO-326.
- **GitHub through the person's own login.** nit holds no token.
- **Feedback is threads**, kept for good: your comments, GitHub review
  threads, the task itself. The agent must answer every thread it is
  given, through nit.
- **Steps are kept whole and for good** (2026-12-14, KRO-358): what a
  worker's agent did (each prompt, tool call, stop), from its hooks,
  and what it said, from its harness's transcript (2026-12-16, KRO-361),
  inputs and outputs as the harness gave them (up to 1 MiB each, a cut
  one marked with its whole size), the secrets the daemon knows (a
  worker's harness key, the Linear keys) taken out first. Found by repo
  and branch, as threads are, after the worktree is gone; no cap on how
  many. The record of how the work was done: what is built on it
  (reading it back, training) waits. `PreToolUse` is tried, so a call
  is seen as it starts; the daemon logs each report's time, and if it
  costs too much, steps start at `PostToolUse` instead. Design: pack
  `/nit/roadmap/live-activity.md`.
- **A subagent's work is not its worker's turn** (2026-12-26, KRO-401):
  Claude Code runs a subagent's hooks in the same session, saying whose
  they are (`agent_id`), and a background one works on after the agent
  has stopped. The worker is then `idle`, and a message is typed in at
  once. A subagent's permission prompt still makes it `waiting`
  (`PermissionRequest`, which says whose it is, where the notification
  doesn't), until that subagent goes on or ends. Its steps are kept, as
  before; that background work is running is not said apart from them.
- **A Claude Code session's transcript is read, and kept** (2026-12-16,
  KRO-361): its hooks say where it is (`transcript_path`); on each
  report the daemon reads it from where it stopped, keeping what the
  agent said as `said` steps, whole, and what each model message cost in
  tokens (`token_usage`, for a later cost column). Tool steps are the
  hooks' (the transcript's format is undocumented), but a call whose
  hooks were lost is filled from it. A line that can't be read is
  skipped and logged. When the session ends (it exits, its worktree is
  removed, or a new session takes its place) the file is copied to
  `transcripts/<worker>/<session>.jsonl` in nit's data directory and
  kept for good.
- **Everything the user sets is under `nit config`**: `config.toml`
  (harnesses, agents, repos (which checkouts this machine has, by
  origin and path, 2026-12-11; the only place a repo is set,
  2026-12-14), Linear profiles, projects and pickup rules) and the
  system prompt. Nothing is read from a repo (no `nit.toml`,
  2026-11-30). Secrets are not config: a Linear key is a file a profile
  names; GitHub's is `gh`'s.
- **Migrations are append-only from the first release** (2026-12-10,
  replacing one initial migration edited in place, 2026-11-30): a host's
  database has applied every migration its release has, so a released
  migration is never changed, and a schema change is a new migration.
  `make check` refuses an edit to one (`bin/check-migrations`).
- **Released as binaries from GitHub** (2026-12-10). Commits are
  conventional (`feat:`, `fix:`, `feat!:`); a release PR bumps the
  version from them and writes CHANGELOG.md, and merging it tags, tests,
  builds and publishes, for Linux x86_64 and macOS arm64. `install.sh`
  installs or pins a release and restarts a background daemon onto it.
- **A web app, local, beside the TUI** (decided 2026-12-10, replacing
  "no web client"): a Yew app (`crates/nit-web`, as zim's and jig's
  are) built into the daemon and served on its socket, over the same
  procedures. A browser reaches it through `nit web`: a loopback port,
  relayed to the socket for whoever holds the token it prints, opened
  where you are (`$BROWSER`, `rex open`, which forwards a loopback link
  to the Rex client), or through a tunnel to its port on the tailnet
  (`nit web --url`, 2026-12-10: answered at that address too, with a
  warning; any other name is refused, and told why). The daemon itself
  still listens on its socket only, and answers a browser only from its
  own pages on loopback.
- **No accounts, no document or skills store.** Context and skills live
  in repos; plans live in Linear.

Deferred, not dropped: several machines each picking up work, and one
view across them. Every command being a procedure over HTTP is what
keeps that open.

## Built

**The daemon and CLI.** One binary; the daemon on a unix socket,
started on demand (`nit daemon status | restart | stop`, `nit serve`);
background jobs on Apalis in the daemon's SQLite (a worktree's setup,
deliveries, moving an issue, pickup, PR watching, mirroring, pruning the
queue), finished by the next daemon if one stops mid-job. A job worker
that ends is started again; one that can't be kept running stops the
daemon with an error (2026-12-26). A client
refuses a daemon serving another `API_VERSION`.

**Repos and worktrees.** Repos registered by name: declared in the
config by `origin` and `path` (2026-12-11), which the daemon reconciles
when it starts and when the config changes (registered if the path is a
checkout of that origin, cloned there if nothing is, refused and left
alone if something else is; forgotten when the entry goes, deleting
nothing, unless it has worktrees). The config is the one place a repo
is set: `nit repo add` and `nit repo rm` are gone, and a spawn in a
checkout the config doesn't declare is refused (KRO-350, 2026-12-14);
worktrees under `.nit/` in the repo, made from an existing, remote or
new branch; each repo's `base`, `copy`, `on_create` and `agent` in its
section of the config; a failed setup kept with its output. Snapshots
of a worktree (uncommitted work included) as commits under `refs/nit/`,
kept until `nit repo prune`.

**Workers.** `nit spawn` on a branch or a Linear issue; the agent
chosen by the spawn, the repo, else the default, its harness checked
installed, new enough and with nit's hooks current; the session in Rex
or tmux; hooks reporting working, idle and waiting on you, and each
step (`worker_steps` reads them; a card shows the latest, `Bash make
check · 40s`, in place of a bare "working"), and for Claude Code what
the agent said, from its transcript, which is kept when the session
ends; a worker
resumed in its own session (`--resume`) when anything is said to it
after it exited. Its MCP bridge says which worker it is, and an agent
answers only its own worker's threads. A worktree made outside nit
attached where it is (`nit worker attach <path> [--session <id> |
--new]`, `nit worktree attach <path>`), its setup not run, resuming the
Claude Code session given, else the newest had there, looked for in the
harness's config dir, else the person's own and copied from there
(never moved); refused while the harness's program runs there
(KRO-362).

**Threads.** A thread is one concern: the task (opened at spawn,
nudges go in it), the worker, a file, lines of a snapshot, or a GitHub
review thread. Each message keeps a snapshot, so what changed by each
is shown. Delivered at the agent's stop, typed when it is idle, or by
resuming it; the agent must answer (`thread_say`, `thread_close`), held
at its stop three times, then handed back to you as answered, nit saying
so (escalated was dropped, 2026-12-04: back with you is one state; the
history says nit did it).
Reviews hold comments until sent. You and the agent use the same
procedures; who calls decides who said it. Every change of a thread's
state is an event (who, from what, to what, when, with which message),
recorded in the same transaction as the state it sets: a thread's
history, which its state reduces to (decided 2026-12-04).

**Linear.** A key per workspace: Linear profiles (2026-12-11, KRO-347),
each a key file, a default team and default rules, a project in one
(`profile`) and `me` its key's owner; projects (KRO-349) where issues
are, each optionally worked in a repo; a call naming only an issue finds the profile by its
team, refused where two have that team key until one is named
(`--profile`). A key is only ever a profile's `key_file`: no
`linear_key_file`, no unnamed profile, and the daemon's `LINEAR_API_KEY`
is not read (KRO-350, 2026-12-14). Issues
with their documents; a spawn on an issue takes Linear's branch name and
gives the agent the issue and its documents; any spawn on an issue moves
it to In Progress (Linear's GitHub integration moves it on from there;
for a worker in a home, its agent resolving its task does). An issue that
is closed ends its worker (KRO-390); one changed or commented on is said
to its agent (KRO-391).
Pickup: rules defined once by name in the config (`[rules.<name>]`),
each project (or its profile) listing the ones it uses in the order they are tried
(rules written in place, and named by number, are gone: KRO-350),
eligibility fixed at unstarted and unblocked, the first matching rule
wins, `max_workers`, board order; `nit issue pickup` shows what the
rules would do.

**GitHub** (2026-12-01). A worker's PR mode: `ready` (the default:
opened ready for review, heard while open) or `draft` (opened as a
draft, heard only while one), from its spawn (`--draft`) or pickup rule
(`draft = true`). The agent opens the PR with `gh`; nit finds it by
branch, once a minute. Unresolved review threads become threads from the
reviewer's login, and the agent's answers are posted back (replies,
resolving the conversation), each once and in order through an outbox,
marked as the agent's (decided 2026-12-04, after a race posted replies
twice). Only reviews reach the agent: comments in the PR's
conversation stay between people (decided 2026-12-04). A failing check (with its job log's tail)
or a conflict is said in the task thread, once per head commit. A
merged PR ends its worker: session, worktree (uncommitted work and all)
and local branch; its threads stay. (Decided 2026-12-03.)

**The TUI** (`nit`). One repo at a time (the one it is run in, else the
last), opening on its workers, a card each with what it is doing, its
PR and its last commit (`space w` from anywhere); for a worker, its
threads (labelled held,
queued, given, on it, answered, …; what the agent is on summed up), a
thread as its messages with what changed by each; a worker's threads, steps
and changes as tabs (`tab`), changes a list or tree of files (`t`),
each file's diff opened on its own; `c` writes a new thread or the next
message by where you are, quoting the lines selected; `S` starts new
work, a task or any open issue (◆ marks what pickup would take); `o`
opens a session; `P` opens the worker's PR in the browser of whoever
is at the terminal, which need not be nit's host: `$BROWSER` first (a
Rex terminal sets it to `rex-open`), then `rex open` in a Rex block,
then the desktop's opener; with none of those, or one that fails, its
link goes on your clipboard through the terminal (OSC 52); `D`, twice, on
the workers ends the one under the cursor (session and worktree,
uncommitted work and all; its branch and threads stay), as a merged PR
would. It remembers its repo and the worker in each.

**The web app** (`nit web`, 2026-12-10, first cut). Every worker by
repo, with what it is doing, its PR, its last commit and what is back
with you; a worker's threads by whose move it is; a thread as a
conversation (Markdown, with any HTML in it shown as text), answered or
reopened from a box, and a new thread on a worker.

**A worker's timeline** (2026-12-22, KRO-360). What its agent did and
what was said, as one conversation: a turn, from a prompt to the stop,
is a group; a tool call is one line in it (`✓ Bash make check`), what is
under way last with how long it has run; what the agent said is there
too (whole in the web app, its first line elsewhere); threads' messages
fall in by when they were said. On the worker's page in the web app, beside its
threads, and as the TUI's `steps` tab; `nit worker watch <repo>
<branch>` prints steps and state as they come (one JSON object a line
under `--json`) until the worktree is removed. The newest 500 steps are
read, without inputs and outputs, and those before them on asking
(`worker_steps`: `brief`, `before`). What the three work out alike is in
`nit-view`.

**The stream of changes** (`GET /events`, 2026-12-14, KRO-357). The
daemon says what changed, by id, as Server-Sent Events on its socket: a
worker (its state, phase, activity, PR, reviews) or a thread (its state,
a message, read or not), once it is committed; `lagged` first on each
connection and whenever a listener falls behind, which reads everything
again. A route, not a procedure: clients read what changed with the
procedures they already call. The channel travels with the database
handle, so every model says what it wrote as it reads itself back.
Running sessions are looked at every 5s with one multiplexer listing
(and on each `worktree_ls` and `inbox`), so an exit is heard with
nobody asking. The web app and the TUI read on a change in place of
polling, and every 30s only while the stream is down; `nit web`'s relay
passes the stream through as it is written. A `step` event (KRO-360)
carries the step itself, without its input and output, so following an
agent takes no read per tool call.

**Tests.** `make check`: unit tests, the server through its real router
and jobs against stand-in Linear and GitHub, and the semantics suite (a
real daemon, real tmux, the real hooks and MCP bridge, a mock agent in
place of Claude). **nit-playground** (private) is where it runs for
real: real Claude, a real GitHub remote, a Linear project.

## Next

### 1. Running it on target hosts

Released binaries (`install.sh`), on the machines that will run work,
as the user who runs it; `make install` for a build of a checkout. Fast
iteration first: no root, no service.

- **Prove the real paths**, in the playground then on a host: Linear
  pickup end to end; a GitHub review thread in and the answer out; a
  failing Actions job's log; resuming an exited worker; Claude's
  first-run questions on a fresh config.
- **Staying up**: a systemd *user* unit (`systemctl --user`, with
  `loginctl enable-linger` for the user) when a host must survive logout
  or reboot, with `Restart=on-failure`: the daemon exits with an error
  when it can't keep its job workers running. No root. Laid down by Ansible, or by a `nit daemon
  install`: not decided.
- **What a host needs**: `gh auth login`, Claude logged in (or an API
  key), `nit config agent setup`, the Linear key file. Worth a `nit
  doctor` that checks all of it.

### The web app, next

In order: a worker's changes as structured diffs from a
procedure, with threads placed on their lines (the TUI parses raw
diffs itself today, which the app would have to repeat); reviews (start,
comment on lines, send); new work (a task, an issue, or a worktree
attached, as `S`: `worktree_strays` lists what can be attached);
editing the config and the prompt (`config_get`/`config_set`); on the
tailnet, `nit web --url` takes whoever has the token: answering only
for your Tailscale login (`Tailscale-User-Login`, once it is verified
that Serve drops one a client sends) would make the token a second
lock, not the only one. Where a
thread's status is worked out (`Doing`, `Group`) is in both clients
today: `nit-view`, the crate they share, would hold it.

### Proposed, not decided (2026-12-14)

Two designs in pack, filed as backlog with no pickup rule until they
are agreed:

- **Seeing an agent work, live** (`/nit/roadmap/live-activity.md`):
  the stream of changes above (KRO-357); each tool call recorded as a
  step from the agent's hooks, `PreToolUse` included (KRO-358); a
  worker's timeline of steps and threads, and `nit worker watch`
  (KRO-360, built); "say now", a message typed into a session mid-turn,
  apart and after KRO-353, since typing is blind until nit knows the
  agent took it (KRO-381, 2026-12-22); what a Claude agent says, read from its transcript, and
  the transcript kept (KRO-361). Decided (2026-12-14): steps are kept
  in nit's store whole (tool inputs and outputs) and for good,
  outliving the worktree as threads do; what is built on that record
  (reading it back, training) waits, the focus being the experience of
  working in nit.
- **Attaching a worktree and its conversation**
  (`/nit/roadmap/attaching-worktrees.md`): `nit worker attach <path>`
  makes a worktree made outside nit a worker in place, resuming its
  Claude session (KRO-359), found and copied from another config dir
  (KRO-362); attaching from the TUI and web (KRO-363). It would change
  "nit tracks the worktrees it made" to "made or was given". Decided
  (2026-12-14): an attached worker ends as any other, when its PR
  merges; the main checkout is never attached, and a conversation had
  there comes in through a new worktree (KRO-366).

### 2. Stacks (to try in the playground; not decided)

The want: break an issue into dependent steps and launch a stack of
dependent PRs, at least for the first round of building and splitting
up what depends on what.

What nit already has toward it: a spawn can fork from any branch
(`--base`) and name a parent worker (`parent`), whose branch it
reports to; threads and delivery work per worker; PR modes.

**Prior art.** Graphite (`gt`), ghstack, spr, git-town, Sapling and
Aviator all model a stack as an ordered chain of branches, each PR
based on the one below, merged bottom-up with the PRs above retargeted
(and rebased, after a squash). They differ in where the stack is kept
(local metadata, commit trailers, a service) and in who restacks (the
tool, on every change). None decides how work is split: a person does.

**Where the stack comes from**, three shapes:

- **From Linear's structure.** A parent issue is the stack; its
  sub-issues, in the order their blocking relations give, are the
  layers. Each layer is a worker forked from the layer below's branch,
  its PR based on it. Deterministic, visible in Linear, no planning
  agent; but someone (you, or an agent) must have split the issue first.
  jig read "blocked by" as *wait until it merges*; here it reads as
  *start on top of its branch now*.
- **A coordinating agent.** One worker gets the parent issue, plans the
  layers, writes them into Linear as sub-issues (through Linear's MCP),
  and spawns a child worker per layer through nit's MCP. Children report
  to it: their PRs, failing checks and finishing reach its session as
  threads, and it answers or redirects. Flexible, and the split is an
  agent's judgement; needs spawn and child-thread tools over MCP, scoped
  to its own children.
- **One agent, split at the end.** One worker builds the whole thing in
  one worktree, then splits its commits into stacked branches (as `gt
  split` does) and opens the PRs. A coherent design and no
  coordination; serial, and one session's context for everything.

**Integration branch or not.** Either the parent issue's branch is an
integration branch (layers merge into it; one PR from it to main), or
the layers merge into main in order. The first keeps main untouched
until the whole lands; the second ships as it goes.

**Mechanics any shape needs**: restacking when a lower layer changes
(`git rebase --update-refs`, done by nit where it applies cleanly, the
layer's agent told where it doesn't); merging bottom-up and retargeting;
a comment on one layer whose fix belongs in a lower one (the
coordinator's to route, else the layer that introduced the code).

**A first cut that commits to little**: `nit stack KRO-10` reads the
parent's sub-issues in blocking order and spawns a worker per layer,
each forked from the one below, its PR based on it, all in draft mode.
No coordinator, no restacking: done by hand, or by the layer's agent,
at first. A coordinator can be added after, as the parent of the same
workers.

To decide, with a clear head: which shape; whether the parent issue is
an integration branch; whether a coordinator is a worker like any other
(a parent with tools) or something nit runs.

### 3. After that

- **A review's summary** (found testing, 2026-12-04): the text a
  reviewer writes when submitting a review is not a line comment, and
  nit does not read it yet. Whether it becomes a thread is to decide.
- **GitHub, second cut**: webhooks once a host is reachable from
  GitHub; a PR closed without merging. (Threads are anchored to their
  lines in the PR's head since 2026-12-04.)
- **Writing issues, the rest** (decided 2026-12-04). Filing is built:
  `issue_new` (agents over MCP, `nit issue new`, the TUI's new work),
  for a pickup rule or none, with an assignee, labels and a priority of
  its own (2026-12-11: so a daemon with no rules can file for rules
  that run elsewhere). Changing one is built (2026-12-11): `issue_set`
  (agents over MCP, `nit issue set`) sets its state, title,
  description, assignee and priority, and adds and takes off labels, in
  one `issueUpdate`. What blocks an issue is written too (2026-12-11):
  `blocked_by` on `issue_new`, `blocked_by` and `unblocked_by` on
  `issue_set`, as Linear relations, so pickup keeps to the order issues
  were filed in. Still to do:
  - **Keys:** a read-only Linear key is refused outright (at connect,
    not at first write): nit writes progress back to Linear.
  - **Held from pickup:** one switch, in nit's data model, that keeps an
    issue from ever being spawned by pickup whatever its labels, so one
    can be stopped quickly; shown in the issue list, toggled with a key.
- **Agents reviewing each other's work** (wanted, 2026-12-04; for
  another day). Agents, in different worktrees or the same one, leave
  comments and reviews on each other's work, for coordination and for
  the record, as a person does: threads on a worker, its files or its
  lines, held in a review and sent together, answered by the worker's
  agent like anyone's. Today an agent writes only in its own worker's
  threads (MCP), and reviews are the TUI's alone. Needs: agents allowed
  to comment on a worker other than their own; an author that says
  which agent (and worker) wrote it, beyond `agent`; review procedures
  over MCP; and, for agents sharing a worktree, telling them apart.
  Possible shapes: a reviewer agent pointed at a worker; a worker's
  agent asking for review of its own changes; a review step nit runs
  when a worker stops.
- **Learning from conversations**: threads are kept for good so that
  what was corrected, and how, can be read back: the same correction
  across workers, a proposed edit to a repo's agent docs that a person
  accepts. Agents propose; a person decides.
- **Other harnesses**: Claude Code and Antigravity are the providers;
  another means its hooks, its session flags and its MCP config, as
  methods on `Provider`.
- **Notifications** beyond the TUI's inbox.

## From the review of 2026-12-04

Three read-only reviews (the daemon; the TUI; core, API and CLI) before
running nit as a daemon for real. Fixed then: the outbox's retries, a
spawn that is refused or half done, merged workers stranded, write
transactions, multiplexer timeouts, snapshot indexes and trimmed git
output, the system prompt's PR line, config validation, the daemon's
lock and foreground daemons, the build in the version, `mux` in the
config, and in the TUI the cursor, an open thread, where a reply leaves
you, stale reads, and its copy. Left, in the order I would take them:

**Correctness, still open**

- **A corrupt or outdated `sessions.run` silently replaces a worker**
  (`Worktree::run()` swallows a parse failure): store it as typed JSON
  that fails where it is read, with `AgentName`/`HarnessName` in it.
- **Writes that must agree are not in one transaction**: a PR report
  recorded as said before its message is written; `Worktree::started`
  updating `sessions` then `worktrees`; `addressed_by` set after the
  agent's message has committed.
- **Threads claimed for a resume stay `delivered` when the resume
  fails**: undeliver them where `start_agent` fails.
- **Linear and GitHub lists stop at 100** without paging or saying so.
- **The TUI waits on the daemon in the UI thread** for the issue board
  (Linear), `f` (GitHub), a conversation's diffs and following threads'
  lines; and `App.reviews` is a cache filled only when the changes tab
  opens. Both belong on the feed's thread.
- **Hooks call `nit` by bare name and fail silently**: nothing checks
  that the `nit` on a worker's PATH is this one.
- **`on_create` has no timeout.**

**Structure, worth doing before more screens and procedures**

- **`Worker::spawn` as a model operation.** Spawning is a 140-line
  procedure body that pickup calls through the server layer; `picked_up`
  is then set in a second write that can be lost.
- **Typed errors in jobs and subjects** (`WatchError`, `PickupError`,
  `StartError`): they are `String` at the first hop, which is why a
  transient failure could not be told from a permanent one.
- **One `Task` trait with a generic `register`**: seven jobs carry the
  same registration; a new one copies it and touches four places.
- **One GraphQL client** under the GitHub and Linear ones, and one
  `reqwest::Client` kept on the state.
- **Thread lists that don't grow with history**: `thread_ls` runs two or
  three queries per thread, for every thread, each second.
- **The TUI's `app/mod.rs` (1500 lines) split by responsibility**; pages
  as types with their own operations, so a new page is one variant, not
  nine `match` blocks; keys as one table that the help and the hints are
  built from; the wizard's steps in one place.
- **Wire enums by one macro** (each hand-rolls `as_str`/`Display`/
  `FromStr`), and the strings still on the wire as enums: PR state,
  hooks' `current | outdated | missing`, the multiplexer, a rule's
  assignee.
- **Smaller**: the two `edit` commands are one file twice; command
  groups repeat a forwarding `Op`; procedures repeat `input_schema`.

## Known limits

- **Threads should be containers** (tech debt, 2026-12-04). Internally
  everything said is a message; "reply" is the TUI's word only. The
  direction: a thread holds messages and little else, its anchor (path,
  lines, snapshot, quote) is its first message's rather than a copy on
  the thread, and its state comes from its messages (state changes as
  tombstone-like messages in `messages`) rather than a `state` column
  kept beside a separate `thread_events` table. Also: a message quoting
  lines doesn't record which snapshot they are of (its `snapshot` is
  when it was said), so a quote's lines can't be placed later.
- **Who said it, on GitHub** (reviewed 2026-12-04, fine for now). Every
  GitHub commenter is `github` with their login: nit tells no human from
  a bot, and your own login is not `you`. nit's replies go up under your
  token, told apart only by their signature; an agent that comments with
  `gh` itself, not through nit, is read back in as you.
- **The socket is the boundary, not the MCP tools.** A worker's shell
  can reach the daemon (`NIT_SOCKET`): its agent can run `nit` itself,
  as you, and do anything you can. The own-threads-only rule (to list and
  to answer) holds for its MCP tools, not for that. Per-worker credentials would close it.
- **An agent stuck before its hooks load looks like one that is
  running.** Claude Code's trust prompt in a new worktree comes before
  any hook, so that worker reads `running` with no activity.
- **A daemon started on demand has its starting shell's environment**:
  its `PATH` and `CLAUDE_CONFIG_DIR`.
- **Only the hook events chosen**: Claude Code's `UserPromptSubmit`,
  `PreToolUse`, `PostToolUse`, `PostToolUseFailure`, `Stop`,
  `SubagentStop`, `PermissionRequest`, `Notification` for a permission
  prompt, and `PreCompact`; Antigravity's `SessionStart` (told the system prompt, having no
  argument for it), `PreInvocation` and `Stop`. Antigravity gives a
  session its id itself: its hooks say it, and until one has, the worker
  is started again, not resumed.
- **No steps for Antigravity yet**: what its tool hooks are given is to
  be found out against `agy` first, and what it says needs its
  conversation found. **What an agent says arrives with its next hook**:
  the transcript is read when a hook reports, not followed, so text
  written after the last hook of a turn waits for the next one (or the
  session's end). **A tool call whose hooks were lost is filled from the
  transcript**, its result as the transcript has it rather than the
  hook's; `nit hook` gives up on a tool's report after two seconds, so a
  slow daemon never holds a tool.
- **Antigravity, as far as it was run** (`agy` 1.5.27, Hydrogen on the
  account's login, tmux): a spawn, the system prompt, the stop hold and
  a resume. Not yet by key, nor with nit's MCP server in the account's
  own config, so no thread answered through it; and an agent's own
  `--settings` in `args` is dropped, since `agy` takes only the last and
  nit's comes after.
- **Untested for real**: Linear pickup end to end, the GitHub loop,
  real Actions logs (see Next, 1).

## Not doing

- Accounts; a shared server; a web client for other people or other
  machines' nits.
- Carrying a terminal through nit: you attach to a worker's session in
  its multiplexer.
- Being an issue tracker or a document store.
- Identifying repos by their remote URL: two clones are two repos.
- A peer mesh between machines, or assigning tickets to machines.

## Lessons carried over from jig

- Worktree setup has phases (create, copy, run the hook, start the
  agent); each can fail, and the failure is recorded and shown with its
  output, and what was made is kept to look at.
- A ticket runs once: two things deciding to spawn it at the same moment
  must not both win (the database decides, not a check made first).
- State read once at startup goes stale: read the config when it is
  needed.
- An agent waiting on a prompt looks like one thinking: "needs you" is
  detected from hooks, never assumed, and hooks are the signal, not
  scraping a terminal.
- Tests that start real processes need their own config, data, sockets
  and multiplexer server, or they collide with each other and with the
  developer's own.
- Nothing is re-sent on a timer: a failing check is said once for the
  commit it failed on, and an answer is required, not a repeat.
