# Git deploy: builds and monorepos

How metrial runs build commands of git-deployed sites (and container image builds) without
letting them take the server down, and how a push to a monorepo picks the sites it concerns.
The connection, deploy, rollback and webhook API are in the [README](../README.md) (section *Git deploy*).

## Builds

### Each build in its own capped unit

On a server (systemd mode) the build command of a deployment does not run inside the
`metrial-helper` service itself. The helper starts it with `systemd-run` as a transient unit
`metrial-deploy-<site>-<deployment>.service` under the subscription's slice
(`metrial-m<id>.slice`), as the subscription user, with:

- `MemoryMax=<build memory>`, `MemorySwapMax=0`, no `MemoryHigh` (throttling below the cap
  lets a runaway build crawl just under it until the timeout instead of dying at once);
- `CPUWeight=20`, `IOWeight=20`, `Nice=10` (serving sites win under load);
- a sandbox (`NoNewPrivileges`, `ProtectSystem`, `ProtectHome`,
  `PrivateTmp`, `PrivateDevices`, kernel/cgroup protections), `RuntimeMaxSec` = the build
  timeout + 30 s.

Output streams into the deployment log (`--pipe --wait`). While the unit runs, the
helper reads its cgroup (`memory.peak`, `memory.events`), so the panel knows the build's peak and
whether the kernel killed it for memory. Over the cap only that build dies; the live release
stays, and the deployment fails with

    build ran out of memory: peak 2 GB, limit 2 GB; raise this site's build memory (...)

(`build_oom`, `build_peak_mb`, `build_memory_mb` on the deployment; `metrial deployment show`
prints them, the UI marks the deployment *Out of memory*). An out-of-memory kill below the
build's own cap (the subscription's slice or the server ran short while other builds ran) is
retried once with the build's full cap reserved in the queue.

Container image builds (`metrial-build-<site>.service`) get the same limits and go through the
same queue.

