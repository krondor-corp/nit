# Changelog

nit's releases, newest first. Written by the release PR from the
conventional commits since the last release, and edited there.

## 0.3.3 (2026-12-26)

### Added

- **linear**: A worker hears edits to its issue, and comments on it (KRO-391) (#54)

### Fixed

- **tasks**: A job worker that ends is started again (KRO-402) (#56)
- **worker**: A message reaches an idle agent while its subagent works (KRO-401) (#55)

## 0.3.2 (2026-12-25)

### Added

- **profiles**: Workers in a profile's home, on issues that belong to no repo (KRO-389) (#50)
- **linear**: A worker follows its issue's status: closing the issue ends the worker (KRO-390) (#53)

### Tests

- **telegram**: Wait for nit to have kept a send, not only for Telegram to have it (KRO-393) (#52)

## 0.3.1 (2026-12-23)

### Fixed

- **worker**: Attach sees a harness run by an interpreter on macOS (KRO-386) (#48)

## 0.3.0 (2026-12-23)

### Added

- **breaking**: Remove the old places for Linear settings (KRO-350) (#39)
- **worker**: Attach an existing worktree, and the Claude session in it, as a worker (KRO-359) (#38)
- **workers**: Record each tool call of a worker's agent as a step, whole and for good (KRO-358) (#40)
- **worker**: Attach finds the newest session, copies it between config dirs, refuses while it runs (KRO-362) (#42)
- A stream of changes from the daemon, GET /events, in place of polling (KRO-357) (#41)
- **workers**: Record what a Claude Code agent says, from its transcript, and keep the transcript (KRO-361) (#43)
- Attach a worktree from the TUI's new work (KRO-363) (#44)
- **workers**: A worker's timeline in the web app and TUI, and nit worker watch (KRO-360) (#46)
- **profiles**: A profile's standing worker, on Telegram and on a schedule (KRO-374, KRO-376, KRO-377, KRO-379, KRO-380) (#47)

### Fixed

- **pickup**: Overlapping pickups no longer fail each other's issues (KRO-367) (#37)

### Docs

- **roadmap**: Designs for live agent activity and attaching worktrees (#35)

## 0.2.1 (2026-12-11)

### Added

- **issue**: Say what blocks an issue when filing or changing it (KRO-351) (#28)
- **pickup**: Pickup rules are defined once, by name (KRO-348) (#29)
- **linear**: One daemon holds several Linear profiles (KRO-347) (#30)
- **repos**: Repos are declared in the config (KRO-352) (#32)
- **issue**: Projects, where issues are, apart from where the checkout is (KRO-349) (#33)
- **issue**: A worker files in its own project, and stays in its profile (KRO-354) (#34)

## 0.2.0 (2026-12-11)

### Added

- **issue**: Issue new takes an assignee, labels and a priority (#20)
- **cli**: **breaking**: Align CLI command names with MCP tools (KRO-343) (#21)
- **threads**: An agent lists its own worker's threads with thread_ls (#23)
- **issue**: Change an issue after it is filed with `issue set` (#24)

### Fixed

- **config**: Bind installed MCP server to non-default daemon paths (KRO-345) (#26)
- **worktrees**: Hold a worktree while it is removed, so a delivery cannot resume it (KRO-338) (#27)
- **threads**: Mark a thread delivered only once it is given (KRO-323) (#25)

## 0.1.4 (2026-12-10)

### Fixed

- Accept Linear's duplicate state type, done like canceled

## 0.1.3 (2026-12-10)

### Added

- **harness**: Antigravity as a provider, and nit's own words for an agent's effort and permissions
- **harness**: An Antigravity agent that says nothing skips every permission prompt

### Fixed

- **harness**: An empty MCP config file lists nothing
- **harness**: Review of the Antigravity provider

### Changed inside

- **harness**: No permissions setting; an Antigravity worker skips every prompt

## 0.1.2 (2026-12-10)

### Added

- **web**: Nit web serves through a tunnel on the tailnet, with --url

### Build and release

- **release**: The macOS build runs on macos-15

## 0.1.1 (2026-12-10)

### Added

- **release**: MacOS arm64 builds, and install.sh installs them
- **web**: A local web app, served by the daemon and opened with nit web

### Fixed

- **release**: The release PR workflow passes over a release's own merge

### Docs

- **roadmap**: Serving the web app on the tailnet, deferred

## 0.1.0 (2026-12-10)

The first release.
