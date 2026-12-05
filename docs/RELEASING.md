# Releasing

A release is a version bump merged to `main`, a tag made for it, and
binaries built from the tag. Three workflows do it:

| Workflow | When | What |
|---|---|---|
| `release-pr.yml` | you run it, choosing `patch`, `minor` or `major` | opens a PR from `release-automation` that bumps the workspace's version (and `Cargo.lock`'s) |
| `release-tag.yml` | that PR lands on `main` | tags the commit `v<version>` |
| `release.yml` | a `v*` tag is pushed | builds `nit` for Linux x86_64 and macOS arm64, and publishes a GitHub release with them and notes of what changed |

## Cutting one

1. **Actions → Create Release PR → Run workflow**, and choose the bump.
   Or: `gh workflow run release-pr.yml -f bump=minor`.
2. Review the PR: it changes `version` in `Cargo.toml`, and the
   workspace's crates in `Cargo.lock`. Merge it, keeping the commit's
   title (`chore: release v…`): that is what the tag workflow looks for.
3. The tag and the build follow by themselves. The release appears under
   **Releases** with `nit-v<version>-<arch>-<os>.tar.gz` for each
   platform.

jig's release PR works out the bump from conventional-commit prefixes
(`feat:`, `fix:`). nit's commits don't use them, so the bump is asked
for instead.

## Once: the `RELEASE_PAT` secret

A tag pushed with the workflow's default token starts no other workflow,
so `release-tag.yml` pushes with a personal access token, `RELEASE_PAT`.
Without it the tag is made but nothing builds.

1. **GitHub → Settings → Developer settings → Personal access tokens →
   Fine-grained tokens**: a token for the `nit` repository with
   **Contents: read and write** and **Workflows: read and write**.
2. **nit repo → Settings → Secrets and variables → Actions**: add it as
   `RELEASE_PAT`.

GitHub emails before it expires. When it has, the tag step fails: make
a new one and update the secret.

## Installing a release

```bash
curl -fsSL https://raw.githubusercontent.com/krondor-corp/nit/main/install.sh | bash
```

`install.sh` downloads the archive for the platform and puts `nit` in
`~/.local/bin`, or over the `nit` already on `PATH` (`INSTALL_DIR`
chooses). While the repository is private it needs `gh` signed in, and
fetches with it. It restarts a daemon running in the background.

The version a binary reports is the workspace's and the commit it was
built from: `nit --version`.

## By hand

If the automation fails:

```bash
# bump `version` under [workspace.package] in Cargo.toml, then
cargo update --workspace          # only nit's own crates in Cargo.lock
git commit -am "chore: release v0.X.0" && git push
git tag -a v0.X.0 -m "Release v0.X.0" && git push origin v0.X.0   # starts the build
```

Or build an existing tag again: **Actions → Release → Run workflow**,
with the tag.

## Upgrades

There are none between versions yet: a daemon that finds a database made
by another version refuses it and says how to move it aside. Before a
release that others run, the schema needs migrations that lead on from
the last release's.

## The doc site

`wiki/` is a Jekyll site, deployed to GitHub Pages by `pages.yml` when
it changes on `main`, at the domain in `wiki/CNAME`
(`nit.krondor.org`).

```bash
make docs          # serve it at http://localhost:4000, rebuilding as it changes
make docs-build    # build it into wiki/_site
```

Once: **Settings → Pages → Source: GitHub Actions**, and a DNS `CNAME`
record for `nit.krondor.org` pointing at `krondor-corp.github.io`.
Pages on a private repository needs a paid plan.

A doc is a file in `wiki/_docs/` with `title`, `slug` and `date` in its
header, listed in `wiki/_data/nav.yml`. Each is also served as raw text
(`/docs/<slug>/raw.txt`), and all of them as one file
(`/llms-full.txt`), for agents.
