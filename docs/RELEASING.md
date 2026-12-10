# Releasing

A release is a version bump merged to `main`, tagged, tested, built and
published, by two workflows:

| Workflow | When | What |
|---|---|---|
| `release-pr.yml` | every push to `main` (or run by hand) | keeps one PR open from `release/next`, `chore(release): vX.Y.Z`: the workspace's version bumped from the conventional commits since the last release, `Cargo.lock`'s own crates, and `CHANGELOG.md` |
| `release.yml` | that PR lands on `main` | tags `vX.Y.Z`, runs the tests on it on each platform, builds `nit` for Linux x86_64 (on Ubuntu 22.04, for an older glibc) and macOS arm64, and publishes a GitHub release with each archive, its `.sha256`, and its section of `CHANGELOG.md` as the notes |

Tagging and building are one workflow because a tag pushed with the
workflow's token starts no other workflow: no personal access token is
needed.

## Cutting one

1. Merge work to `main` with conventional commits (AGENTS.md). Only
   `feat`, `fix` and breaking (`feat!:`, `BREAKING CHANGE:`) commits make
   a release. Before 1.0, breaking bumps the minor version, the others
   the patch (`cliff.toml`, `[bump]`).
2. The release PR updates itself. Its section of `CHANGELOG.md` is the
   release's notes: edit it in the PR to change them (a later push to
   `main` writes it again). Its CI run waits for approval under
   **Actions**, as for any PR the workflow's token opens.
3. Merge it, as a merge commit (its message names `release/next`) or
   squashed (its title, `chore(release): vX.Y.Z`): either is what
   `release.yml` tags.

`git cliff --unreleased --strip all` shows what the next release would
say. `bin/changelog` puts a section into `CHANGELOG.md` and reads one
back out. The first release's section says only that it is: the
history before it is not in conventional commits.

## Migrations

A host's database has applied every migration its release has, and sqlx
refuses one whose file has since changed. So a migration in a release is
never edited, renamed or removed: a schema change is a new migration.
`make check` and CI fail if one is (`bin/check-migrations`, against the
newest `v*` tag).

## Installing a release

```bash
curl -fsSL https://raw.githubusercontent.com/krondor-corp/nit/main/install.sh | bash
NIT_VERSION=v0.1.0 bash install.sh      # that release; also how to go back
```

`install.sh` checks the archive against its checksum, moves `nit` into
place in one step over the `nit` already on `PATH` (else `~/.local/bin`;
`INSTALL_DIR` chooses), and restarts a daemon running in the background.
`nit --version` names the release and the commit it was built from.

## By hand

If the automation fails: bump `version` under `[workspace.package]` in
`Cargo.toml`, `cargo update --workspace` (only nit's own crates: a plain
`cargo update` moves Apalis), `git cliff --unreleased --tag vX.Y.Z --strip all | bin/changelog add X.Y.Z`,
and merge that as `chore(release): vX.Y.Z`. To build and publish an
existing tag again: **Actions → Release → Run workflow**, with the tag.

## The doc site

`wiki/` is a Jekyll site, deployed to GitHub Pages by `pages.yml` when
it changes on `main`, at the domain in `wiki/CNAME`
(`nit.krondor.org`).

```bash
make docs          # serve it at http://localhost:4000, rebuilding as it changes
make docs-build    # build it into wiki/_site
```

A doc is a file in `wiki/_docs/` with `title`, `slug` and `date` in its
header, listed in `wiki/_data/nav.yml`. Each is also served as raw text
(`/docs/<slug>/raw.txt`), and all of them as one file
(`/llms-full.txt`), for agents.
