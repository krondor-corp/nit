---
title: Linear and pickup
slug: linear
date: 2026-12-05
---

nit reads issues from Linear, and the documents they link to. A Linear workspace nit works in is a profile: an API key, which nit keeps nowhere but in the file the profile names (read at each use, so a new key needs no restart), and the team and pickup rules a project in it has when it names none of its own. One daemon can work in several workspaces, a profile for each.

```toml
[profiles.krondor]
key_file = "~/.config/nit/linear-krondor"   # keep it 0600
team = "KRO"
pickup = ["opus", "bot"]        # every project in it that lists none

[profiles.work]
key_file = "~/.config/nit/linear-work"
team = "WEB"
```

## Projects

A project is where issues are in Linear, apart from where they are worked: a profile, a team, a Linear project, and optionally a repo and its own pickup rules.

```toml
[projects.nit]
profile = "krondor"             # the only profile, if left out
linear_project = "nit"          # left out: every issue of the team
team = "KRO"                    # the profile's, if left out
repo = "nit"                    # a repo nit knows; left out, it only files
pickup = ["bot"]                # its own list: replaces the profile's whole
```

Several projects may name one repo, and one may say its issues are worked in its profile's home (`home = true`, below). One whose repo is left out, or is not on this machine, files and changes issues, but nothing is spawned for it.

## A profile's own rules and repos

A profile can say all of this itself: its rules, in the order they are tried, the repos it spawns in, and the agent a spawn in them runs.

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

A repo under `spawn` is a project of the repo's name, so everything that takes a project or a repo works on it as before. A repo is one profile's. A profile says its rules and repos this way or the older one (`pickup` and `[projects]`), never both.

## A profile's standing worker

A profile may also have a **standing worker**: one long-lived session in a directory of the profile's own, which is who you talk to when you talk to the profile.

```toml
[profiles.krondor]
home = "~/repos/k-corp"                     # where it sits; made if nothing is there
dirs = ["~/Dropbox/krondor"]                # other directories it may use
prompt_file = "~/.config/nit/krondor.md"    # its standing instructions, read at each start
telegram = { token_file = "~/.config/nit/telegram-krondor", user = 123456789 }
```

Its home is listed beside the repos, by the profile's name, and its worker is `krondor home` wherever a worker is named. It has no session until something is said to it; from then on the same conversation is resumed each time. A home is not a checkout: nit takes no snapshot of it, shows no diff, opens no PR, and never removes it (`nit wt rm krondor home` ends the session and forgets the worker, and the directory stays). It runs the profile's `agent`.

With `telegram`, a bot of the profile's own (made with @BotFather, its token in `token_file`, kept `0600`) is how you reach the standing worker from a phone. The daemon asks Telegram for what was sent to the bot, so nothing needs to reach your machine. What `user` writes to it (your numeric Telegram id, not a `@name`) is the next message in one thread on the standing worker, and what the agent says in that thread is sent back; the bot shows as typing while the worker is at work. Anyone else's message is dropped and logged, as is anything sent in a group. Only text is taken in.

The chat can hold more than one thread. A plain message goes on in the main one. An answer is sent as a reply to the message it answers, and replying to one of the bot's messages says it in that message's thread: a schedule's run is a thread of its own, so replying to its result goes on with that run.

A profile's **schedules** are what nit says to its standing worker by the clock:

```toml
[[profiles.krondor.schedules]]
name = "deps"
cron = "0 6 * * 1"                          # minute hour day month weekday, the host's time
prompt = "Check for outdated dependencies."
# prompt_file = "~/.config/nit/deps.md"     # in place of prompt; read at each run
```

When one is due, nit says its prompt to the standing worker, naming the schedule, once. It is delivered like anything else said to the worker: started if it has no session, and given when it next stops if it is at work. Every run is in the same long conversation, so the worker knows what the last run did, and you can ask it about one afterwards. Each run is a thread of its own, and the answer is where you talk to the profile: its Telegram chat when it has a bot (reply to it there to go on with that run), else in nit. `cron` takes numbers, `*`, ranges (`1-5`), lists (`1,15`) and steps (`*/15`); names (`mon`) are not read. A minute the daemon was not running in is not made up for.

The standing worker can also schedule itself. Ask it to remind you, to check back on something, or to do a thing every morning, and it has nit say so to it later with `schedule_new`: once (at a time, or so many minutes from now) or again and again (a cron). These are kept by the daemon, not in the config, and you see and change them too:

```bash
nit schedule ls                       # the config's and the made ones
nit schedule new krondor standup --cron "30 9 * * 1-5" "Say what is open."
nit schedule new krondor oven --in 20 "Ask whether the oven is off."
nit schedule rm krondor standup       # one that was made; the config's are taken out there
```

One to be said once is gone when it is said, and one whose time passed while the daemon was not running is said when it is back. A standing worker makes and removes only its own profile's; a worker on a task has none.

## Work in a profile's home

Work that belongs to no repo (a job search, say) can be Linear issues that get workers too. A project says its issues are worked in its profile's home, in place of naming a repo:

```toml
[projects.job-search]
profile = "krondor"             # which must have a `home`
linear_project = "job-search"
home = true

[profiles.krondor.spawn]        # or, where the profile says its own rules and repos
job-search = { linear_project = "job-search", home = true }
```

Its rules are found as any project's are, and an issue one takes gets a worker, counted against `max_workers`. You can start one by hand too, on an issue or with a name and a prompt:

```bash
nit spawn krondor --issue KRO-400            # called kro-400, the issue's id
nit spawn krondor letters "Draft the letters in letters/."
nit wt rm kro-400 --repo krondor             # end it: the home, and all in it, stays
```

