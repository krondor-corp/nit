# Workers in Incus containers

An investigation (KRO-318, 2026-12-08), not a decision. It asks whether
[Incus](https://linuxcontainers.org/incus/) should run nit's workers
instead of running them directly in a worktree on the host: what it
would buy, what it would cost, and what building it would mean in nit's
code. Nothing here was run on a host yet. The incus facts come from its
documentation and forum, and §7 lists what still has to be tested.

## 1. In short

- **Wrap worktrees in containers; don't replace them.** The worktree
  stays on the host under `.nit/`, where it is now, and is mounted into
  one container per worker. Everything nit does with a worktree by path
  (snapshots under `refs/nit/`, diffs, the TUI's changes tab, `copy`,
  pruning) keeps working without change. Cloning into the container
  instead would turn all of that into remote calls.
- **What it buys**: a worker that can't read or write outside its
  worktree and what it is given; its own ports, processes and
  `/tmp`, so parallel workers stop colliding (two dev servers on
  `:3000`, a test database, a stray `pkill`); a per-repo environment
  (toolchains, services) that is the same on every host; and a place
  where per-worker credentials make sense, which closes the known limit
  *the socket is the boundary, not the MCP tools*.
- **What it costs**: incus is a root daemon, against the rule that nit
  runs as its own user and never as root. That rule holds only if nit
  talks to the **`incus-user`** socket (a restricted project per user),
  never as a member of `incus-admin`, which is root by another name.
  Also: Linux only; an image per repo to build and keep current; the
  agent's own state (Claude's config dir, `gh`, git identity) to bring
  in; a few seconds on a spawn.
- **The bonus (containers inside the worker) is possible**:
  `security.nesting=true` lets Docker or Podman run inside an
  unprivileged container, so `docker compose up` works in a worker as on
  a laptop. It needs the host admin to allow nesting in the user's
  project, and it has had breakages (AppArmor and runc, late 2025).
- **Recommendation**: worth a first cut, opt-in per repo
  (`isolation = "incus"`), behind one small seam in `start_agent`. Before
  that, a manual experiment in the playground (§7). Keep the host path
  as the default: macOS and hosts without incus need it, and it is what
  is proven.

## 2. What nit does now

A worker today is three things on the host
(`crates/nit-server/src/worktrees/`):

1. a **git worktree** under `<repo>/.nit/<branch>`, its `.git` a file
   pointing at `<repo>/.git/worktrees/<name>`;
2. a **session** in the multiplexer (Rex or tmux): `Launch { cwd,
   command }`, the command being `. <data>/workers/<id>.env && claude
   … --append-system-prompt "$(cat <id>.prompt.md)" <mcp words> -- <prompt>`
   (`SessionFiles::line`);
3. the agent's **ties back to the daemon**: the env file exports
   `NIT_SOCKET` and `NIT_WORKER`; Claude Code's hooks run `nit hook …`
   from `PATH`; its MCP server is `nit` itself, over the same socket.

The agent runs as the account, with all of the account: its home, its
`gh` login, every other worktree, and the daemon's socket, through which
it can do anything the person can (ROADMAP, Known limits).

## 3. What a worker would look like in incus

```
host (the account)                         container  nit-<repo>-<branch>
──────────────────                         ──────────────────────────────
<repo>/.git            ── disk, same path ──▶ <repo>/.git        (rw)
<repo>/.nit/<branch>   ── disk, same path ──▶ <repo>/.nit/<branch> (rw)
nit binary             ── disk, ro ─────────▶ /usr/local/bin/nit
claude config dir      ── disk ─────────────▶ $CLAUDE_CONFIG_DIR
per-worker socket      ── proxy device ─────▶ $NIT_SOCKET
                                               claude, its hooks, docker …
multiplexer session:  incus exec nit-… --cwd <worktree> -- sh -c '<line>'
```

- **The container is the worker's, for the worker's life.** Made with
  the worktree (a phase after `check_out`, before `on_create`), stopped
  when its session ends, started again on resume, deleted with the
  worktree (`Worktree::remove`, and the merged-PR path). One container
  per worktree matches *a worktree has at most one worker*.
- **Mounted at the same absolute paths.** A worktree's `.git` file and
  the repo's `worktrees/<name>/gitdir` hold absolute host paths, so the
  repo's `.git` and the worktree are mounted where they are on the host.
  Then git inside and outside agree, and the env file, prompt file and
  `cwd` need no translating. The repo's `.git` is mounted whole and
  writable (commits, refs, the object store are shared); the other
  worktrees under `.nit/` are not mounted.
- **Ownership by idmapped mounts** (`shift=true` on the disk device; VFS
  idmap in the kernel, 6.8 here, fine on ext4/btrfs/xfs, not on FUSE).
  The container's user writes files the host sees as the account's.
  `raw.idmap` does the same where shift won't, but restricted
  projects refuse it.
