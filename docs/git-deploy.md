# Git deploy: builds, shared paths and monorepos

How metrial runs builds, keeps application data across releases, and picks the sites to deploy
when a push reaches a monorepo.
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

## Shared paths

Configure **Shared paths** in the site's Git deploy settings to persist uploads, JSON data or
SQLite across deployments. Enter relative file or directory paths, one per line or separated by
commas. In the CLI, repeat `--shared` to replace the list.

```sh
metrial git connect example.com --url git@github.com:acme/site.git \
  --shared uploads --shared data/app.sqlite
metrial git show example.com
```

The HTTP API takes `shared_paths` on `PUT /api/domains/{id}/git`, and MCP takes the same field
on `git_connect`. Omit it to keep the current list. An empty array, an empty field in the web form,
or `--shared=` in the CLI clears the list for future deployments. Updates appear in the
`git.connect` action log.

A site can configure up to 20 paths, each at most 200 bytes. Paths use letters, digits, dots,
underscores, hyphens and slashes. Use plain relative paths and keep them disjoint. Dot segments,
`.git` segments, duplicates and nested entries are rejected. For example, use either `data` or
`data/app.sqlite` for a given file. Sharing the directory also preserves SQLite sidecar files and
supports apps that replace files with an atomic rename. Limit the paths to data you intend to
expose through the deployed tree, since static files may be served by the site's web server.

The subscription user stores each item under `<subscription home>/shared/<site domain>/<path>`.
For example, `example.com` and `shop.example.com` can each declare `data` and get separate
directories. The top-level `shared` folder is reserved for this storage. A Git publish directory
is relative to the build folder inside the checkout or build workspace, so it can be named
`shared` there. If an existing site's document root is under the top-level `shared` folder,
relocate it before enabling shared paths for the subscription. To bring existing production
data into shared storage, copy it into the site's directory before the first deployment with
shared paths.

For a site without a build command, metrial copies the publish directory into the release and
seeds missing shared items from that copy. For a site with a build command, metrial first copies
the checkout into a temporary workspace. It looks for initial content in the publish directory
if it already exists, then in the site's build folder. It creates the shared links in the build
folder before running the command, so prerendering and other build steps can read the current
data. After the build, the published release gets links at the same paths relative to its root.
The normal rsync safety checks still apply to repository symlinks.

An absent path with no seed starts as an empty directory. To share a standalone file, include
a regular seed file in the repository or create it in shared storage before deploying.
Seeding copies regular files and directories and preserves any existing shared item. Existing
symlinks in a shared target or a path to it are refused. The application can change shared data
during runtime and during builds, and those changes persist even if a build fails.

Rollback uses the selected release's recorded paths to recreate links to the site's current
shared data. Older releases that predate shared path configuration keep their original files.
Pruning releases, clearing the settings, and disconnecting Git leave the shared data in place.
Subscription backups include the contents of `shared/<site domain>` with the home files unless
excluded. After restoring those files, redeploy to recreate the links. For a clone with
renamed domains, move the restored directories to their new domain names before redeploying.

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

**Data the app writes lives outside the release.** Configure [shared paths](#shared-paths)
for app data that must survive the next deploy, such as uploads or content written by an admin
panel.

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
