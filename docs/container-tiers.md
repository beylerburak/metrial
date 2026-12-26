# Container capability tiers

Containers can run demanding workloads (VPN sidecars, FUSE, nested sandboxes) without breaking
tenant isolation. Code: `src/hosting/container/tier.rs` (rules, seccomp profile), `src/core/tiers.rs`
(subscription ceiling), `hosting::compose::parse` (what a compose file asks for).

## Model

Every container (site runtime `container`, every service of a compose stack) has a **needed
tier**, computed from what it asks for. The subscription has a **ceiling**: its own tier, else its
plan's. Anything above the ceiling is refused with a message naming the key and the tier
(`service ts: devices /dev/net/tun:/dev/net/tun needs the extended container tier (this
subscription: standard)`). Each service gets only what it asked for: in an extended stack, a
service that asks for nothing extra still runs with Podman's defaults.

| Tier | Who | Runs as | What it adds |
|---|---|---|---|
| `standard` | every plan (default) | rootless, the subscription user `m<id>` | Podman's defaults: the distribution's seccomp profile, masked `/proc`/`/sys`, capability allowlist (AUDIT_WRITE, CHOWN, DAC_OVERRIDE, FOWNER, FSETID, KILL, MKNOD, NET_ADMIN, NET_BIND_SERVICE, NET_RAW, SETFCAP, SETGID, SETPCAP, SETUID) |
| `extended` | per plan (`plan create --container-tier extended`), so customers can have it; or per subscription by an admin | rootless, `m<id>`, same user namespace | devices `/dev/net/tun`, `/dev/fuse`; capabilities SYS_ADMIN, SYS_CHROOT, SYS_PTRACE; `systempaths=unconfined` (unmasked `/proc`/`/sys`); `label=disable`; ulimits within the plan; metrial's seccomp profile (nested sandboxes); never `unconfined` |
| `trusted` | only subscriptions without a customer (platform-owned), only set by an admin, only on servers with `METRIAL_CONTAINERS_TRUSTED=1` | rootless, or rootful with `x-metrial: {rootful: true}` | any capability, any host device, `privileged`, `seccomp=unconfined`, AppArmor profiles (rootful), ulimits without a ceiling |

### Why extended is safe for customers

Everything extended allows is bounded by what the Linux user `m<id>` could already do in a
shell, plus its own subordinate id block:

- **Rootless stays rootless.** The container's uid 0 is `m<id>` on the host (`/proc/self/uid_map`:
  `0 <uid> 1`), other uids map to the user's subordinate block. Units run with `User=m<id>` in the
  subscription's slice, so CPU, memory and task limits still apply.
- **Capabilities are namespaced.** The kernel checks each capability against the user namespace
  that owns the object (`ns_capable`):
  - `NET_ADMIN`, `NET_RAW` (already standard): the pod's own network namespace (routes,
    iptables/nftables, TUN interfaces) — the host's network is another namespace.
  - `SYS_ADMIN`: mounts of filesystems that allow user-namespace mounts (tmpfs, proc, overlay,
    FUSE), `sethostname` in the container's UTS namespace, `setns` into its own namespaces.
    Host-wide `SYS_ADMIN` operations (swap, quotas, most device ioctls, module-related calls)
    check the initial namespace and fail. Same as `unshare -Urm` in a shell.
  - `SYS_PTRACE`: processes of the same container only.
  - `SYS_CHROOT`: Podman's default anyway; listed so it can come back after `cap_drop: [ALL]`.
  - Left out: `SYS_MODULE`, `SYS_RAWIO`, `SYS_TIME`, `SYS_BOOT`, `SYSLOG`, `MAC_*`, `BPF`,
    `PERFMON`, `DAC_READ_SEARCH` (host-wide, or an escape surface like `open_by_handle_at`), and
    `IPC_LOCK`, `SYS_NICE`, `SYS_RESOURCE` (checked against the initial namespace, so they would
    only look granted). They are `trusted`.
- **Devices.** `/dev/net/tun` and `/dev/fuse` are `0666` on every Linux host: any user may open
  them. A TUN interface is created in the pod's network namespace; a FUSE mount needs
  `SYS_ADMIN` in the container's user namespace (or a nested `unshare -Urm`). Any other device is
  `trusted`. A device mapped to another path is `trusted` too.
