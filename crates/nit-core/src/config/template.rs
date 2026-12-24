//! What a new `config.toml` starts as.

/// The starting point `nit config edit` opens when there is no file
/// yet: every setting, commented.
pub const TEMPLATE: &str = r#"# nit's config for this user: the harnesses and agents on this machine,
# its repos, and the Linear projects whose issues they pick up by themselves.
#
# A harness is an agent command line installed here: a provider nit knows,
# and where its config is. An agent is a harness and a model: what a
# worker's session runs.
#
#   nit spawn <repo> <branch> --agent <name>
#
# Without --agent a worker gets the repo's own (`agent` below), else `default`.
# After adding a harness, `nit config agent setup` puts nit's hooks in its
# settings.

# These go here, above the first [section].
# default = "claude"                # the agent a spawn gets if it names none
# max_workers = 3                   # the most picked-up workers at once (see below)
# mux = "tmux"                      # where workers' sessions go: rex (if left out) or tmux

# A Linear workspace nit works in is a profile: its key, and the team and
# rules its projects have unless they name their own. One for each
# workspace; a project names its profile when there is more than one.
# [profiles.home]
# key_file = "~/.config/nit/linear-home"   # the Linear API key; keep it 0600
# team = "ENG"
# pickup = ["bot"]                  # rules for every project in it that lists none
#
# A profile can say its rules and repos itself, in place of `pickup`, the
# [rules] and the [projects] below:
# agent = "claude"                  # what a spawn in its repos runs, unless it or the repo says
# [[profiles.home.rules]]           # its rules, tried in the order written
# name = "bot"
# labels = ["bot"]                  # no agent named: the profile's
# [profiles.home.spawn]             # the repos it works in, by name
# app = { linear_project = "App" }  # add `rules = ["bot"]` for only some of its rules
# Work that is no repo's is done in the profile's `home` (below), with no
# branch or PR: job-search = { linear_project = "Job search", home = true }
#
# A profile may have a standing worker: one long-lived session in a
# directory of the profile's own, started when something is first said to
# it (`<profile> home`, wherever a worker is named) and resumed from then on.
# home = "~/code"                   # where it sits (made if nothing is there)
# dirs = ["~/Dropbox/notes"]        # other directories it may use
# prompt_file = "~/.config/nit/home.md"   # its standing instructions
# A Telegram bot of the profile's own (from @BotFather) reaches it from a
# phone: what `user` (a numeric id) writes to the bot is said to the
# standing worker, and its answers come back. Nobody else is heard.
# telegram = { token_file = "~/.config/nit/telegram-home", user = 123456789 }
# A schedule says its prompt to the standing worker when it is due (cron's
# five fields, the host's time); the answer is where you talk to it.
# [[profiles.home.schedules]]
# name = "deps"
# cron = "0 6 * * 1"                # minute hour day month weekday
# prompt = "Check for outdated dependencies."   # or prompt_file = "~/…/deps.md"

[harnesses.claude]
provider = "claude-code"
# config_dir = "~/.claude"          # the user's own, if left out
# bin = "claude"                    # the provider's own, if left out

[agents.claude]
harness = "claude"
# model = "opus"                    # the harness's own, if left out
# effort = "high"                   # low | medium | high | xhigh | max
# args = ["--verbose"]              # added to every start, before the prompt
# env = { FOO = "bar" }             # set for the session

# Google's Antigravity CLI (`agy`) is the other provider. It runs on the
# Gemini API by key: a file here (keep it 0600), else GEMINI_API_KEY for the
# daemon. It has one config, the account's (no config_dir), and it cannot say
# it is waiting on you, so its workers skip every permission prompt.
# [harnesses.agy]
# provider = "antigravity"
# key_file = "~/.config/nit/gemini-key"
#
# [agents.neon]
# harness = "agy"
# model = "gemini-4-neon-high"      # `agy models` lists them

# Picking issues up. A rule is defined once, by name, and says which
# issues it takes and which agent gets them. A project says where issues
# are in Linear and lists the rules it uses: the first that matches an
# issue gives it to that rule's agent. Only unstarted issues with nothing
# open blocking them are ever picked up, and at most `max_workers` (set at
# the top) run at once. `nit issue pickup` shows what the rules would do,
# without doing it.
#
# [rules.bot]
# agent = "claude"
# labels = ["bot"]                  # these conditions must all hold
# not_labels = ["needs-design"]
# any = [                           # and one of these alternatives
#   { assignee = "none", max_priority = "low" },
#   { assignee = "me" },
# ]
#
# A repo is a checkout on this machine, and is set only here: the daemon
# registers it, cloning it to `path` if nothing is there, and forgets it
# when its entry is taken out (deleting nothing).
#
# [repos.app]                       # a repo's name, as in `nit repo ls`
# origin = "acme/app"               # the repo on its host
# path = "~/code/app"               # its checkout here, in full
# base = "origin/main"              # what new branches fork from
# copy = [".env"]                   # untracked files copied into a new worktree
# on_create = "npm install"         # run in a new worktree, after the copy
# agent = "claude"                  # the agent its workers run
#
# [projects.app]                    # where issues are in Linear
# profile = "home"                  # its Linear profile, if there are [profiles]
# linear_project = "App"           # left out: every issue of the team
# team = "ENG"                      # the profile's, if left out
# repo = "app"                      # where they are worked; left out, it only files
# home = true                       # or, in place of a repo: worked in its profile's home
# pickup = ["bot"]                  # its rules, by name, in the order they are tried
#                                   # (the profile's, if left out)
"#;
