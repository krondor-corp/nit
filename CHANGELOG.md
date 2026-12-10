# Changelog

nit's releases, newest first. Written by the release PR from the
conventional commits since the last release, and edited there.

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
