---
title: Linear and pickup
slug: linear
date: 2026-12-05
---

nit reads issues from Linear, and the documents they link to, with one API key, which it keeps nowhere. Name a file holding it in the config:

```toml
linear_key_file = "~/.config/nit/linear-key"   # top of config.toml; keep it 0600
```

A daemon started with `LINEAR_API_KEY` in its environment uses that instead.

## Several workspaces

One daemon can work in several Linear workspaces: a profile for each,
with its own key and the team a repo in it is in when it names none.

```toml
[profiles.krondor]
key_file = "~/.config/nit/linear-krondor"
team = "KRO"

[profiles.work]
key_file = "~/.config/nit/linear-work"
team = "WEB"

[repos.nit]
profile = "krondor"             # the only profile, if left out
```

A repo's issues are read, filed and changed with its profile's key, and
`me` is that key's owner. A call that names only an issue (`issue get`,
`issue set`, `issue ls --team`) finds the profile by the issue's team:
the one the config puts that team in, else the one whose workspace has
it. Where two have a team of that key, it is refused, naming them: say
which with `--profile`. With `[profiles]`, the keys are the profiles'
(`linear_key_file` and `LINEAR_API_KEY` are not used); without, nothing
changes.

## Issues

```bash
nit issue ls --team KRO --project zim --state unstarted --label bot
nit issue get KRO-12           # the issue, what blocks it, and its linked documents in full
nit issue get                  # the same, for the issue this directory's branch is for
nit spawn zim --issue KRO-12   # an agent on the issue
```

A spawn on an issue gives the agent the issue and the text of every Linear document attached to it or linked from its description. It moves the issue to the team's first started state.

## Picking issues up

A repo can take issues on by itself. In the config, rules are defined once, by name; each gives the issues it matches to an agent. A repo names where its issues are and lists the rules it uses, in the order they are tried:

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

[repos.zim]
team = "KRO"
project = "zim"
pickup = ["opus", "bot"]             # the first rule that matches takes the issue
```

One rule can be listed by any number of repos. A name a repo lists with no rule under `[rules]`, or a rule naming an agent that isn't there, is refused when the config is read. An entry of `pickup` may also be a rule written in place (`[[repos.zim.pickup]]`, as before rules had names); it goes by its place in the list, counting from 1.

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

`nit issue new` files an issue for the repo you are in (or `--repo`), in its team and project. With `--rule` (a rule's name, or the number of one written in place) it is filed with what that pickup rule takes: its labels (one Linear hasn't got is made), its assignee, a priority in its range. The rule's agent then starts on it. nit refuses when an earlier rule would take it first.

`--assignee`, `--label` (repeatable) and `--priority` file it with those, rule or none, so a daemon with no rules can file for rules that run elsewhere. The assignee is `me` (whoever the daemon's Linear key is) or one user's email or name, bot users included; each label must be one Linear has. A wrong one is refused, naming it, and nothing is filed. With `--rule`, labels add to the rule's, and an assignee or priority replaces its own.

Agents file the same way, with nit's `issue_new` tool, and are told to file work outside their task rather than do it. In the terminal UI, new work (`S`) has an **issue** line that walks through status and rule, then opens your editor.

## Changing issues

```bash
nit issue set KRO-12 --state canceled
nit issue set KRO-12 --assignee me --label bot --unlabel docs --priority high
nit issue set KRO-12 --title "Sync loses edits made offline"
```

`nit issue set` changes an issue after it is filed. `--state` is backlog, unstarted, started, completed or canceled, and moves it to its team's first state of that type. `--assignee` is as for `new`, or `none`; `--label` adds a label and `--unlabel` takes one off, and its other labels stay. Only what is named changes, in one call to Linear. A wrong assignee, label or state is refused, naming it, and the issue is left as it was. It prints the issue as it now stands. Agents do the same with nit's `issue_set` tool.