- **Unmasked paths.** Podman masks `/proc/kcore`, `/proc/keys`, `/proc/timer_list`,
  `/proc/sched_debug`, `/sys/firmware`, ... and makes `/proc/sys`, `/proc/sysrq-trigger` read-only.
  Rootless, every one of these is still checked against the host uid `m<id>`: root-only files
  stay unreadable, `/proc/sys` writes outside the container's own namespaces fail. Unmasking is
  what nested Podman (`/proc/sys/net/...` of its own network namespace) and sandboxes that mount a
  fresh `/proc` need.
- **Seccomp.** metrial's profile (`render_seccomp`, written by the helper to
  `<METRIAL_CONTAINERS_DIR>/seccomp-extended.json`, `0644 root`) is Podman's default profile
  (containers-common 0.62, embedded so every distribution gets the same rules) with the nested
  sandbox syscalls allowed for everyone — `clone`/`clone3`/`unshare` with namespace flags,
  `setns`, `mount`, `umount2`, `pivot_root`, the new mount API, `keyctl`/`add_key`/`request_key` —
  and `kexec_*`, `*_module`, `open_by_handle_at`, `reboot`, `swapon/off` denied under every
  condition. Default action stays `ERRNO`. A service gets it when its compose file names any
  seccomp profile (the file's profile is replaced, with a warning), or when it uses `SYS_ADMIN`
  or `/dev/fuse`. `seccomp=unconfined` is `trusted` only.
- **AppArmor.** Rootless Podman applies no AppArmor profile of its own; the host's confinement of
  the user applies. `apparmor=<profile>` in an extended stack is ignored with a warning; a
  rootful trusted stack passes it to Podman.
- **ulimits** (`nofile`, `nproc`, `core`, `memlock`, `stack`): extended caps them at 65536 open
  files, the plan's task limit (`nproc`) and the plan's memory (`memlock`), 1 GiB for the rest; the
  unit gets the matching `Limit*=` so rootless Podman can set them. `-1` (unlimited) is trusted.

### Why trusted needs three keys

`trusted` gives a container what root has. It needs:

1. a subscription without a customer (core refuses it, and the database has
   `CHECK (container_tier IS DISTINCT FROM 'trusted' OR customer_id IS NULL)`; giving a trusted
   subscription to a customer is refused),
2. an admin setting it (`subscription.container_tier` in the action log), and
3. the server's own opt-in: `METRIAL_CONTAINERS_TRUSTED=1` in `/etc/metrial/metrial.env`
   (`install.sh --trusted-containers`). The helper refuses every trusted wire without it, so the
   panel's word alone (or a compromised web process) never gets a container more than the user
   has. With it, a panel admin can run root containers: enable it only on servers you run alone.

### Only admins write on a trusted subscription

Whoever can change a trusted subscription is root on the server, so on a trusted subscription only
admins write, on every surface (UI, API, CLI and MCP, API tokens included) and by any id that leads
to it (domain, database, mailbox, backup, stack, cron job, deployment, monitor). It is checked in
one place, `core::access::check`. Staff keep the status reads (`access::view`), with secrets
removed: environment values, compose files, commands, webhook addresses and build logs (in the
activity log too: commands and error texts of its entries are not shown to them). Reads that
would give write access or show contents (file contents, logs, backup downloads, terminal) are
refused. Automatic work (webhooks, timers) keeps running.

**What was there before stays.** SSH keys and passwords, repositories with auto deploy, cron jobs,
apps, stacks, databases, mailboxes and deployments set up earlier keep working, as do files,
running processes (open SSH sessions too) and secrets already read. Nothing is revoked, because
files and code cannot be cleaned by the panel and a partial revoke would only look safe. Marking a
subscription trusted therefore needs a confirmation that lists what stays (UI dialog, `--yes`,
`confirm`); check it, especially on a subscription staff have worked on. Temporary web database
logins are dropped at that moment, and open terminals close at their next check.

Rootful stacks (`x-metrial: {rootful: true}`, top level of the compose file) run their units as
root in the subscription's slice with their own storage `<METRIAL_CONTAINERS_DIR>/rootful/<user>`
(`0700 root`, removed with the subscription) and Podman's bridge network (netavark). Files they
write into volumes belong to root. Because root runs these units, the volumes, env files, build
contexts and Dockerfiles they take from the home must be plain files and folders: a symlink
anywhere in such a path makes the start fail, and env files and Dockerfiles are at most 1 MiB
([how](privilege-separation.md#root-never-opens-a-path-a-customer-can-influence)). Root's Podman
reads no settings or registry logins from the home, and a `Dockerfile.in` is not preprocessed.

### Named volumes

Volumes are folders of the home (`stacks/<name>/volumes/<volume>`). As in Compose, an empty named
volume is filled from the image first: the image's content and owner at the mount target are
copied in (`podman unshare`, in the user's namespace), so an image that runs as uid 10001 can
write to `/data`. This holds for every tier.

## Surfaces

| | UI | CLI | MCP | API | Action |
|---|---|---|---|---|---|
| Plan tier | plan form | `plan create/update --container-tier standard\|extended` | `plan_create`/`plan_update` `container_tier` | `container_tier` in the plan body | `plan.create`, `plan.update` |
| Subscription tier | subscription overview, "Containers" | `subscription container-tier <sub> standard\|extended\|trusted\|plan [--yes]` | `subscription_container_tier` `confirm` | `PUT /api/subscriptions/:id/container-tier {tier, confirm}`; `GET` lists what stays | `subscription.container_tier` |
| Container site | container settings: capabilities, devices, unmask | `app set --cap-add .. --devices .. --unmask on` | `app_set` `container.cap_add/devices/unmask` | `PUT /api/domains/:id/app` | `app.set` |
| Stack | tier badge (needed vs subscription), per service | `stack show`/`stack check` print `tier:` | `stack_show`/`stack_check` `tier`, `container_tier` | `tier`, `rootful`, `container_tier` | `stack.*` |

Lowering a plan's or a subscription's tier (and moving a subscription to a plan with a lower
tier) is refused while a stack or container of the subscription needs more, naming them.

## Example workloads

### VPN sidecar with a kernel TUN device

A stack where one service (`vpn`) runs a VPN client and others share its network with
`network_mode: service:vpn` needs the `extended` tier: `vpn` gets `/dev/net/tun` and `NET_ADMIN`,
creates a kernel interface in the pod's network namespace, and the other services' traffic takes
the VPN exactly as it would on a plain Docker host. Everything runs as `m<id>` (an image that
runs as root inside runs as `m<id>` on the host).

```yaml
services:
  vpn:
    image: example/vpn-client
    devices: ["/dev/net/tun:/dev/net/tun"]
    cap_add: [NET_ADMIN]
    volumes: ["vpn-state:/var/lib/vpn"]
  app:
    image: example/app
    network_mode: service:vpn
volumes:
  vpn-state:
```

```sh
metrial subscription create app.example.com --plan <plan>      # no --customer: platform-owned
metrial subscription container-tier app.example.com extended
metrial stack create app.example.com vpnapp --file docker-compose.yml \
  --env-file /root/vpnapp.env --secret VPN_AUTH_KEY
```

When moving existing state into a stack, stop the old deployment first (a VPN node key must never
run twice), copy each volume into `stacks/<name>/volumes/<volume>`, and `chown -R` the stack folder
to the subscription user (root in the container is `m<id>` on the host).

### Sandbox runner

A service that runs untrusted code in nested sandboxes (bubblewrap, `unshare`) works in
`extended`: `cap_drop: [ALL]` with `cap_add`, `security_opt` with a seccomp file (replaced by
metrial's extended profile, which allows what nested sandboxes need), `systempaths=unconfined`,
`ulimits`, `cpus`, `mem_limit`, `pids_limit` and shared named volumes keep working. Things that
are about host paths rather than tiers need adjusting for any stack:

- host bind mounts (`/opt/app/data:/data`) become named volumes or paths relative to the stack
  folder (`./secrets:/run/secrets:ro`); files that must belong to a container uid are fixed with
  `podman unshare chown`;
- a fixed subnet under `networks:` is ignored with a warning;
- `ports: 127.0.0.1:7420:7420` is ignored: publish with `stack expose <stack> <domain> --service
  <name> --port <port>`;
- an application's "trusted proxy" setting must name the address nginx's connections arrive from
  through the pod's published port. That depends on the rootless network backend (`metrial
  doctor`, check `containers.network`): with **slirp4netns** it is `10.0.2.100`, with **pasta**
  the server's own primary IPv4 address; never `127.0.0.1`.

Nothing here needs root, so it does not need `trusted`.

## Server notes

- **Rootless network backend** (`src/hosting/container/network.rs`): every rootless `pod create`,
  `run` and `build` gets `--network pasta` or `--network slirp4netns`, chosen per host by
  `METRIAL_CONTAINER_NETWORK` in `/etc/metrial/metrial.env` (`auto` default, `pasta`,
  `slirp4netns`). `auto` uses pasta unless AppArmor is on and a `pasta` profile is loaded in
  enforce mode: Debian 13's `/etc/apparmor.d/usr.bin.pasta` only lets pasta open network
  namespaces under `/run/user/<uid>`, while metrial's runtime folders are
  `/run/metrial-containers/<user>` (pasta fails with "Couldn't open network namespace ...:
  Permission denied"). metrial never edits that package-owned profile. On Podman 4.3 (Debian 12),
  which has no pasta support, `auto` is slirp4netns and builds get `--network private` (the same
  backend; that `build` takes no backend names). Ports, `network_mode:
  service:` (one pod network) and a TUN device in the pod work with both. Rootful (trusted) stacks
  keep Podman's bridge network. Units carry the backend; every `metrial stack up|restart|update` and
  `metrial app set` re-renders them. `install.sh --containers` installs and checks
  slirp4netns. With slirp4netns the host side of a published port is Podman's `rootlessport`
  (with `slirp4netns`) in the pod unit (`metrial-stack-<id>.service`, oneshot, stays active) or
  the site's app unit, so it lives as long as the pod or container and survives a restart of a
  single service.

- **Restart policy of stack services** (`Restart` in `src/hosting/compose/mod.rs`): each service
  is a systemd unit, so `restart:` maps to `Restart=`. A service **without** a `restart:` key
  restarts on failure (a one-off OOM kill or crash comes back by itself; systemd's
  `on-failure` also covers result `oom-kill`). Explicit values: `no` -> `Restart=no`; `always` and
  `unless-stopped` -> `Restart=always` (a `stack down` stops the unit, and systemd never restarts a
  stopped unit, so the two are the same; both stay distinct for display); `on-failure` ->
  `Restart=on-failure`; `on-failure:N` -> `Restart=on-failure` with `StartLimitBurst=N`. All use
  `RestartSec=5s`, `StartLimitIntervalSec=300` and `StartLimitBurst=10` (unless `N`): a service
  that dies at once is tried 10 times (about a minute), then stays `failed` instead of hammering,
  while kills minutes apart always restart. `metrial stack show` (text, `--json`), MCP
  `stack_show`, the API and the stack page show the policy per service (`on-failure (default)`
  when the file has no key). Site units (node app, extra processes, site containers) already use
  `Restart=on-failure`, `RestartSec=2s`, 10 starts per 60 s.
  Only the compose file is stored, not the rendered units: every `stack up|restart|update|
  rebuild|pull`, a git redeploy and a suspend/resume parse the stored file again and re-render the
  units. After a panel upgrade that changes unit rendering, run `metrial stack restart
  <sub>/<name>` for stacks that should pick it up. Accepted wire values: `no`, `always`,
  `on_failure`, `unless_stopped`, `{"on_failure_max": N}` and `unset`.
- `install.sh --containers` loads `tun` and `fuse`; `--trusted-containers` also installs netavark
  and aardvark-dns and sets `METRIAL_CONTAINERS_TRUSTED=1` (a re-run keeps it).
- Ubuntu 24.04 restricts unprivileged user namespaces with AppArmor
  (`kernel.apparmor_restrict_unprivileged_userns=1`); `metrial doctor` warns. Nested sandboxes
  in extended containers need that off (or a profile), as rootless Podman itself does.
- iptables inside a pod needs the nf_tables modules loaded on the host (metrial's firewall loads
  them; otherwise `modprobe nf_tables`).
