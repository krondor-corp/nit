# nit

Picks up issues, spawns coding agents on them in git worktrees, and
tracks them. `nit` is an interim name.

**Where this is going is in [ROADMAP.md](ROADMAP.md).** What exists
today: one binary with a daemon behind it; repos, the worktrees nit
makes in them, and agents in those (workers, each in a Rex or tmux
session); threads on their work, from you and from their PRs' reviews;
Linear issues picked up by rule, and filed; a terminal UI over all of
it.

## Install

The latest release (Linux x86_64, macOS arm64), as the account that will run it:

```bash
curl -fsSL https://raw.githubusercontent.com/krondor-corp/nit/main/install.sh | bash
nit --version     # 0.1.0 (the commit it was built from)
```

It replaces the `nit` on your `PATH` where it is (else installs to
`~/.local/bin`), and restarts a daemon running in the background onto
it. `NIT_VERSION=v0.1.0` installs that release, which is also how to go
back to one. From a checkout, `make install` builds and installs it into
`~/.cargo/bin`.

It needs, on the `PATH` of whatever starts the daemon:

- `git`;
- `gh`, signed in (`gh auth login`), or `GH_TOKEN` set for the daemon:
  how PRs are read and answered;
- Claude Code (`claude`), 2.0.0 or later, or Antigravity (`agy`), 1.5.27
  or later;
- `rex` or `tmux`: where workers' sessions run. rex unless `mux =
  "tmux"` is in the config (or `NIT_MUX=tmux` is set for the daemon).

Then, once:

```bash
nit config edit                 # agents, `mux`, repos, Linear profiles, projects and pickup rules
nit config agent setup          # nit's hooks and MCP server, into Claude Code's config
nit                             # the terminal UI
```

Linear is optional: with no profile, everything but issues works. A
profile is a Linear workspace, and its key is a file the config names
(see Linear).

### Where things live

| What | Where |
|---|---|
| Config: `config.toml`, `prompt.md` | `$NIT_CONFIG_DIR`, else `$XDG_CONFIG_HOME/nit`, else `~/.config/nit` |
| Data: the database, `daemon.log`, `daemon.lock`, workers' files | `$NIT_DATA_DIR`, else `$XDG_DATA_HOME/nit`, else `~/.local/share/nit` |
| The daemon's socket | `$NIT_SOCKET`, else `nit.sock` in the data directory |
| Worktrees | `.nit/<branch>` in each repo |

A shell and the daemon must agree on these: a command run where they
differ finds no daemon on its socket, and starts another on its own
data. `nit daemon status` says which socket it asked.

There are no upgrades between versions yet: a daemon that finds a
database made by another version says so, and how to move it aside.

## How it runs

One nit serves one OS user. It is installed and run inside that
user and is not shared: a bot is another user with its own nit.

There is one binary, `nit`, and a daemon behind it that does the work.
You don't have to start the daemon: the first command that needs it
does, in the background, and it keeps running. Or run it yourself, in
a terminal you keep (a tmux or Rex session), where you see what it
says:

```bash
nit serve              # the daemon, in the foreground: ctrl-c stops it
nit daemon status      # running or not: its version, foreground or background, socket, data
nit daemon restart     # after upgrading nit: a running daemon is the old binary
nit daemon stop        # workers' sessions carry on
```

Only one daemon runs on a data directory: it holds `daemon.lock` there
for as long as it runs, and a second one says who has it. A daemon in
the foreground is restarted where it runs, not by `nit daemon restart`:
one started from another shell would have that shell's environment.
With `NIT_NO_AUTOSTART=1` set, commands never start one themselves.

Commands reach the daemon over a unix socket only this user can
open. That is the only way in: there is no port, no key, no token and
no login.
Every command is a call to the daemon; nothing reads or writes nit's
state itself.

A daemon started in the background has the environment of the shell
that first needed it: its `PATH`, its groups, its `CLAUDE_CONFIG_DIR`.
Installing it as a service, for a machine that must come back after a
reboot, is not built yet.

## Worktrees

nit tracks the worktrees it makes, and those it is given (`nit wt
attach <path>`). In any git repository:

```bash
nit wt create feat/login          # a new branch, in .nit/feat/login
nit wt create theirs              # or one that's on the remote: tracked
nit wt ls                         # every worktree nit tracks, in every repo
cd "$(nit wt path feat/login)"
nit wt rm feat/login              # the branch is kept
```

The repo is the one the current directory is in (`--repo` names another);
the first worktree made in a repository registers it, under its
directory's name. A new branch forks from `--base`, else the repo's
`base` in the config, else the remote's default branch, else the main
checkout's. Setup runs in the
daemon and `create` waits for it. A worktree made by hand with git is
not nit's: it is not listed and never removed.

## What you set

Everything configurable is under one command:

```bash
nit config show | edit                    # the config file: harnesses, agents, repos' pickup rules
nit config agent ls | setup | status      # what the daemon finds installed, and nit's hooks in it
nit config prompt show | edit | reset   # what every worker's agent is told first
```

## Spawning work

What a worker runs is an **agent**: a **harness** and a model. A harness
is an agent command line installed on this machine (a provider nit
knows: Claude Code or Antigravity) and a pointer to its config. Both are listed
in `config.toml`, in the user's nit config directory:

```toml
default = "opus"                 # the agent a spawn gets if it names none

