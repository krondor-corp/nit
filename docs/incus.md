# Workers in containers: Incus and the alternatives

An investigation (KRO-318, started 2026-12-08), not a decision. It asks
whether nit's workers should run in an isolated machine of their own
instead of directly in a worktree on the host, whether
[Incus](https://linuxcontainers.org/incus/) is the thing to do it with,
what that costs, and what building it would mean in nit's code. Nothing
here has been run on a host yet. The facts about Incus and the others
come from their documentation and forums. §11 lists what has to be
tried first.

## 1. In short

What the review asked a worker's environment for (2026-12-08):

1. **Images people define and nit forks**: a development machine,
   described once (in the repo, or in nit's config), copied cheaply per
   worker.
2. **Containers inside: required.** `docker compose up`, `docker build`
   and testcontainers work in a worker as on a laptop.
3. **Its own ports, reachable from outside: a big bonus.** Two workers
   both serve `:3000` without colliding, and a person reaches either
   one, ideally over a tailnet, as a free preview deployment.

The answers, in short:

- **Incus containers meet all three**, on a Linux host, and are the
  recommendation. Each worker is a container copied from a per-repo
  golden instance (a CoW copy on btrfs or ZFS, under a second). Docker
  runs inside with `security.nesting`. Each container has its own IP,
  reachable from the host by name (`<worker>.incus`) and from a tailnet
  through one subnet route, or through a Tailscale node of its own.
- **Wrap worktrees in containers; don't replace them.** The worktree
  stays on the host under `.nit/`. It is mounted into its worker's
  container at the same path, so snapshots, diffs and the TUI keep
  working unchanged. The session stays in the host's multiplexer.
- **Incus can't be vendored in nit.** It is a root daemon (with LXC,
  QEMU and dnsmasq) that the host's admin installs once. nit then needs
  only its user's socket (`incus-user`), never root (§5).
- **A repo's Nix flake is a good image source**: its bins from a dev
  shell, its services from devenv or services-flake. It fits beside an
  OCI image or a setup script (§6).
- **The host must be Linux.** A Mac runs it in a Linux VM (Colima
  has an Incus runtime) or acts only as a client of a Linux box (§9).
- **Managed nit is possible with Incus VMs**, one per tenant, each
  running its own nit. That keeps *one nit, one account* intact, but it
  is a different product from the one the ROADMAP describes (§10).
- **Of the alternatives** (§12), only Incus VMs and Firecracker-style
  microVMs meet all three wants as well. Firecracker needs no root
  daemon, but nit would have to become a VM manager. Rootless Podman,
  Sysbox, dev containers and bubblewrap each miss one of the three.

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
it can do anything the person can (ROADMAP, Known limits). Every worker
shares the host's ports, `/tmp` and services.

## 3. A worker in Incus

```
host (the account)                         container  nit-<repo>-<branch>
──────────────────                         ──────────────────────────────
<repo>/.git            ── disk, same path ──▶ <repo>/.git        (rw)
<repo>/.nit/<branch>   ── disk, same path ──▶ <repo>/.nit/<branch> (rw)
nit binary             ── disk, ro ─────────▶ /usr/local/bin/nit
claude config dir      ── disk ─────────────▶ $CLAUDE_CONFIG_DIR
daemon socket          ── proxy device ─────▶ $NIT_SOCKET
                                               claude, its hooks, docker, services
tmux/rex session:  incus exec nit-… --cwd <worktree> -- sh -c '<line>'
```

- **It still gets a session in the multiplexer.** The session lives in
  the host's Rex or tmux, as now, and its command is wrapped:
  `incus exec <ct> --cwd <worktree> --env … -- sh -c '<line>'`. `send`
  types into `incus exec`'s terminal, which is the agent's; `alive` is
  false when the agent exits, because `incus exec` exits with it;
  `kill` ends both. A person attaches as before, and nit still carries
  no terminal. Further windows (a dev server, a shell) are more
  `incus exec` sessions in the same group.
- **The container is the worker's, for the worker's life.** It is made
  with the worktree (a phase after `check_out`, before `on_create`),
  stopped when its session ends, started again on resume, and deleted
  with the worktree (`Worktree::remove`, and the merged-PR path). One
  container per worktree matches *a worktree has at most one worker*.
- **Mounted at the same absolute paths.** A worktree's `.git` file and
  the repo's `worktrees/<name>/gitdir` hold absolute host paths. So the
  repo's `.git` and the worktree are mounted where they are on the host,
  and git inside and outside agree. The env file, the prompt file and
  `cwd` then need no translating. The repo's `.git` is mounted whole
  and writable (commits, refs and the object store are shared); the
  other worktrees under `.nit/` are not mounted.
- **Ownership by idmapped mounts** (`shift=true` on the disk device: VFS
  idmapping in the kernel, which needs 6.x and ext4, btrfs or xfs, and
  doesn't work on FUSE). The container's user writes files the host
  sees as the account's.
- **The agent's own state** goes in as mounts: the harness's config dir
  (`AgentRun::config_dir`, or `~/.claude`), credentials included,
  writable and shared between workers as it is today. `gh` and git
  identity come from `~/.config/gh` mounted read-only. Narrower
  credentials per worker would be nice, but they are not needed first
  (review, 2026-12-08).
- **Hooks and the `nit` on PATH.** nit mounts its own binary (resolved
  from `/proc/self/exe` at start) read-only at `/usr/local/bin/nit`. That
  also settles the Known limit that hooks may run some other `nit`. It
  must run in the image: a glibc as new as the host's, or a static
  (musl) nit.
- **The daemon's socket.** First cut: an incus `proxy` device that
  forwards a socket in the container to the daemon's, which gives the
  same power as today. Then: a socket per worker
  (`<data>/workers/<id>.sock`), on which a call is that worker's and is
  allowed only hooks, the MCP tools and its own threads. That closes
  *the socket is the boundary* once the worker can't see the main
  socket. It needs procedures to know who calls, so it is its own work.

## 4. Benefits and costs

| | Gains | Costs |
|---|---|---|
| **Isolation** | The agent sees its worktree, the repo's `.git`, and what is mounted: not `~`, `~/.ssh`, other worktrees or other repos. | The repo's `.git` is shared and writable, so an agent can still move another branch's refs. |
| **Ports** | Own network namespace: ports, `localhost` services, `/tmp`, processes. See §7 for reaching them. | |
| **Environment** | The same machine on every host, Docker inside, and services in the image or in compose. | An image per repo to define and keep current (§6). |
| **Cleanup** | Deleting the container takes every process, file and service the agent started. | Two lifecycles to keep in step. A container left behind by a crash must be found (by a `user.nit.worker` key) and removed. |
| **Root** | | Incus is a root daemon that an admin installs once (§5). nit stays off root only through `incus-user`. |
| **Speed** | | A spawn gains a copy and a start: about a second on btrfs or ZFS, much more on the `dir` backend. |
| **Platforms** | | Linux hosts only (§9). |

## 5. Getting Incus onto a host

**nit can't carry Incus inside itself.** Incus is `incusd`, a root
daemon written in Go. It drives LXC (a C library) for containers, QEMU
for VMs, dnsmasq for its bridge's DHCP and DNS, and the kernel's cgroups,
user namespaces and idmapped mounts. It has to own a storage pool and a
network bridge, and it runs as root because creating them and mapping
other users' IDs takes root. None of that can run inside nit's process
or as nit's user. So **the host must have Incus installed**, the same as
it must have git, tmux and Claude Code. What nit can do is make that one
step short and check it.

What a host needs, once, from an admin (root):

1. **The package.** It ships in Debian 13 (`apt install incus`) and in
   Ubuntu 24.04+ (universe; the 6.0 LTS). For newer releases use
   Zabbly's repository, from Incus's maintainer. Arch, Fedora, NixOS
   (`virtualisation.incus.enable`) and others package it too.
2. **Initialise it with a CoW storage pool**: `incus admin init`, with a
   btrfs or ZFS pool (a loop file will do for a start; a real partition
   is faster). The `dir` backend works, but every copy is a full copy.
3. **Let the user in without making them root**: enable the
   `incus-user` service and add the user to the `incus` group. Do not use
   `incus-admin`: that group is root on the host. Each user then gets a
   restricted project of their own (`user-<uid>`).
4. **Open what nit needs in that project**, which restricted projects
   refuse by default: nesting for Docker inside
   (`restricted.containers.nesting=allow`), and disk devices from the
   user's home with `shift` (`restricted.devices.disk.paths`). The exact
   keys for 6.0 LTS against 7.x are to be checked (§11).

That is about ten commands. It belongs with the other host setup the
ROADMAP already plans (Next, 1: *laid down by Ansible, or by a `nit
daemon install`*), as an Ansible role or a script nit prints, since it
needs root and nit never runs as root.

What nit does itself, as the user, through the `incus-user` socket
(Incus's REST API, or the `incus` CLI first, as with tmux and Rex):

- **`nit doctor`** (planned in the ROADMAP) checks the socket answers,
  the project allows nesting and shifted mounts, and the storage pool is
  CoW. Each failure names the command an admin runs.
- **A profile of nit's own** (`nit`): the nesting and syscall
  interception keys, the root disk, and the network. It is written by
  nit and kept current like the hooks are.
- **Images, golden instances, workers' containers, snapshots**: all of
  it under the user's project, labelled as nit's.

Nothing in Incus is per-repo or per-worker setup by hand.

## 6. Images: what a worker's machine is made from

The want: people define a development machine, and nit forks it for each
worker. Incus forks well. `incus copy` of an instance or a snapshot is a
CoW clone on btrfs or ZFS, so the expensive part (toolchains, a filled
package cache, built dependencies) is paid once per repo, not per worker.

**The shape: a golden instance per repo.** nit builds it from the repo's
definition, stops it, snapshots it, and copies each worker from the
snapshot. It is rebuilt when the definition changes (nit can tell from a
hash of the definition's files at the base branch) or on demand
(`nit repo image build`). The worktree is mounted after the copy, so the
golden instance never holds a branch.

**Where the definition comes from**: three sources, one per repo.

| Source | What it is | Good | Less good |
|---|---|---|---|
| **A Nix flake** in the repo | `devShells.default` for the bins; services from [devenv](https://devenv.sh) (`services.postgres.enable = true`) or services-flake (process-compose) | Pinned exactly; the same shell works on the host and in the worker, and in CI; services declared next to the bins | Nix to learn; the first build is slow without a binary cache |
| **An OCI image** (a registry ref or a `Dockerfile` in the repo) | Incus launches OCI images directly (since 6.3), or nit builds the Dockerfile | Everyone knows Dockerfiles; reuses a repo's existing image | OCI images are made to run one process, so a full dev machine needs an init system added |
| **A setup script** on a distro image | `images:debian/13` and a script run once in it | Nothing new to learn | Not reproducible: two builds a month apart differ |

**On Nix specifically (asked in review):** yes, and it fits best. A repo
with a `flake.nix` (or `devenv.nix`) already says which bins it needs
and, with devenv or services-flake, which services run. For nit:

- **The golden instance** is a distro image with Nix installed, in which
  nit runs `nix develop --command true` (or `devenv shell true`) once.
  That fills the instance's `/nix/store`, and every worker's copy shares
  it by CoW. A host-wide binary cache (or the host's own store, mounted
  read-only as a substituter) keeps rebuilds fast.
- **The agent runs inside the dev shell**: the session line becomes
  `incus exec … -- nix develop --command sh -c '<line>'`, or a direnv
  `.envrc` does it. The agent then has the repo's exact bins.
- **Services** (`devenv up`, or `process-compose`) run in a second
  session in the worker's group, so a person sees their logs. Their ports
  are the worker's own (§7), so every worker can run its own Postgres
  on 5432.
- **Without containers** the same flake still gives the host path the
  right bins, but not separate ports. That is a cheap first step that
  doesn't depend on Incus.

**nit's rule that nothing is read from a repo** (2026-11-30) stands in
the same way as for `on_create`: the config says which source a repo
uses (`image = { flake = "." }`), and the repo's files are its code,
run as its code. nit reads no settings from the repo.

## 7. Reaching a worker's services

Each worker has its own network namespace and its own address on the
host's Incus bridge (`incusbr0`). nit doesn't need to set up namespaces
itself, because Incus already gives each container one. What nit adds is
the address and a few ways to reach it:

1. **From the host, by name.** The bridge is routed to the host, so the
   container's IP answers directly. Incus's dnsmasq names every instance
   `<name>.incus`. One `resolvectl` line (or a systemd-resolved drop-in)
   sends `~incus` lookups to the bridge, and then
   `http://nit-web-kro-318.incus:3000` works from the host's browser.
   nit shows the address on the worker's card in the TUI and in `nit
   worker ls`.
2. **A fixed host port**, when something expects `localhost`: a `proxy`
   device (`listen=tcp:127.0.0.1:13000 connect=tcp:127.0.0.1:3000`),
   added and removed by nit on request (`nit worker forward 3000`).
3. **From a tailnet: the host as subnet router.** The host's Tailscale
   advertises the bridge's subnet (`--advertise-routes=10.x.y.0/24`),
   plus split DNS for `incus` pointing at the host. Then every worker on
   that host is reachable from any device on the tailnet, by name, with
   nothing per worker. One-time setup and the least moving parts.
4. **From a tailnet: a node per worker.** Each worker runs `tailscaled`
   (in its image) and joins with an ephemeral, tagged auth key that nit
   holds (a key file in the config, like Linear's). It then shows up as
   `kro-318-web.<tailnet>.ts.net`, and `tailscale serve` gives it HTTPS.
   This is the **preview deployment for free**: a link a reviewer opens
   from their phone, gone when the worker is (ephemeral nodes remove
   themselves). It costs a key to manage and a Tailscale node per live
   worker.

Start with 1 and 3. Add 4 once previews are wanted per worker, with a
link in the PR's thread.

## 8. Containers inside a worker

Required (review, 2026-12-08). In an Incus container:

- **Docker or Podman inside**: `security.nesting=true`, plus
  `security.syscalls.intercept.mknod=true` and
  `security.syscalls.intercept.setxattr=true` so an unprivileged
  container can unpack images. Docker's `overlay2` works on a btrfs, ZFS
  or ext4 root with current kernels; elsewhere it falls back to `vfs`,
  which is slow and large. Rootless Podman inside works too, and needs a
  large enough subuid range in the container's idmap.
- **Known breakage**: Docker inside Incus broke in November 2025, when a
  runc update tripped AppArmor. It is fixable, but it means pinning and
  testing Docker in the images. Docker *on the host* breaks Incus's
  networking unless its `DOCKER-USER` chain lets the bridge through.
- **Incus inside Incus: not supported** (review, 2026-12-08). Docker
  covers what developers expect.
- **An Incus VM instead of a container** (`incus launch --vm`, same API):
  nesting is ordinary there, because a VM has its own kernel. Isolation
  is stronger, and mounts go over virtiofs. It is slower to start and
  heavier, and worth a per-repo `isolation = "incus-vm"` for repos that
  need privileged Docker or kernel modules.

## 9. Platforms

**The machine running Incus must be Linux.** Incus's server is Linux
only. Its client (`incus`) runs on macOS and Windows, but it only talks
to a Linux server. For nit the worktrees are mounted into the
containers, so the machine running nit's daemon is the machine running
Incus. **The host is Linux; a person's own machine can be anything**:

- **Workers on a Linux box (a desktop, a server, a cloud VM)**, and the
  person's Mac or laptop is a client: `ssh` in, `nit` (the TUI) there,
  attach to sessions there, previews over the tailnet (§7). This fits the
  ROADMAP's direction (hosts that run work), and it is what the
  review called "fine".
- **On a Mac, inside a Linux VM.** Colima runs Incus in a VM
  (`colima start --runtime incus`). Running nit's daemon, the repos and
  the worktrees *inside* that VM works. Running nit on macOS with
  worktrees on macOS doesn't work well: every mount would go Mac →
  virtiofs → VM → container, which is slow for git and `node_modules`.
  So on a Mac, nit lives in the VM and the Mac attaches to it, as with a
  remote box.
- **No isolation** stays a choice on every platform, and it is today's
  behaviour.

## 10. Managed nit (asked in review)

*Could this run nit for external users, on one machine or a swarm of
them?* Technically yes, and Incus is good at the parts it needs:

- **Isolation between tenants needs VMs, not containers.** Containers
  share the host's kernel, which is not a boundary against people who
  don't trust each other. An Incus VM per tenant is.
- **One VM per tenant running its own nit keeps nit's model.** Inside
  its VM a tenant is one OS account with one nit, its own credentials
  and its own checkouts, which is exactly what nit is now. Their workers
  are containers inside their VM (nesting is ordinary in a VM). nit
  itself barely changes.
- **Many machines**: Incus clustering puts VMs on cluster members,
  moves them, and applies project limits (CPU, memory, disk, instance
  counts) per tenant.
- **What is missing is everything around it**: signing tenants up,
  creating their VM and its credentials (Claude, GitHub, Linear),
  reaching their nit from outside (today the socket is the only way in;
  the ROADMAP keeps HTTP over a port open for this), billing and
  backups.

This contradicts the ROADMAP's *Not doing: accounts; a shared server*,
so it is a product decision, not an engineering one. The useful finding
is that it would not change nit's core: the VM is the account.

## 11. Before deciding

Try by hand on a Linux host, as a non-admin user on `incus-user`:

1. A container with the repo's `.git` and one worktree mounted at their
   host paths with `shift=true`: commit inside, see it outside, files
   owned by the account.
2. Claude Code inside with the account's config dir mounted: logs in,
   the trust prompt, hooks reaching the daemon through a `proxy` device,
   MCP tools working.
3. The session in tmux on the host running `incus exec`: `send` types
   into it, `alive` turns false when Claude exits, `--resume` works.
4. Docker inside with nesting: `hello-world`, a compose file with a
   database, testcontainers from a Rust or Node test.
5. A golden instance from a devenv flake (bins and Postgres), copied:
   time the copy and first start on btrfs and on `dir`.
6. `<name>.incus` from the host's browser; the bridge advertised as a
   subnet route and opened from a phone on the tailnet; one worker with
   its own ephemeral node and `tailscale serve`.
7. What the default `incus-user` project refuses (nesting, `shift`,
   proxy devices, disk paths outside `$HOME`), and the commands an admin
   runs to open it.

If 1–4 hold, build §13 steps 1–6. If 4 fails on `incus-user`, try the
VM variant before anything else.

## 12. The options, against the three wants

Each option is judged on: **images** (people define them, nit forks
them cheaply); **inside** (containers inside: required); **ports** (its
own, reachable, a tailnet: a bonus); **root** (what the host must give);
**Mac** (can the host be a Mac); **for nit** (how much nit must build).

| Option | Images | Inside | Ports | Root | Mac | For nit |
|---|---|---|---|---|---|---|
| **Incus containers** | ✓ golden instance + CoW copy; OCI, flake or script | ✓ nesting (unprivileged; has broken once) | ✓ own IP, `.incus` names, subnet route or a node each | Admin installs once; nit uses `incus-user` | In a Linux VM only | Small: a wrapper and a lifecycle |
| **Incus VMs** | ✓ same | ✓✓ ordinary | ✓ same | Same | In a VM, M3+ for nested VMs | Same as containers, plus virtiofs |
| **Firecracker / Cloud Hypervisor**, run by nit | ✓ rootfs images; snapshot and restore can even fork a *running* VM | ✓✓ ordinary | ✓ a tap device each; nit does the networking | Only `/dev/kvm` (the `kvm` group); tap devices need setup once | No | Large: nit becomes a VM manager (images, networking, mounts over virtiofs) |
| **libkrun / krunvm** | ✓ from OCI images | ? not established | Partly: port maps, not an own address | None on Linux beyond KVM | ✓ Hypervisor.framework | Medium; young, few users |
| **Rootless Podman** (with pasta networking) | ✓ OCI images, no CoW fork of a running one | Partly: Podman in Podman works with care; Docker in it doesn't | ✓ own netns; ports by mapping | None | Via `podman machine` (a VM) | Small–medium |
| **Docker + Sysbox** | ✓ OCI images | ✓ Docker inside, unprivileged | ✓ own netns; port maps | Docker and Sysbox installed as root | No (Docker Desktop has it, closed) | Small–medium |
| **Dev containers / DevPod** | ✓ `devcontainer.json`, from the repo | ✓ via a Docker socket (not isolated) or DinD | ✓ forwarding built in | Docker | ✓ | Medium; it brings its own model of a workspace |
| **Nix only** (devenv on the host) | ✓ flake | ✗ shares the host's Docker | ✗ shared ports | None | ✓ | Small |
| **bubblewrap / Landlock** | ✗ the host's environment | ✗ | ✗ (blocks only) | None | ✗ (Seatbelt on Mac) | Small |
| **Hosted sandboxes** (e2b, Daytona, Modal) | ✓ | ✓ mostly | ✓ preview URLs built in | n/a | n/a | Medium; work and code leave the machine, against *one nit, the account's own* |

**Reading it.** Incus (containers first, VMs where needed) is the only
option that meets all three wants without nit becoming a VM manager. Its
cost is a root daemon an admin installs once. Firecracker meets them as
well, needs less of the host, and forks running machines, but nit would
own images, networking and mounts: worth it only for managed nit at
scale. Docker with Sysbox is the nearest alternative for a host that
already runs Docker. A Nix flake is worth having whichever is chosen,
since it is the same environment on the host, in any of these, and in
CI.

## 13. What building it would mean

Small, because the seams are already there:

1. **Config** (`nit-core/src/config/pickup.rs`, `RepoConfig`):
   ```toml
   [repos.web]
   isolation = "incus"            # or "incus-vm"; default: none
   [repos.web.image]
   flake = "."                    # or: oci = "ghcr.io/…", dockerfile = "…",
                                  #     from = "images:debian/13" + setup = "…"
   mounts = ["~/.cargo/registry"]
   ports = [3000]                 # shown and forwardable; services named in the flake
   ```
   Everything is under `nit config`, as the rules say.
2. **A type for it**: `nit-server/src/isolation/` with an `Isolation`
   (none, incus) whose operations are `image(repo)` (build or reuse the
   golden instance), `make(worktree)`, `wrap(line) -> line`, `start`,
   `stop`, `address`, `forward(port)`, `remove`, and `orphans()`. It talks
   to Incus through its CLI with a timeout (as `mux::run` does) or its
   REST API on the `incus-user` socket.
3. **Setup** (`worktrees/setup.rs`): a phase `Container` between the
   checkout and `on_create`, which then runs through `wrap`. Its failure
   is recorded and kept like any phase's.
4. **Start** (`start_agent`): `files.line(...)` wrapped before `Launch`;
   the env file's `NIT_SOCKET` is the socket as the container sees it.
5. **Remove** (`Worktree::remove`, the merged-PR path, `nit repo prune`):
   the container is deleted with the worktree, and a pass removes
   containers labelled as nit's whose worktree is gone.
6. **Showing it**: the worker's address and ports in `worktree_ls` and
   on its card in the TUI; `nit doctor` checking the host (§5).
7. **Tests**: a stand-in `Isolation` (as `mux::Memory` is for the
   multiplexer) for the server tests, and the playground for the real
   thing.

Later, and separate: the per-worker socket (§3), a Tailscale node per
worker (§7), the VM variant, and narrower credentials.