Such a worker's session runs in the home itself, with the profile's `dirs`: it has no branch, worktree, diff or PR, and nothing is copied or run first. It is told so, and given the profile's `prompt_file`. It runs the agent its spawn or its rule names, else the profile's. Any number can be in one home at once, beside the standing worker, each with its own threads. **They share files**: nothing keeps them apart but being told that others may be there. Telegram and schedules reach only the standing worker, whose name (`home`) no other can have.

With no PR to merge, its issue says when the work is over. Its agent closing its task thread as resolved moves the issue to the team's first completed state, and the worker ends once the agent stops. An agent that wants its work looked at says so and leaves the thread open, and the issue stays as it is. Closing the issue in Linear yourself ends the worker too. nit never removes a home, or anything in it, whichever worker there ends.

## When an issue is closed

Once a minute nit looks at the issues its workers are on, and ends the worker of one that has been closed:

| The issue becomes | In a home | In a repo, no open PR | In a repo, open PR |
|---|---|---|---|
| completed | ends once its agent has answered and stopped | the same, if nothing is uncommitted | left to the merge |
| canceled, duplicate | ends now | ends now, if nothing is uncommitted | left, and you are told |

Its worktree goes and its branch and threads stay. Uncommitted work is never thrown away: the worker is left, and you are told once in its task thread. Only a change counts, so a worker you start on an issue that is closed already is left alone. If you put the issue back to Todo, pickup starts a new worker on it.

## When an issue is changed or commented on

A worker hears its issue as it hears its PR. An agent starts with the issue, the documents it links to and the comments people have made on it. After that, in the same look once a minute:

- **a new comment** is said in the worker's task thread, once, under the name of whoever wrote it in Linear;
- **a new title or description** is said there too, with its text.

Either goes to the agent as anything said to it does: when it next stops, straight away if it is idle, and by resuming its session if that has ended; a closed task is reopened. Comments by bots and integrations are left out, as are changes to labels, priority and assignee, and what the agent itself changes on its issue (`issue_set`). The agent answers in nit: nothing it says is posted to Linear.

## Whose key

A project's issues are read, filed and changed with its profile's key, and `me` is that key's owner. A call that names only an issue (`issue get`, `issue set`, `issue ls --team`) finds the profile by the issue's team: the one the config puts that team in, else the one whose workspace has it. Where two have a team of that key, it is refused, naming them: say which with `--profile`.

## Issues

```bash
nit issue ls --team KRO --project zim --state unstarted --label bot
nit issue get KRO-12           # the issue, what blocks it, and its linked documents in full
nit issue get                  # the same, for the issue this directory's branch is for
nit spawn zim --issue KRO-12   # an agent on the issue
```

A spawn on an issue gives the agent the issue and the text of every Linear document attached to it or linked from its description. It moves the issue to the team's first started state.

## Picking issues up

A project can take issues on by itself. In the config, rules are defined once, by name; each gives the issues it matches to an agent. A project (or its profile) lists the rules it uses, in the order they are tried:

```toml
max_workers = 5                      # top of the file; counts only what pickup starts

[rules.opus]                         # a rule, defined once, by name
agent = "opus"
draft = true                         # its PR opens as a draft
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

One rule can be listed by any number of projects. A name with no rule under `[rules]`, or a rule naming an agent that isn't there, is refused when the config is read.

The conditions on a rule must all hold; `any` lists alternatives of which one must. Conditions are `labels`, `not_labels`, `assignee` (`me`, `none`, `any`, or a person's email or name), `min_priority` and `max_priority` (`none`, `low`, `medium`, `high`, `urgent`).

What can be picked up at all is fixed: an issue in an unstarted state (Todo, not Backlog), with nothing open blocking it, that nit has no worktree for. The daemon looks once a minute.

```bash
nit issue pickup   # the rules, and what they would do with each unstarted issue; changes nothing
```

## Filing issues

```bash
nit issue new "Add a thing" -d "So that." --rule bot
nit issue new "Someday" --status Backlog
nit issue new "Add a thing" --assignee nit-bot --label bot --priority high
```

`nit issue new` files an issue for the project of the repo you are in (or `--project`, or `--repo`), in its team and Linear project. With `--rule` (a rule's name) it is filed with what that pickup rule takes: its labels (one Linear hasn't got is made), its assignee, a priority in its range. The rule's agent then starts on it. nit refuses when an earlier rule would take it first.

`--assignee`, `--label` (repeatable) and `--priority` file it with those, rule or none, so a daemon with no rules can file for rules that run elsewhere. The assignee is `me` (whoever the project's profile's key is) or one user's email or name, bot users included; each label must be one Linear has. A wrong one is refused, naming it, and nothing is filed. With `--rule`, labels add to the rule's, and an assignee or priority replaces its own.

Agents file the same way, with nit's `issue_new` tool, and are told to file work outside their task rather than do it. In the terminal UI, new work (`S`) has an **issue** line that walks through status and rule, then opens your editor.

## Changing issues

```bash
nit issue set KRO-12 --state canceled
nit issue set KRO-12 --assignee me --label bot --unlabel docs --priority high
nit issue set KRO-12 --title "Sync loses edits made offline"
```

`nit issue set` changes an issue after it is filed. `--state` is backlog, unstarted, started, completed or canceled, and moves it to its team's first state of that type. `--assignee` is as for `new`, or `none`; `--label` adds a label and `--unlabel` takes one off, and its other labels stay. Only what is named changes, in one call to Linear. A wrong assignee, label or state is refused, naming it, and the issue is left as it was. It prints the issue as it now stands. Agents do the same with nit's `issue_set` tool.
