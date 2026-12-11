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
# linear_key_file = "~/.config/nit/linear-key"   # the Linear API key; keep it 0600
# mux = "tmux"                      # where workers' sessions go: rex (if left out) or tmux

# Working in more than one Linear workspace: a profile for each, with its
# own key (then no linear_key_file above). A project names its profile,
# and its team and rules are the profile's unless it names its own.
# [profiles.home]
# key_file = "~/.config/nit/linear-home"
# team = "ENG"
# pickup = ["bot"]                  # rules for every project in it that lists none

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
# [repos.app]                       # a repo's name, as in `nit repo ls`
# origin = "acme/app"               # with `path`: the daemon clones it there if
# path = "~/code/app"               #   nothing is, and registers it
# base = "origin/main"              # what new branches fork from
# copy = [".env"]                   # untracked files copied into a new worktree
# on_create = "npm install"         # run in a new worktree, after the copy
# agent = "claude"                  # the agent its workers run
#
# [projects.app]                    # where issues are in Linear
# profile = "home"                  # its Linear profile, if there are [profiles]
# linear_project = "App"
# team = "ENG"                      # the profile's, if left out
# repo = "app"                      # where they are worked; left out, it only files
# pickup = ["bot"]                  # its rules, by name, in the order they are tried
#                                   # (the profile's, if left out)
"#;