- **The multiplexer does not move.** The session still lives in the
  host's Rex or tmux, and its command is wrapped:
  `incus exec <ct> --cwd <worktree> --env … -- sh -c '<line>'`. `alive`,
  `send` and `kill` work as now: typing into the session types into
  `incus exec`'s terminal, and the session ends when the agent does.
  `nit`'s *no carrying a terminal* stands: a person attaches as before.
- **The image is the repo's environment.** One image per repo, from
  config: a base (`images:debian/13`, say) plus a setup script, built
  once and published as a local image, then copied per worker (a CoW
  copy on btrfs or ZFS storage takes well under a second; on the `dir`
  backend it is a full copy, too slow). `on_create` then runs inside
  the container, against the worker's worktree, as it does now on the
  host.
- **The agent's own state** goes in as mounts: the harness's config dir
  (`AgentRun::config_dir`, or `~/.claude`), its credentials included.
  Claude Code rewrites that directory while it runs, so the mount is
  writable, and shared between workers as it is today. `gh` and git
  identity: either `~/.config/gh` read-only, or (better, see §4) a token
  scoped to the repo given as `GH_TOKEN`.

### The daemon's socket

This is where incus does most for nit. Today a worker's shell has
`NIT_SOCKET`, and with it all of nit. In a container nit chooses what
the worker can reach:

- **First cut**: an incus `proxy` device that forwards a unix socket in
  the container to the daemon's socket (`bind=container`). Same power as
  today, but now explicit, and nothing else of the host is reachable.
- **Then: a socket per worker.** The daemon listens on
  `<data>/workers/<id>.sock` as well, and a call on it is that worker's:
  only hooks, the MCP tools and the worker's own threads, its identity
  taken from the socket rather than from `NIT_WORKER`. That is the
  *per-worker credentials* the Known limits ask for, and it is cheap
  once the worker can't see the main socket. It needs the procedures to
  know who is calling, which they don't yet (every call is the
  account's), so it is its own piece of work.

### Hooks and the `nit` on PATH

Hooks run `nit` by bare name (`config/hooks.rs`), and a Known limit is
that nothing checks it is this one. Mounting the daemon's own binary
(`/proc/self/exe`, resolved at start) read-only at
`/usr/local/bin/nit` fixes that inside a container. The binary must run
there: a glibc nit needs a glibc image of the same or a newer glibc, or
nit is built static (musl) for this.

## 4. Benefits and costs, for nit specifically

| | Gains | Costs |
|---|---|---|
| **Isolation** | The agent sees its worktree, the repo's `.git`, and what is mounted. Not `~`, `~/.ssh`, other worktrees, other repos. | The repo's `.git` is shared and writable: an agent can still rewrite another branch's refs. Closing that needs a clone per worker, which §3 rejects. |
| **The daemon** | The socket can be one worker's, not the account's (§3). | New: the daemon must know which worker is calling. |
| **Collisions** | Own network namespace: ports, `localhost` services, `/tmp`, process table. Parallel workers on a web app stop fighting over `:3000`. | Reaching a worker's dev server from the host needs its IP or a proxy device; `nit` could print it. |
| **Environment** | The same toolchain on every host; a repo's services (Postgres, Redis) in its image or in Docker inside it. | An image per repo to build and keep current, and a config section for it. Caches (`~/.cargo/registry`, `~/.npm`) mounted from the host or warmed in the image, or every worker downloads the world. |
| **Credentials** | A place to give each worker a narrow token (a GitHub fine-grained token for one repo) instead of the account's `gh` login. | Narrow tokens must come from somewhere: `gh` can't mint them. Until then, the account's, mounted read-only. |
| **Cleanup** | Deleting the container takes every process, file and service the agent started with it. | Two lifecycles to keep in step: a container left behind by a crash must be found (`incus list` by a `user.nit.worker` key) and removed. |
| **Root and the account** | | incus runs as root. `incus-admin` membership is root on the host; only `incus-user` keeps *never as root*. It also needs the host admin to install incus and set up the user's project once. |
| **Speed** | | A spawn gains a container copy and start: about a second or two on btrfs/ZFS, much more on `dir`. A resume restarts a stopped container. |
| **Platforms** | | Linux only. A Mac runs it in a VM (Colima, Lima, an incus VM). The host path stays. |
| **Claude Code** | Its permission prompts can be loosened in a container: a wrong `rm -rf` reaches only the worktree. | Its sandbox (bubblewrap on Linux) inside a container may want nesting too; to try. Its first-run questions (trust prompt) happen in the container just as now. |

## 5. Containers inside the worker (the bonus)

The aim: a worker where `docker compose up`, `docker build` and
testcontainers work, as on a developer's own machine.

- **Docker or Podman inside the worker's container**:
  `security.nesting=true`, plus
  `security.syscalls.intercept.mknod=true` and
  `security.syscalls.intercept.setxattr=true` so an unprivileged
  container can unpack images. Docker's `overlay2` works on a container
  root on btrfs/ZFS/ext4 with recent kernels; on some setups it falls
  back to `vfs` (slow and large). Rootless Podman inside works too, and
  needs a large enough subuid range in the container's idmap.