[harnesses.claude]
provider = "claude-code"

[harnesses.work]
provider = "claude-code"
config_dir = "~/.claude-work"    # the user's own, if left out

[agents.opus]
harness = "work"
model = "opus"                   # the harness's own, if left out
args = ["--verbose"]             # added to every start
effort = "high"                  # low | medium | high | xhigh | max
env = { FOO = "bar" }            # set for the session

[harnesses.agy]
provider = "antigravity"         # Google's `agy`; it has no config_dir
key_file = "~/.config/nit/gemini-key"   # its Gemini API key; keep it 0600

[agents.neon]
harness = "agy"
model = "gemini-4-neon-high"     # `agy models` lists them
```

With no file there is one harness and one agent, both `claude`.

`effort` is nit's word, the same for every harness, and each is told it
in its own arguments; left out, it is the harness's own.

An Antigravity worker is never asked anything: `agy` has no way to say
it is waiting on you, so nit starts it with every permission prompt
skipped (`--dangerously-skip-permissions`).

Antigravity runs on the Gemini API, by key, whatever its own settings
say: the key is in the harness's `key_file`, else `GEMINI_API_KEY` in the
daemon's environment, and is read at each start. It needs nit's MCP
server installed (`nit config agent setup`), having no way to be given
it for one session, and `--settings` in its agent's `args` is not used:
nit passes its own, and `agy` takes the last.

```bash
nit config edit            # config.toml in $EDITOR; a mistake is refused, not saved
nit config agent ls               # each harness's version and hooks, and the agents
nit config agent setup            # adds nit's hooks to every harness's settings
nit config agent status           # current | outdated | missing, per settings file
```

The hooks are how a worker reports what it is doing; they do nothing in
a session nit didn't start. No worker starts or resumes without them: a
spawn in a harness whose hooks are missing or outdated is refused,
saying to run `nit config agent setup`. The file is read at each spawn, so an edit
needs no restart. A worker runs the agent its spawn names (`--agent`),
else the repo's (`agent` in its section of the config), else the default; a harness that isn't
installed, or is older than nit can work with, fails the spawn saying
so. The file and each harness's settings are the daemon's to read and
write; these commands ask it to.

```bash
nit repo ls                        # the checkouts the config declares, and how each stands
nit repo prune app --dry-run       # snapshots of removed workers (their threads' diffs): what would go
nit spawn app fix/login "the login form loses its error on resubmit"
nit spawn app fix/slow "the list page is slow" --agent sonnet
nit spawn app fix/ux "first pass at the form" --draft   # its PR opens as a draft
nit worker ls                      # starting, running (working | idle | waiting on you), failed, exited
nit worker send app fix/login "also cover the empty-password case"   # said in its task thread
nit worker watch app fix/login     # what its agent does, a line each as it does it
nit worker rm app fix/login        # ends the session, removes the worktree, keeps the branch
nit worker attach ../app-wip      # a worktree made by hand, and the newest Claude session in it
```

A spawn starts the agent in the worktree nit tracks for the branch,
making one first if there is none. A worktree has one worker, which
lasts until you remove it: if its agent exits, the next spawn on the
branch (or a comment for it) resumes the same session, so the agent
keeps what it knew. A worker keeps the agent and harness it was started
with; changing them in the config changes the workers you start after.
In Rex each repo is a session, `nit-<repo>`, and each
worker a window in it named for its branch; with `NIT_MUX=tmux` each
worker is a session, `nit-<repo>-<branch>`. Attach to one with the
multiplexer itself. A setup that fails is recorded on the worker with
what was said, and what it made is kept.

Work started outside nit can be given to it. `nit worker attach <path>`
takes a worktree made some other way (`git worktree add`, say) of a
repo the config declares, where it is, and resumes the Claude Code session
had there: `--session <id>`, else the newest, said with when it was last
written and what was first said in it, so a wrong guess is seen. It is
looked for in the config dir of the agent's harness, else your own, and
one found in your own is copied into the harness's (yours is left as it
was). `--new` starts a new one instead. It is refused while the
harness's program (`claude`) still runs in the worktree: stop it first.
Its setup is not run.
Its issue is `--issue`, else the one its branch names; its task thread
opens with `--say`, else with nit telling the agent it is a nit worker
now. It ends as any worker: when its PR merges, its session, the
worktree and its local branch go; or when its issue is closed. The main
checkout, a detached HEAD and a branch nit already tracks are refused. `nit worktree attach
<path>` takes one with no agent.

A repo is a checkout on this machine, and is set in the config and
nowhere else: its section (`nit config edit`). Where its issues are in
Linear is a project's (see Linear). Nothing is read from the repo
itself:

```toml
[repos.app]
origin = "acme/app"        # the repo on its host: `owner/name` on GitHub, or a URL
path = "~/code/app"        # where its checkout is on this machine, in full
base = "origin/main"       # what new branches fork from
copy = [".env"]            # untracked files to copy into a new worktree
on_create = "npm install"  # run in a new worktree, after the copy
agent = "opus"             # which agent works on this repo
```

With `origin` and `path`, the config declares the repo, and the daemon
sees to it when it starts and whenever the config changes: a checkout of
that origin at the path is registered; where nothing is, the repo is
cloned there (with `gh` for GitHub) and registered; anything else there
is refused and left alone. `nit repo ls` shows how each stands. Taking
the entry out makes nit forget the repo, deleting nothing, though not
while it tracks worktrees in it. Work is spawned only in a repo the
config declares.

## The web app

```bash
nit web               # prints a link, and opens it where you are
nit web --no-open     # only prints it
nit web --port 4180 --url https://box.tail1.ts.net:8443   # through a tunnel
```

Your workers by repo, each worker's threads and, beside them, its
timeline (what its agent did and what was said, live), and each thread
as a conversation to answer in, in a browser. `nit web` listens on a loopback
port until stopped, and passes to the daemon only what carries the
token in the link it prints. The link opens with `$BROWSER`, else `rex
open` in a Rex block, else the desktop's opener: in a Rex terminal on
another machine, Rex forwards the port to the machine you are at.

It answers loopback names only, and tells anything else so. To reach it
through a tunnel on your tailnet, point one at the port and give `nit
web` its address:

```bash
tailscale serve --bg --https=8443 http://127.0.0.1:4180
nit web --port 4180 --url https://box.tail1.ts.net:8443
```

It warns that it is serving beyond loopback: the token in the link is
then all that stands between your tailnet and this account's nit.

## Reviewing work

`nit` alone opens the terminal UI, on one repo: the one you run it in,
else the last one you were on. `p` picks another (type to narrow it);
the top line counts what waits in the others.

It opens on the repo's **workers**, one card each: its branch and
issue, whether it is working, idle, waiting on you or exited, what its
agent is on and what waits, its PR, and the last commit its branch
added. `enter` goes into one; `esc` comes back up, and `space w` comes
back from anywhere.

For the worker you are on, you see its threads in three groups, the
newest first in each: **ready** (back with you: answered),
**working** (with the agent: **on it**, read and unanswered while it
works; **given**, not read yet; **queued**, given at its next stop, or
at once if it is idle; **held** in your review), and **resolved**
(resolved, ignored), hidden until you open it with `enter`. Writing in a
resolved thread reopens it. Below the list is what the agent is on and
how much waits where. `enter` on a thread opens it: its
messages in order, each with how much changed in the worktree since the
one before (`2 files +3 -1`; every message keeps a snapshot of it);
last, now, with how much changed since. `enter` on a message opens its
changes; `esc` goes back up.

A worker has four tabs, in turn with `tab`: its threads; its steps, what
its agent did and what was said, turn by turn, the running one last
(`enter` on a message opens its thread; on the last line you follow
along); its changes,
from its base to now, uncommitted work included; and its reviews, the
newest first, each with how many comments it holds and where they are
now (`enter` lists them; `enter` on one opens its conversation). Changes are
a list of files, each with what happened to it (A, M, D, R), the lines
it adds and removes, and the open threads on it; `t` shows them as a
tree of folders instead (`enter` opens and closes one). `enter` opens a
file's own diff; `]` `[` go to the next and previous file, `esc` back
to the list. A message's changes are shown the same way, and a message
that changed one file opens straight into it.

In a file's diff, each of its threads is shown whole under the lines it
is on: open ones unfolded, resolved and ignored ones folded to what was
said last (`enter` on a heading folds or unfolds it). A thread written
on an earlier snapshot is followed to where its lines are now, through
the diff between the two; one whose lines have changed or gone since is
shown on the file, outdated. `c` in a thread replies in it, `x` and `i`
close it, and `enter` on a message opens the conversation at it.

`c` writes, and where you are decides what: on the worker's threads, a
new thread on the worker; on a file, a new thread on the file; in a
file's diff, a new thread on the lines selected (`v`), in the worker's
changes or a message's alike; inside a thread, the next message in it.
`r`, in a message's changes, writes the next message in that thread
instead, quoting the lines selected.
Replies never branch: a thread is one conversation. It goes to the
agent when it next stops, or straight away if it is idle; a closed
thread is reopened. Agents answer through nit's MCP tools, each only
its own worker's threads. `x` resolves, `i` ignores. On the worker's
changes, `R` starts a review: comments on the worker are held in it
until `s` sends them together, or `X` (twice) throws it away with them.
`o` opens the worker's session, `P` its PR in your browser, and `f`
looks at its PR on GitHub now rather than at the next minute. `?` lists
every key.

`S` starts new work in the repo. The first line is a task: name a
branch, choose which of your agents works it (the default first), then
say what to do in your editor. The second files a new
Linear issue: choose its status among the team's states, then (in an
unstarted one, the only kind pickup takes) which of the repo's pickup
rules it is for, or none. Your editor opens on `issue.md`: a header
(`title`, `status`, `rule`, filled in with what you chose and still
yours to change), then its description. It is filed with what the rule
takes, so the rule's agent starts on it. The third attaches a worktree
made outside nit: choose one of the repo's worktrees nit does not
track (with how many Claude sessions were had in each, and when the
last was), then the session to resume there or a new one; it becomes a
worker where it is, as `nit worker attach` does, with the agent `a`
chose. Below them is every open Linear issue of the repo,
in board order; ◆ marks those pickup would start by itself, and why
the others wouldn't is said (blocked, already worked, not in Todo).
`enter` starts one, `a` changes the agent.

## GitHub

A worker's agent opens its own PR, with `gh`, as you. How is its **PR
mode**, set by its spawn (`--draft`, or `d` on the TUI's new-work
screen) or the pickup rule that took its issue (`draft = true`):

- **ready** (the default): opened ready for review. Its review threads,
  failing checks and conflicts reach the agent for as long as it is
  open.
- **draft**: opened as a draft, and heard only while it is one: mark it
  ready for review and it is people's, and nothing more goes to the
  agent.

Once a minute nit looks at each worker's PR (found by its branch).
Each unresolved review thread becomes a thread for the worker, from the
reviewer's login, and what is said in it later follows; the agent
answers it like any thread, and nit posts its answers there as replies
(each signed with who answered, as in *— opus in Claude Code, via
[nit](https://nit.krondor.org)*, since they go up under your login),
and resolves the conversation when the agent resolves the thread. What
nit is to post waits in an outbox and goes up once each, in order; a
post GitHub refuses is tried again each minute. A
failing check (with its log's tail) or a conflict with the base is said
in the worker's task thread, once for each commit it is about. A merged
PR ends its worker: its session, its worktree (uncommitted work too:
the work has landed) and its local branch go; its threads stay.

nit holds no GitHub token: it borrows yours, from `gh auth token` (or
`GH_TOKEN` in its environment). Linear's own GitHub integration moves the
issue to In Review and Done; nit moves it only to In Progress (and, for
a worker in a profile's home, which has no PR, to completed).

## The prompt

Every worker's agent is told the same things first, added to its system
prompt: where it is working, what it can call, and how to proceed. It
is a template, and yours to change:

```bash
nit config prompt show      # what agents are told; {repo}, {branch}, {worktree}, {issue} are filled in
nit config prompt edit      # in $EDITOR; one that names something nit can't fill in is refused
nit config prompt reset     # back to the one nit ships
```

A worker keeps the system prompt it started with. The task itself (your
prompt, or a Linear issue with its documents and comments) is given after it.

### Skills

Beside the prompt, nit ships **skills**: guides in the
[Agent Skills](https://agentskills.io) format that teach an agent one
kind of work with nit. They are `skills/<name>/SKILL.md` in this repo,
compiled into the daemon, and offered over nit's MCP server as prompts,
so a harness connected to nit lists them as slash commands with nothing
installed (in Claude Code, `/mcp__nit__nit`). `nit` is the first: how to
see what nit is doing, hand work to a worker by filing the issue its
rule takes, answer threads, and, for a standing worker, schedule itself.
A skill that names a tool nit does not have fails the tests.

## Linear

nit reads issues from Linear, and the documents they link to. A Linear
workspace nit works in is a profile: an API key, which nit keeps
nowhere but in the file the profile names (read each time it is needed,
so a new key needs no restart), and the team and pickup rules a project
in it has when it names none of its own. One daemon can work in several
workspaces, a profile for each.

```toml
[profiles.krondor]
key_file = "~/.config/nit/linear-krondor"   # keep it 0600
team = "KRO"
pickup = ["opus", "bot"]        # every project in it that lists none

[profiles.work]
key_file = "~/.config/nit/linear-work"
team = "WEB"
```

### Projects

A project is where issues are in Linear, apart from where they are
worked: a profile, a team, a Linear project, and optionally a repo and
its own pickup rules.

```toml
[projects.nit]
profile = "krondor"             # the only profile, if left out
linear_project = "nit"          # left out: every issue of the team
team = "KRO"                    # the profile's, if left out
repo = "nit"                    # a repo nit knows; left out, it only files
pickup = ["bot"]                # its own list: replaces the profile's whole

[projects.nit-web]              # a second project, worked in the same repo
profile = "krondor"
linear_project = "nit web"
repo = "nit"
```

Several projects may name one repo; a project names at most one, or
says its issues are worked in its profile's home (`home = true`, see
[below](#work-in-a-profiles-home)). One
whose repo is left out, or is not registered on this machine, files and
changes issues, but nothing is spawned for it: pickup passes over it,
and says it is not on this machine.

### A profile's own rules and repos

A profile can say all of this itself: its rules, in the order they are
tried, the repos it spawns in, and the agent a spawn in them runs.

```toml
[profiles.krondor]
key_file = "~/.config/nit/linear-krondor"
team = "KRO"
agent = "opus"                  # a spawn in its repos runs this, unless it or the repo names one

[[profiles.krondor.rules]]      # tried in this order; the first match takes the issue
name = "hard"
labels = ["hard"]               # no agent named: the profile's

[[profiles.krondor.rules]]
name = "bot"
agent = "sonnet"
labels = ["bot"]

[profiles.krondor.spawn]        # by repo name
nit = { linear_project = "nit" }
pack = { linear_project = "pack", rules = ["bot"] }   # only these of its rules
```

A repo under `spawn` is a project of the repo's name, so everything
that takes a project or a repo works on it as before. A repo is one
profile's. A profile says its rules and repos this way or the older one
(`pickup` and `[projects]`), never both.

### A profile's standing worker

A profile may also have a **standing worker**: one long-lived session in
a directory of the profile's own, which is who you talk to when you talk
to the profile.

```toml
[profiles.krondor]
home = "~/repos/k-corp"                     # where it sits; made if nothing is there
dirs = ["~/Dropbox/krondor"]                # other directories it may use
prompt_file = "~/.config/nit/krondor.md"    # its standing instructions, read at each start
telegram = { token_file = "~/.config/nit/telegram-krondor", user = 123456789 }
```

Its home is listed beside the repos, by the profile's name, and its
worker is `krondor home` wherever a worker is named. It has no session
until something is said to it; from then on the same conversation is
resumed each time. A home is not a checkout: nit takes no snapshot of
it, shows no diff, opens no PR, and never removes it (`nit wt rm krondor home` ends the session and forgets the worker,
and the directory stays). It runs the profile's `agent`.

With `telegram`, a bot of the profile's own (made with @BotFather, its
token in `token_file`, kept `0600`) is how you reach the standing worker
from a phone. The daemon asks Telegram for what was sent to the bot, so
nothing needs to reach your machine. What `user` writes to it (your
numeric Telegram id, not a `@name`) is the next message in one thread on
the standing worker, and what the agent says in that thread is sent
back; the bot shows as typing while the worker is at work. Anyone else's
message is dropped and logged, as is anything sent in a group. Only text
is taken in.

The chat can hold more than one thread. A plain message goes on in the
main one. An answer is sent as a reply to the message it answers, and
replying to one of the bot's messages says it in that message's thread:
a schedule's run is a thread of its own, so replying to its result goes
on with that run.

A profile's **schedules** are what nit says to its standing worker by
the clock:

```toml
[[profiles.krondor.schedules]]
name = "deps"
cron = "0 6 * * 1"                          # minute hour day month weekday, the host's time
prompt = "Check for outdated dependencies."
# prompt_file = "~/.config/nit/deps.md"     # in place of prompt; read at each run
```

When one is due, nit says its prompt to the standing worker, naming the
schedule, once. It is delivered like anything else said to the worker:
started if it has no session, and given when it next stops if it is at
work. Every run is in the same long conversation, so the worker knows
what the last run did, and you can ask it about one afterwards. Each run
is a thread of its own, and the answer is where you talk to the profile:
its Telegram chat when it has a bot (reply to it there to go on with
that run), else in nit. `cron` takes numbers, `*`, ranges
(`1-5`), lists (`1,15`) and steps (`*/15`); names (`mon`) are not read.
A minute the daemon was not running in is not made up for.

The standing worker can also schedule itself. Ask it to remind you, to
check back on something, or to do a thing every morning, and it has nit
say so to it later with `schedule_new`: once (at a time, or so many
minutes from now) or again and again (a cron). These are kept by the
daemon, not in the config, and you see and change them too:

```bash
nit schedule ls                       # the config's and the made ones
nit schedule new krondor standup --cron "30 9 * * 1-5" "Say what is open."
nit schedule new krondor oven --in 20 "Ask whether the oven is off."
nit schedule rm krondor standup       # one that was made; the config's are taken out there
```

One to be said once is gone when it is said, and one whose time passed
while the daemon was not running is said when it is back. A standing
worker makes and removes only its own profile's; a worker on a task has
none.

### Work in a profile's home

Work that belongs to no repo (a job search, say) can be Linear issues
that get workers too. A project says its issues are worked in its
profile's home, in place of naming a repo:

```toml
[projects.job-search]
profile = "krondor"             # which must have a `home`
linear_project = "job-search"
home = true

[profiles.krondor.spawn]        # or, where the profile says its own rules and repos
job-search = { linear_project = "job-search", home = true }
```

Its rules are found as any project's are, and an issue one takes gets a
worker, counted against `max_workers`. You can start one by hand too, on
an issue or with a name and a prompt:

```bash
nit spawn krondor --issue KRO-400            # called kro-400, the issue's id
nit spawn krondor letters "Draft the letters in letters/."
nit wt rm kro-400 --repo krondor             # end it: the home, and all in it, stays
```

Such a worker's session runs in the home itself, with the profile's
`dirs`: it has no branch, worktree, diff or PR, and nothing is copied or
run first. It is told so, and given the profile's `prompt_file`. It runs
the agent its spawn or its rule names, else the profile's. Any number
can be in one home at once, beside the standing worker, each with its
own threads. **They share files**: nothing keeps them apart but being
told that others may be there. Telegram and schedules reach only the
standing worker, whose name (`home`) no other can have.

With no PR to merge, its issue says when the work is over. Its agent
closing its task thread as resolved moves the issue to the team's first
completed state, and the worker ends once the agent stops. An agent that
wants its work looked at says so and leaves the thread open, and the
issue stays as it is. Closing the issue in Linear yourself ends the
worker too (see [When an issue is closed](#when-an-issue-is-closed)). nit
never removes a home, or anything in it, whichever worker there ends.

### When an issue is closed

Once a minute nit looks at the issues its workers are on, and ends the
worker of one that has been closed:

| The issue becomes | In a home | In a repo, no open PR | In a repo, open PR |
|---|---|---|---|
| completed | ends once its agent has answered and stopped | the same, if nothing is uncommitted | left to the merge |
| canceled, duplicate | ends now | ends now, if nothing is uncommitted | left, and you are told |

Its worktree goes and its branch and threads stay. Uncommitted work is
never thrown away: the worker is left, and you are told once in its task
thread. Only a change counts, so a worker you start on an issue that is
closed already is left alone. If you put the issue back to Todo, pickup
starts a new worker on it.

### When an issue is changed or commented on

A worker hears its issue as it hears its PR. An agent starts with the
issue, the documents it links to and the comments people have made on
it. After that, in the same look once a minute:

- **a new comment** is said in the worker's task thread, once, under the
  name of whoever wrote it in Linear;
- **a new title or description** is said there too, with its text.

Either goes to the agent as anything said to it does: when it next
stops, straight away if it is idle, and by resuming its session if that
has ended; a closed task is reopened. Comments by bots and integrations
are left out, as are changes to labels, priority and assignee, and what
the agent itself changes on its issue (`issue_set`). The agent answers
in nit: nothing it says is posted to Linear.

### Reading and filing issues

A project's issues are read, filed and changed with its profile's key, and
`me` is that key's owner. A call that names only an issue (`issue get`,
`issue set`, `issue ls --team`) finds the profile by the issue's team:
the one the config puts that team in, else the one whose workspace has
it. Where two have a team of that key, it is refused, naming them: say
which with `--profile`.

```bash
nit issue ls --team KRO --project zim --state unstarted --label bot
nit issue get KRO-12           # the issue, what blocks it, and its linked documents in full
nit issue get                  # the same, for the issue this directory's branch is for
nit issue new "Add a thing" -d "So that." --rule bot   # file one, for its project's pickup rule `bot`
nit issue new "Plan it" --project plans                # for a project, its repo here or not
nit issue new "Add a thing" --assignee me --label bot --priority high   # or say what it is filed with
nit issue set KRO-12 --state canceled                  # change one: only what is named changes
nit issue set KRO-12 --assignee me --label bot --unlabel docs
nit issue new "Then this" --rule opus --blocked-by KRO-12   # picked up once KRO-12 is done
nit issue set KRO-13 --blocked-by KRO-12 --unblocked-by KRO-9
nit spawn zim --issue KRO-12   # an agent on the issue, on the branch Linear names for it
```

`nit issue new` files an issue for a project (`--project`), else the
project of the repo you are in (or `--repo`), where that repo has one,
in its team and Linear project, unstarted. With `--rule` it is filed with what
that pickup rule takes (its labels, a label Linear hasn't got made; its
assignee; a priority in its range), so the rule's agent starts on it,
and pickup looks at once; nit refuses when an earlier rule would take
it first. `--assignee` (`me`, the owner of the project's Linear key, or one user's
email or name, bot users included), `--label` (repeatable; each one
Linear has) and `--priority` file it with those, with or without a
rule: labels add to the rule's, an assignee or priority replaces its
own. `--blocked-by` (repeatable) names the issues that block it, and
pickup leaves it until they are all done. One that is wrong is
refused, and nothing is filed. Agents file
the same way, with nit's `issue_new` tool (`project`, or `repo`), and see
the rules with `repo_issues`.

`nit issue set` (and `issue_set`) changes an issue after it is filed:
its `--state` (the team's first state of that type), `--title`,
`--description`, `--assignee` (as for `new`, or `none`), `--priority`,
labels added (`--label`) or taken off (`--unlabel`), its others left,
and issues that block it added (`--blocked-by`) or taken off
(`--unblocked-by`), its others left. Only what is named changes; one
that is
wrong is refused, naming it, and the issue is left as it was. It
prints the issue as it now stands.

A spawn on an issue gives the agent the issue and the text of every
Linear document attached to it or linked from its description, then
anything added with `-p`. The worktree records the issue, and an issue
is worked in one worktree. `nit issue get` with no id works out the issue from where it is run:
the one nit recorded for the worktree, else the one the branch's name
contains (`al/kro-12-fix`). That is how an agent reads its own. In a
profile's home, where several may be at work, say which issue.

### Picking issues up

A project can take issues on by itself. In the config (`nit config
edit`), rules are defined once, by name; each gives the issues it
matches to an agent. A project (or its profile, for every project in it
that lists none) lists the rules it uses, in the order they are tried:

```toml
max_workers = 5                      # top of the file; counts only what pickup starts

[rules.opus]                         # a rule, defined once, by name
agent = "opus"
any = [
  { labels = ["hard"] },
  { min_priority = "high" },
]

[rules.bot]
agent = "sonnet"
labels = ["bot"]                     # every alternative needs this
not_labels = ["needs-design"]
any = [
  { assignee = "none", max_priority = "low" },
  { assignee = "me" },
]

[projects.zim]
team = "KRO"
linear_project = "zim"
repo = "zim"
pickup = ["opus", "bot"]             # the first rule that matches takes the issue
```

One rule can be listed by any number of projects. A name with no rule
under `[rules]`, or a rule naming an agent that isn't there, is refused
when the config is read.

The conditions on a rule must all hold; `any` lists alternatives of
which one must. Conditions are `labels`, `not_labels`, `assignee` (`me`,
`none`, `any`, or a person's email or name), `min_priority` and
`max_priority` (`none`, `low`, `medium`, `high`, `urgent`).

What can be picked up at all is fixed: an issue in an unstarted state
(Todo, not Backlog), with nothing open blocking it, that nit has no
worktree for. When there are more than `max_workers` allows, they go in
the order they sit on the Linear board. A worker you spawn by hand is
never counted.

```bash
nit repo issues [REPO]   # its project's open issues and pickup rules; changes nothing
nit repo issues --project zim   # the same, for a project by name
nit issue pickup         # all projects' pickup rules, and what they would do with each unstarted issue
```

The daemon is what picks up: it looks once a minute.

Picking an issue up starts a worker on it. Any spawn on an issue (by
pickup, `S` in the TUI, or `nit spawn --issue`) moves it to the team's
first started state (In Progress), unless it is started or done
already. An issue that is closed ends its worker: see [When an issue is
closed](#when-an-issue-is-closed).

## Layout

| Crate | What |
|---|---|
| `crates/nit` | The `nit` binary: the commands, and `nit serve` |
| `crates/nit-core` | Worktrees, harnesses and agents, paths. Synchronous. |
| `crates/nit-api` | The typed contract for every procedure |
| `crates/nit-view` | What the CLI, the TUI and the web app all work out to show: a worker's timeline |
| `crates/nit-server` | The daemon, as a library: keys, repos, workers, the multiplexer contract, `/rpc`, `/mcp`, `/events`, the web app's files |
| `crates/nit-web` | The web app (Yew, built by Trunk with `make web`) |

## Development

```bash
make check      # fmt, clippy, released migrations unchanged, tests
make test
make build      # release
make install    # nit into ~/.cargo/bin, and restarts a daemon running in the background
make dev        # the daemon in the foreground, restarted on change
make docs       # the doc site (wiki/), served locally
```

Releases are cut by workflow: see [docs/RELEASING.md](docs/RELEASING.md).
The doc site is [nit.krondor.org](https://nit.krondor.org).

Trying nit by hand, with a real Claude, a real GitHub remote and
Linear, is done in [nit-playground](https://github.com/krondor-corp/nit-playground)
(private), on an instance of its own that leaves your own nit alone. Point
it at this checkout in its `.env.target`, then `make dev`.

Conventions are in [docs/PATTERNS.md](docs/PATTERNS.md).