**Build memory** of a site: `metrial build memory <domain> <MB|default>` (admins; UI: the
site's git section; MCP `build_memory`; action `build.memory`). Default: the panel setting
`build_memory_default_mb`, else half the server's RAM clamped to 512–4096 MB; never more than
the plan's memory limit or the server's RAM. It is separate from the runtime limits of the
site's app. `metrial build show <domain>` (MCP `build_show`) prints the setting, the effective
cap, the learned peak and what the queue expects.

### Server-wide, memory-aware build queue

Every build waits in `build_jobs` (shared by the web panel and CLI runs; rows are kept alive
by a heartbeat and dropped 60 s after their process died). A build starts when

1. fewer than `build_concurrency` builds run on the server (default: half the cores, at most
   one per 4 GB of RAM, at least 1);
2. its subscription runs fewer than `build_concurrency_subscription` (default 2);
3. its repository's package store is warm: the first build of a burst of one repository runs
   alone, the other sites follow once it finished (they then reuse the store);
4. `MemAvailable` minus `build_memory_reserve_mb` (default 10 % of RAM, at least 1 GB) minus
   what running builds may still grow into covers the build's expected peak. When the first
   build in line does not fit, the ones behind it wait too (no starving a big build); with
   nothing running a build always starts, its own cap protects the server.

The expected peak is learned per site: the highest peak of its builds (up at once, down
slowly: 70 % old, 30 % new) plus 15 % and 64 MB, at most the cap; the cap until the first
build. Order is fair across subscriptions, then first come first served.

Waiting deployments show their place and reason: *waiting for memory (needs 2.3 GB, 1.1 GB
free), position 3* (`queue_position`, `queue_reason` = `slots` | `subscription` | `group` |
`memory` | `queue`, `queue_need_mb`, `queue_free_mb` on deployments). `metrial build queue`,
MCP `build_queue`, `GET /api/builds` and *Settings › Builds* show running builds (memory now,
expected, cap) and the waiting ones.

Settings (`metrial settings set <key> <value>`, *Settings › Builds*): `build_concurrency`,
`build_concurrency_subscription`, `build_memory_reserve_mb`, `build_memory_default_mb`.

### Shared package store

Builds get `npm_config_store_dir` (pnpm), `npm_config_cache`, `YARN_CACHE_FOLDER`,
`COREPACK_HOME` and `BUN_INSTALL_CACHE_DIR` pointing into `/var/lib/metrial/cache/<user>`
(`0700`, owned by the subscription user; `METRIAL_BUILD_CACHE_DIR` moves the root). All sites
of a subscription, so all sites of one repository, share one pnpm store and download each
package once. A build variable of the same name overrides it. Removing the subscription
removes its cache.

## Monorepos: which sites a push deploys

Without more information a site deploys when a pushed file lies in its subdirectory or one of
its watch paths. For a site that is a package of a pnpm workspace (`pnpm-workspace.yaml`) or
an npm/yarn workspace (`workspaces` in the root `package.json`), each successful deployment
also records its **workspace dependencies**: the packages its `package.json` depends on with
`workspace:` (npm/yarn: any workspace package name), followed transitively. Read from the
working copy by the helper: manifests only, no symlinks followed, at most 500 packages.

With that graph a push deploys the site when a changed file lies in

- the site's folder,
- one of its dependency packages,
- a root file: `package.json`, `pnpm-lock.yaml`, `pnpm-workspace.yaml`, `.pnpmfile.cjs`,
  `.npmrc`, `package-lock.json`, `npm-shrinkwrap.json`, `yarn.lock`, `.yarnrc.yml`,
  `.yarn/patches/`, `bun.lock(b)`, `.nvmrc`, `.node-version`, `patches/`,
- a watch path that is not a package folder (or contains or lies in one): `packages` in the
  watch list does not mean "every package", while `assets` matches the folder `assets`.

Until the first successful deployment, or when the graph cannot be read, the watch paths
decide. A push without a file list (force push, cut-off list) deploys every site.

Why a push deployed or skipped a site is stored: `metrial git show <domain>` (*last push*,
*workspace deps*), the site's git section in the UI, and on the deployment
(`trigger_reason`, *triggered by*). A push for a site whose deployment is still queued is
built by that deployment (it fetches when its slot comes); one that arrives while a deployment
runs marks the site to deploy again right after.

## Node apps: things that bite

Checklist for a git-deployed node site (Next.js and similar). Each item has broken a real
deployment.

**Lock file.** `npm ci` refuses a `package-lock.json` that is out of sync with `package.json`,
which also happens when the lock was written by a different npm major (typical error:
`Missing: @emnapi/runtime from lock file`). Fix the lock (`npm install` with the server's npm,
commit it), or build with `npm install --no-audit --no-fund && npm run build`.

**Bind to loopback.** The app runs sandboxed and cannot list network interfaces. `next start`
without a host binds to every interface and then crashes in `os.networkInterfaces()`
(`uv_interface_addresses ... error 97`); the port stays open but requests hang. Start it with
the host and the port metrial assigns:

    node node_modules/next/dist/bin/next start -H 127.0.0.1 -p "$PORT"

(`HOSTNAME` is only read by Next's standalone `server.js`.)

**Data the app writes lives outside the release.** Every deployment is a fresh copy of the
repository in `.deploy/<site>/releases/<id>`, and `httpdocs` switches to it. Anything the app
writes into its own tree (an admin panel's JSON content, uploads, form submissions) is gone
after the next deploy. Keep it in a folder of the subscription home and link it in:

- The release is copied with `rsync --safe-links`, so links that point outside the repository
  are dropped. Create them when the app starts, not only in the build: make the site command a
  small script in the subscription home that links the folders into the working directory and
  then `exec`s the server.
- If pages are prerendered from that data, link it in the build command too, so the build
  reads the live data and not the copy in the repository.
- Seed the folder from the repository once and never overwrite it (`cp -rn`); after go-live the
  live data, not git, is the source.
- Never place it under `httpdocs` or another path nginx can serve: form submissions often hold
  personal data.

**Files added at runtime are not served from `public/`.** `next start` only serves files that
were in `public/` when it started, so an image uploaded after that returns 404. Serve uploads
through a route that reads them from disk (and validates the folder and file name), or restart
the app after an upload.

**Build memory.** A Next.js build needs about 1 GB; check the peak in `metrial deployment show`
and raise it with `metrial build memory <domain> <MB>` when it sits at the cap.

## Tuning a large server

Nothing is required: limits derive from the server. On a large shared server consider:

    metrial settings set build_concurrency 3
    metrial build memory <heavy site> 3072

and check `metrial build queue` during a burst of pushes.