- **Incus inside incus**: possible with nesting, but an unprivileged
  container needs a lot of IDs mapped to give its own containers
  theirs; forums suggest a privileged parent, which is not safe. Not
  worth it for nit: Docker covers what developers expect.
- **A VM instead of a container** (`incus launch --vm`, same API):
  nesting is then ordinary, isolation is a kernel's, and mounts go over
  virtiofs. Slower to start and heavier; worth keeping as a per-repo
  choice (`isolation = "incus-vm"`) for repos that need privileged
  Docker or kernel modules.
- **Caveats**: Docker inside incus has broken before (a runc update
  tripped AppArmor, November 2025), and Docker *on the host* breaks
  incus's networking unless its `DOCKER-USER` chain lets incus's bridge
  through. `incus-user` projects may block nesting by default
  (`restricted.containers.nesting`); the admin allows it once.

## 6. What building it would mean

Small, because the seams are already there:

1. **Config** (`nit-core/src/config/pickup.rs`, `RepoConfig`):
   ```toml
   [repos.web]
   isolation = "incus"          # default: none
   [repos.web.incus]
   image = "nit/web"            # a local alias; built from `build` below
   from = "images:debian/13"
   build = "scripts/nit-image.sh"   # run once in a fresh container
   nesting = true               # Docker inside
   mounts = ["~/.cargo/registry"]
   ```
   Everything is under `nit config`, nothing read from the repo, as the
   rules say. (`build` names a script in the repo; reading it is the
   repo's code running, as `on_create` is.)
2. **A type for it**: `nit-server/src/isolation/` with an `Isolation`
   (none, incus) whose operations are `make(worktree)`, `wrap(line) ->
   line`, `start`/`stop`, `remove`, and `orphans()`. Incus is talked to
   through its CLI (`incus …`, with a timeout, as `mux::run` does) or its
   REST API on the `incus-user` socket; the CLI first, as with Rex and
   tmux.
3. **Setup** (`worktrees/setup.rs`): a phase `Container` between the
   checkout and `on_create`; `on_create` run through `wrap`; its failure
   recorded and kept like any phase's (lessons from jig).
4. **Start** (`start_agent`): `files.line(...)` wrapped before `Launch`.
   The env file's `NIT_SOCKET` names the socket as the container sees
   it.
5. **Remove** (`Worktree::remove`, the merged-PR path, `nit repo prune`):
   the container deleted with the worktree; a pass that removes
   containers labelled as nit's whose worktree is gone.
6. **Hooks**: nit's binary mounted at a fixed path; the hooks' check
   (`nit config agent setup`) learns that the harness config dir is
   mounted, not local.
7. **Tests**: the semantics suite against a real incus is out of reach
   on CI; a stand-in `Isolation` (as `mux::Memory` is for the
   multiplexer) for the server tests, and a manual run in the playground.

Later, and separate: the per-worker socket (§3), per-worker tokens, a
VM variant, and showing a worker's address in the TUI.

## 7. Before deciding

Try by hand on a Linux host, as a non-admin user on `incus-user`:

1. A container with the repo's `.git` and one worktree mounted at their
   host paths with `shift=true`: commit inside, see it outside, files
   owned by the account.
2. Claude Code inside, with the account's config dir mounted: logs in,
   the trust prompt, hooks reach the daemon through a `proxy` device,
   MCP tools work.
3. The session in tmux on the host running `incus exec`: `send` types
   into it, `alive` turns false when Claude exits, `--resume` works.
4. Docker inside with nesting: `hello-world`, a compose file with a
   database, testcontainers from a Rust or Node test.
5. Time a spawn on btrfs and on `dir`.
6. What the default `incus-user` project refuses (nesting, `shift`,
   proxy devices, disk paths outside `$HOME`) and what the admin has to
   open.

If 1–3 hold, build §6 steps 1–5. If 4 fails on `incus-user`, the bonus
waits for a VM variant.

## 8. Not incus

Others that would fill the same seam, for comparison:

- **bubblewrap / Landlock** (what Claude Code's own sandbox uses): no
  daemon, no root, milliseconds to start. Filesystem and network limits
  only: no environment of its own, no Docker inside. The cheapest real
  step if isolation alone is the goal.
- **Rootless Podman**: no root daemon at all, which fits *never as root*
  better than incus; nested containers are harder, and it is shaped for
  one process per container rather than a machine-like environment.
- **systemd-nspawn**, **dev containers**: nspawn needs root; dev
  containers are a spec over Docker that a repo would carry, which nit's
  config-not-repo rule rules out as the source of truth.

Incus wins on a machine-like environment, Docker inside, VMs from the
same API, and CoW copies; it loses on needing a root daemon the host
admin sets up.
