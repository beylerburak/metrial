//! Units of a compose stack (see the module docs of [`super`]): rendering, install, start/stop,
//! status, logs and removal. Every unit runs as the subscription user in its slice with the
//! `container` runtime's sandbox and Podman flags.

use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::{
    HealthTest, ImageRef, Restart, Service, StackWire, build_unit, built_image, container_name,
    parse::run_image,
    pod_name, pod_unit, pull_unit, service_unit,
    stage::{self, Pin},
};
use crate::hosting::{
    container::{
        self as ct, ContainerConfig, HEADER, holder_unit, podman_rootful, prepare_rootful,
        prepare_user, rootful_dir, safe_abs, service_base_rootful, tier, under,
    },
    runtime::AppStatus,
    systemd::{Limits, SystemdConfig, exec_quote, slice_name, write_file},
    validate::invalid,
};

/// Lines of the build journal returned when a build fails.
const BUILD_TAIL: usize = 40;

/// A stack with its absolute home (the helper's view).
pub struct Stack<'a> {
    pub wire: &'a StackWire,
    pub home: PathBuf,
}

/// `podman` with the stack's storage: the user's own, or the rootful one (`trusted`).
fn podman(cfg: &ContainerConfig, w: &StackWire) -> io::Result<String> {
    if w.rootful {
        podman_rootful(cfg, &w.user)
    } else {
        ct::podman(cfg, &w.user)
    }
}

/// ` --network <backend>` for a rootless stack (the host's choice, see
/// [`ct::network`]); a rootful stack keeps Podman's bridge network.
fn net_flag(cfg: &ContainerConfig, w: &StackWire) -> String {
    if w.rootful {
        String::new()
    } else {
        cfg.network.flag()
    }
}

/// [Service] identity and sandbox lines of the stack's units.
fn service_base(cfg: &ContainerConfig, st: &Stack) -> io::Result<String> {
    if st.wire.rootful {
        service_base_rootful(&st.wire.user, &rootful_dir(cfg, &st.wire.user))
    } else {
        ct::service_base(cfg, &st.wire.user, &st.home)
    }
}

/// `WorkingDirectory=` of the stack's units (a root process never stands in the home).
fn working_dir(cfg: &ContainerConfig, st: &Stack) -> io::Result<String> {
    if st.wire.rootful {
        safe_abs(&rootful_dir(cfg, &st.wire.user))
    } else {
        safe_abs(&st.home)
    }
}

/// First line of a rootful unit: it uses no path of the home directly ([`stage`]). Units
/// without it were written before that and are rewritten by [`harden`].
const STAGED: &str = "# Home paths are pinned under /run before use (metrial __stack-mounts).\n";

fn staged_mark(w: &StackWire) -> &'static str {
    if w.rootful { STAGED } else { "" }
}

/// The installed metrial program, for the units that run it.
fn program() -> io::Result<String> {
    let exe = std::env::current_exe()?.to_string_lossy().into_owned();
    // An update replaced the file under the running process.
    safe_abs(Path::new(exe.strip_suffix(" (deleted)").unwrap_or(&exe)))
}

/// `rel` without `.` components (`.` itself for the home).
fn relative(rel: &Path) -> String {
    let p = under(Path::new(""), rel);
    if p.as_os_str().is_empty() {
        ".".into()
    } else {
        p.to_string_lossy().into_owned()
    }
}

/// The paths of the home one unit uses: as they are (rootless: the unit runs as the
/// subscription user), or pinned under `/run` before every start (rootful, see [`stage`]).
struct HomePaths<'a> {
    home: &'a Path,
    /// Rootful: the unit's staging folder and the `kind name path` triples to pin there.
    staged: Option<(PathBuf, Vec<[String; 3]>)>,
}

impl<'a> HomePaths<'a> {
    fn new(st: &'a Stack, unit: &str) -> Self {
        Self {
            home: &st.home,
            staged: st
                .wire
                .rootful
                .then(|| (stage::stage_dir(st.wire.id, unit), Vec::new())),
        }
    }

    /// What the unit writes for `rel`.
    fn get(&mut self, pin: Pin, rel: &Path) -> String {
        let Some((dir, items)) = &mut self.staged else {
            return under(self.home, rel).to_string_lossy().into_owned();
        };
        let name = format!("p{}", items.len());
        let path = dir.join(&name).to_string_lossy().into_owned();
        items.push([pin.word().into(), name, relative(rel)]);
        path
    }

    /// A Dockerfile, with the ignore files Podman looks for next to it.
    fn dockerfile(&mut self, rel: &Path) -> String {
        let path = self.get(Pin::Copy, rel);
        if let Some((_, items)) = &mut self.staged {
            let name = items.last().map(|i| i[1].clone()).unwrap_or_default();
            for ext in ["containerignore", "dockerignore"] {
                items.push([
                    Pin::CopyIfPresent.word().into(),
                    format!("{name}.{ext}"),
                    format!("{}.{ext}", relative(rel)),
                ]);
            }
        }
        path
    }

    /// The `ExecStartPre=` that pins and the `ExecStopPost=` that releases; both empty when
    /// there is nothing to pin.
    fn lines(&self) -> io::Result<(String, String)> {
        let Some((dir, items)) = self.staged.as_ref().filter(|(_, i)| !i.is_empty()) else {
            return Ok(Default::default());
        };
        let program = program()?;
        let dir = exec_quote(&dir.to_string_lossy());
        let mut pin = format!(
            "ExecStartPre=+{program} {cmd} stage {home} {dir}",
            cmd = stage::SUBCOMMAND,
            home = exec_quote(&safe_abs(self.home)?),
        );
        for item in items {
            for part in item {
                pin.push(' ');
                pin.push_str(&exec_quote(part));
            }
        }
        pin.push('\n');
        let release = format!(
            "ExecStopPost=+{program} {cmd} clean {dir}\n",
            cmd = stage::SUBCOMMAND
        );
        Ok((pin, release))
    }
}

/// [`net_flag`] for `podman build`.
fn build_net_flag(cfg: &ContainerConfig, w: &StackWire) -> String {
    if w.rootful {
        String::new()
    } else {
        cfg.build_network_flag()
    }
}

fn env_name(id: i64, service: &str) -> String {
    format!("metrial-stack-{id}.{service}.env")
}

fn build_env_name(id: i64) -> String {
    format!("metrial-stackbuild-{id}.env")
}

fn env_path(sd: &SystemdConfig, name: &str) -> io::Result<String> {
    let s = sd.env_dir.join(name).to_string_lossy().into_owned();
    if s.contains(char::is_whitespace) || s.contains('%') {
        return Err(invalid("environment file path", &s));
    }
    Ok(s)
}

/// `KEY="value"` lines for an `EnvironmentFile` (same quoting as app services).
fn render_env(env: &BTreeMap<String, String>) -> String {
    let mut out = String::new();
    for (k, v) in env {
        let mut q = String::from("\"");
        for c in v.chars() {
            match c {
                '\\' => q.push_str("\\\\"),
                '"' => q.push_str("\\\""),
                '\n' => q.push_str("\\n"),
                '\r' => q.push_str("\\r"),
                c => q.push(c),
            }
        }
        q.push('"');
        out.push_str(&format!("{k}={q}\n"));
    }
    out
}

/// Build args of every built service in one file; one name with two values is refused (the
/// build unit has one environment).
fn build_args(wire: &StackWire) -> io::Result<BTreeMap<String, String>> {
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    for s in &wire.services {
        if let ImageRef::Build { args, .. } = &s.image {
            for (k, v) in args {
                if out.get(k).is_some_and(|o| o != v) {
                    return Err(invalid(
                        "build args",
                        &format!("{k} has different values in two services"),
                    ));
                }
                out.insert(k.clone(), v.clone());
            }
        }
    }
    Ok(out)
}

pub fn render_pod(cfg: &ContainerConfig, st: &Stack) -> io::Result<String> {
    let w = st.wire;
    let p = podman(cfg, w)?;
    let mut create = format!(
        "{p} pod create --replace --name {pod} --share net --infra-name s{id}-infra --exit-policy=continue{net}",
        pod = pod_name(w.id),
        id = w.id,
        net = net_flag(cfg, w),
    );
    // Podman 4.3 with the cgroupfs manager puts a device filter that denies everything on a rootful
    // pod's cgroup, so its first container cannot even create /dev/null. Only the pod's own (infra)
    // container would live there: the services run in their units' cgroups.
    if w.rootful && cfg.old_podman {
        create.push_str(" --share-parent=false");
    }
    for h in &w.hosts {
        create.push_str(&format!(" --add-host {}:{}", h.name, h.ip));
    }
    for pb in &w.publish {
        create.push_str(&format!(
            " --publish 127.0.0.1:{}:{}",
            pb.host_port, pb.container_port
        ));
    }
    let mut mkdir = String::new();
    for f in &w.folders {
        mkdir.push(' ');
        mkdir.push_str(&exec_quote(&if w.rootful {
            relative(f)
        } else {
            under(&st.home, f).to_string_lossy().into_owned()
        }));
    }
    let pre = if mkdir.is_empty() {
        String::new()
    } else if w.rootful {
        format!(
            "ExecStartPre={} {} mkdir {}{mkdir}\n",
            program()?,
            stage::SUBCOMMAND,
            exec_quote(&safe_abs(&st.home)?)
        )
    } else {
        format!("ExecStartPre=/bin/mkdir -p{mkdir}\n")
    };
    Ok(format!(
        "{HEADER}{mark}[Unit]\n\
Description=metrial stack {name} (#{id}, {user})\n\
BindsTo={holder}\n\
After={holder} network-online.target\n\
Wants=network-online.target\n\
\n\
[Service]\n\
Type=oneshot\n\
RemainAfterExit=yes\n\
{base}\
WorkingDirectory={home}\n\
{pre}\
ExecStart={create}\n\
ExecStart={p} pod start {pod}\n\
ExecStop=-{p} pod rm --force --ignore --time 10 {pod}\n\
TimeoutStartSec=5min\n\
\n\
[Install]\n\
WantedBy=multi-user.target\n",
        name = w.name,
        id = w.id,
        user = w.user,
        holder = holder_unit(&w.user),
        base = service_base(cfg, st)?,
        home = working_dir(cfg, st)?,
        pod = pod_name(w.id),
        mark = staged_mark(w),
    ))
}

/// `ExecStartPre` that fills an empty named volume from the image, as Compose does: the content
/// and the owner of `target` in the image (so an image that runs as uid 10001 can write to its
/// volume). Runs in the user's namespace (`podman unshare`), where the image's uids are real;
/// a failure is ignored (the service starts with the empty folder). A rootful stack copies
/// with [`stage`], which keeps both ends of the copy inside the volume and the image.
fn copy_up(p: &str, rootful: bool, image: &str, source: &str, target: &str) -> io::Result<String> {
    let (shell, script) = if rootful {
        (
            "/bin/sh".to_string(),
            format!(
                "m=$({p} image mount \"$2\") || exit 0; {program} {cmd} copy-up \"$m\" \"$3\" \"$1\"; {p} image unmount \"$2\" >/dev/null",
                program = program()?,
                cmd = stage::SUBCOMMAND,
            ),
        )
    } else {
        (
            format!("{p} unshare /bin/sh"),
            format!(
                "[ -z \"$(ls -A \"$1\" 2>/dev/null)\" ] || exit 0; m=$({p} image mount \"$2\") || exit 0; if [ -d \"$m$3\" ]; then cp -a \"$m$3/.\" \"$1/\"; chown \"$(stat -c %u:%g \"$m$3\")\" \"$1\"; fi; {p} image unmount \"$2\" >/dev/null"
            ),
        )
    };
    Ok(format!(
        "ExecStartPre=-{shell} -c {} copy-up {} {image} {}\n",
        exec_quote(&script),
        exec_quote(source),
        exec_quote(target),
    ))
}

/// `ExecStartPre` that waits until a dependency's healthcheck passes.
fn wait_healthy(p: &str, id: i64, dep: &Service) -> String {
    let h = dep
        .health
        .as_ref()
        .expect("validated: healthy dependency has a healthcheck");
    let interval = h.interval_secs.clamp(1, 60);
    let tries = h.wait_secs().div_ceil(interval).max(1);
    format!(
        "ExecStartPre=/bin/sh -c 'n=0; until {p} healthcheck run {c} >/dev/null 2>&1; do n=$$((n+1)); if [ $$n -ge {tries} ]; then echo \"{dep} did not become healthy\" >&2; exit 1; fi; sleep {interval}; done; echo \"{dep} is healthy\"'\n",
        c = container_name(id, &dep.name),
        dep = dep.name,
    )
}

pub fn render_service(
    cfg: &ContainerConfig,
    sd: &SystemdConfig,
    st: &Stack,
    s: &Service,
) -> io::Result<String> {
    let w = st.wire;
    let p = podman(cfg, w)?;
    let name = container_name(w.id, &s.name);
    let mut run = format!(
        "{p} run --rm --replace --name {name} --pod {pod} --cgroups=disabled --log-driver=none --pull=never",
        pod = pod_name(w.id)
    );
    for k in s.env.keys() {
        run.push_str(&format!(" --env {k}"));
    }
    let mut paths = HomePaths::new(st, &s.name);
    for f in &s.env_files {
        run.push_str(&format!(
            " --env-file {}",
            exec_quote(&paths.get(Pin::Copy, f))
        ));
    }
    let mut named = Vec::new();
    for m in &s.mounts {
        let pin = if m.named { Pin::Volume } else { Pin::Mount };
        let src = paths.get(pin, &m.source);
        let mut v = format!("{src}:{}", m.target);
        if m.named {
            named.push((src, &m.target));
        }
        if m.read_only {
            v.push_str(":ro");
        }
        run.push_str(&format!(" --volume {}", exec_quote(&v)));
    }
    for t in &s.tmpfs {
        run.push_str(&format!(" --tmpfs {}", exec_quote(t)));
    }
    if let Some(u) = &s.user {
        run.push_str(&format!(" --user {}", exec_quote(u)));
    }
    if let Some(d) = &s.working_dir {
        run.push_str(&format!(" --workdir {}", exec_quote(d)));
    }
    if let Some(h) = &s.hostname {
        run.push_str(&format!(" --hostname {h}"));
    }
    for c in &s.cap_drop {
        run.push_str(&format!(" --cap-drop {c}"));
    }
    for c in &s.cap_add {
        run.push_str(&format!(" --cap-add {c}"));
    }
    run.push_str(&s.security.flags(&tier::seccomp_arg(cfg)?));
    if s.no_new_privileges {
        run.push_str(" --security-opt no-new-privileges");
    }
    if s.init {
        run.push_str(" --init");
    }
    if s.read_only {
        run.push_str(" --read-only");
    }
    if let Some(sig) = &s.stop_signal {
        run.push_str(&format!(" --stop-signal {sig}"));
    }
    if let Some(t) = s.stop_grace_secs {
        run.push_str(&format!(" --stop-timeout {t}"));
    }
    if let Some(h) = &s.health {
        let cmd = match &h.test {
            HealthTest::Shell(c) => c.clone(),
            HealthTest::Exec(a) => serde_json::to_string(a).map_err(io::Error::other)?,
        };
        // Podman's own timer needs systemd user sessions: checks run only when asked
        // (`podman healthcheck run`, by dependents and the status view).
        run.push_str(&format!(
            " --health-cmd {} --health-interval disable --health-timeout {}s --health-retries {} --health-start-period {}s",
            exec_quote(&cmd),
            h.timeout_secs,
            h.retries,
            h.start_period_secs
        ));
    }
    if let Some(e) = &s.entrypoint {
        let json = serde_json::to_string(e).map_err(io::Error::other)?;
        run.push_str(&format!(" --entrypoint {}", exec_quote(&json)));
    }
    run.push(' ');
    run.push_str(&run_image(w.id, s));
    for a in s.command.iter().flatten() {
        run.push(' ');
        run.push_str(&exec_quote(a));
    }
    let mut deps = String::new();
    // `podman run --pod` would start a stopped pod's infra process in this unit's cgroup (and
    // kill it with this unit): refuse to start unless the pod unit runs it.
    let mut waits = format!(
        "ExecStartPre=/bin/sh -c 'test \"$$({p} container inspect --format {{{{.State.Running}}}} s{id}-infra 2>/dev/null)\" = true || {{ echo \"the stack network (pod) is not running\" >&2; exit 1; }}'\n",
        id = w.id
    );
    let (pin, release) = paths.lines()?;
    waits.push_str(&pin);
    for (source, target) in &named {
        let image = run_image(w.id, s);
        waits.push_str(&copy_up(&p, w.rootful, &image, source, target)?);
    }
    for d in &s.depends_on {
        let unit = service_unit(w.id, &d.service);
        deps.push_str(&format!("After={unit}\nWants={unit}\n"));
        if d.healthy {
            let dep = w
                .service(&d.service)
                .ok_or_else(|| invalid("depends_on", &d.service))?;
            waits.push_str(&wait_healthy(&p, w.id, dep));
        }
    }
    let wait_secs: u32 = s
        .depends_on
        .iter()
        .filter(|d| d.healthy)
        .filter_map(|d| w.service(&d.service).and_then(|x| x.health.as_ref()))
        .map(|h| h.wait_secs())
        .sum();
    let restart = s.restart.systemd();
    let burst = s.restart.burst();
    Ok(format!(
        "{HEADER}{mark}[Unit]\n\
Description=metrial stack {stack}: {svc} (#{id}, {user})\n\
BindsTo={pod_unit}\n\
After={pod_unit}\n\
{deps}\
StartLimitIntervalSec={interval}\n\
StartLimitBurst={burst}\n\
\n\
[Service]\n\
Type=simple\n\
{base}\
WorkingDirectory={home}\n\
EnvironmentFile={env}\n\
{waits}\
ExecStart={run}\n\
ExecStop=-{p} stop --ignore --time {grace} {name}\n\
ExecStopPost=-{p} rm --force --ignore {name}\n\
{release}\
Restart={restart}\n\
RestartSec={delay}s\n\
TimeoutStartSec={start_secs}\n\
TimeoutStopSec={stop_secs}\n\
KillMode=mixed\n\
{limits}{ulimits}\n\
[Install]\n\
WantedBy=multi-user.target\n",
        ulimits = s.security.unit_limits(),
        interval = Restart::INTERVAL_SECS,
        delay = Restart::DELAY_SECS,
        stack = w.name,
        svc = s.name,
        id = w.id,
        user = w.user,
        pod_unit = pod_unit(w.id),
        base = service_base(cfg, st)?,
        home = working_dir(cfg, st)?,
        mark = staged_mark(w),
        env = env_path(sd, &env_name(w.id, &s.name))?,
        start_secs = 600 + wait_secs,
        grace = s.stop_grace_secs.unwrap_or(10),
        stop_secs = s.stop_grace_secs.unwrap_or(10) + 10,
        limits = s.limits.directives(),
    ))
}

/// The build unit (`pull = false`: build with cached layers, pull missing images) or the pull
/// unit (`pull = true`: pull every image again, build with fresh base images).
pub fn render_build(
    cfg: &ContainerConfig,
    sd: &SystemdConfig,
    st: &Stack,
    pull: bool,
) -> io::Result<String> {
    let w = st.wire;
    let p = podman(cfg, w)?;
    build_args(w)?;
    let mut lines = String::new();
    let mut paths = HomePaths::new(st, if pull { ".pull" } else { ".build" });
    for s in &w.services {
        match &s.image {
            ImageRef::Build {
                context,
                dockerfile,
                target,
                args: own,
            } => {
                let mut cmd = format!(
                    "ExecStart={p} build --pull={} --force-rm{} --tag {} --file {}",
                    if pull { "always" } else { "missing" },
                    build_net_flag(cfg, w),
                    built_image(w.id, &s.name),
                    exec_quote(&paths.dockerfile(dockerfile)),
                );
                for k in own.keys() {
                    cmd.push_str(&format!(" --build-arg {k}"));
                }
                if let Some(t) = target {
                    cmd.push_str(&format!(" --target {t}"));
                }
                cmd.push(' ');
                cmd.push_str(&exec_quote(&paths.get(Pin::Mount, context)));
                lines.push_str(&cmd);
                lines.push('\n');
            }
            ImageRef::Pull { reference } if pull => {
                lines.push_str(&format!("ExecStart={p} pull {reference}\n"));
            }
            ImageRef::Pull { reference } => {
                lines.push_str(&format!(
                    "ExecStart=/bin/sh -c '{p} image exists {reference} || {p} pull {reference}'\n"
                ));
            }
            ImageRef::Local { .. } => {}
        }
    }
    if lines.is_empty() {
        lines.push_str("ExecStart=/bin/true\n");
    }
    let (pin, release) = paths.lines()?;
    Ok(format!(
        "{HEADER}{mark}[Unit]\n\
Description=metrial stack {name}: {what} (#{id}, {user})\n\
BindsTo={holder}\n\
After={holder} network-online.target\n\
Wants=network-online.target\n\
\n\
[Service]\n\
Type=oneshot\n\
{base}\
WorkingDirectory={home}\n\
EnvironmentFile={env}\n\
{pin}\
{lines}\
ExecStartPost=-{p} image prune --force\n\
{release}\
TimeoutStartSec=60min\n",
        name = w.name,
        what = if pull { "pull" } else { "build" },
        id = w.id,
        user = w.user,
        holder = holder_unit(&w.user),
        base = service_base(cfg, st)?,
        home = working_dir(cfg, st)?,
        mark = staged_mark(w),
        env = env_path(sd, &build_env_name(w.id))?,
    ))
}

/// What happens to the images on install.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Images {
    /// Units only.
    Keep,
    /// Build (cached layers) and pull missing images.
    Build,
    /// Pull every image again, build with fresh base images.
    Pull,
}

/// What happens to the running stack on install.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Run {
    /// Leave as it is (a running stack keeps its old units until restarted).
    Keep,
    /// Start what is not running.
    Start,
    /// Restart everything (the pod too: routes and hosts are fixed when it is created).
    Restart,
}

/// What [`install`] did.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstallReport {
    /// Set when a build or pull failed: the last lines of its journal. Units are written; a
    /// running stack keeps its old images.
    pub build_failed: Option<Vec<String>>,
}

/// Unit files of a stack that exist: (service units, other units).
fn existing_units(sd: &SystemdConfig, id: i64) -> io::Result<Vec<String>> {
    let prefix = format!("metrial-stack-{id}.");
    let mut out = Vec::new();
    let dir = match std::fs::read_dir(&sd.unit_dir) {
        Ok(d) => d,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(e),
    };
    for e in dir {
        let name = e?.file_name().to_string_lossy().into_owned();
        if name.starts_with(&prefix) && name.ends_with(".service") && name != pod_unit(id) {
            out.push(name);
        }
    }
    out.sort();
    Ok(out)
}

fn remove_units(sd: &SystemdConfig, names: &[String]) -> io::Result<bool> {
    let mut changed = false;
    for n in names {
        let _ = sd.ctl(&["disable", "--now", n]);
        changed |= sd.remove_unit(n)?;
        let _ = sd.ctl(&["reset-failed", n]);
    }
    Ok(changed)
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Writes the holder, pod, service, build and pull units and the environment files, removes
/// units of services that are gone, enables the stack for boot; then builds/pulls and starts or
/// restarts as asked. A failed build is reported, not an error; nothing is restarted then.
pub fn install(
    cfg: &ContainerConfig,
    sd: &SystemdConfig,
    system: bool,
    st: &Stack,
    images: Images,
    run: Run,
) -> io::Result<InstallReport> {
    if !cfg.enabled {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "containers are not enabled on this server (run the installer again with --containers)",
        ));
    }
    let w = st.wire;
    w.validate()?;
    let pod = render_pod(cfg, st)?;
    let services: Vec<(String, String)> = w
        .services
        .iter()
        .map(|s| Ok((service_unit(w.id, &s.name), render_service(cfg, sd, st, s)?)))
        .collect::<io::Result<_>>()?;
    let build = render_build(cfg, sd, st, false)?;
    let pull = render_build(cfg, sd, st, true)?;
    let holder = ct::render_holder(cfg, &w.user, &st.home)?;
    prepare_user(cfg, &w.user, system)?;
    if w.rootful {
        prepare_rootful(cfg, &w.user, system)?;
    }
    if w.uses_extended_seccomp() {
        tier::ensure_seccomp(cfg)?;
    }
    if !sd.unit_path(&slice_name(&w.user)).exists() {
        sd.ensure_slice(&w.user, &Limits::default())?;
    }
    // Services that left the compose file.
    let keep: Vec<&String> = services.iter().map(|(n, _)| n).collect();
    let stale: Vec<String> = existing_units(sd, w.id)?
        .into_iter()
        .filter(|n| !keep.contains(&n))
        .collect();
    remove_units(sd, &stale)?;
    for n in &stale {
        if let Some(svc) = n
            .strip_prefix(&format!("metrial-stack-{}.", w.id))
            .and_then(|r| r.strip_suffix(".service"))
        {
            crate::hosting::systemd::remove_file(&sd.env_dir.join(env_name(w.id, svc)))?;
        }
    }
    for s in &w.services {
        write_file(
            &sd.env_dir.join(env_name(w.id, &s.name)),
            &render_env(&s.env),
            0o600,
        )?;
    }
    write_file(
        &sd.env_dir.join(build_env_name(w.id)),
        &render_env(&build_args(w)?),
        0o600,
    )?;
    sd.write_unit(&ct::holder_unit(&w.user), &holder)?;
    sd.write_unit(&pod_unit(w.id), &pod)?;
    for (n, u) in &services {
        sd.write_unit(n, u)?;
    }
    sd.write_unit(&build_unit(w.id), &build)?;
    sd.write_unit(&pull_unit(w.id), &pull)?;
    sd.daemon_reload()?;
    let mut all = vec![pod_unit(w.id)];
    all.extend(services.iter().map(|(n, _)| n.clone()));
    let mut enable = vec!["enable"];
    enable.extend(all.iter().map(String::as_str));
    sd.ctl(&enable)?;
    let since = now();
    let job = match images {
        Images::Keep => None,
        Images::Build => Some(build_unit(w.id)),
        Images::Pull => Some(pull_unit(w.id)),
    };
    if let Some(job) = job
        && let Err(e) = sd.ctl(&["start", &job])
    {
        let mut tail = journal_tail(sd, &job, since).unwrap_or_default();
        if tail.is_empty() {
            tail.push(e.to_string());
        }
        return Ok(InstallReport {
            build_failed: Some(tail),
        });
    }
    let services: Vec<String> = all[1..].to_vec();
    match run {
        Run::Keep => return Ok(InstallReport::default()),
        Run::Start => start(sd, w.id, &services)?,
        Run::Restart => {
            // Services first (they are bound to the pod), then the pod: it is recreated with
            // the current routes and hosts.
            let mut args = vec!["stop"];
            args.extend(all.iter().rev().map(String::as_str));
            sd.ctl(&args)?;
            start(sd, w.id, &services)?;
        }
    }
    Ok(InstallReport::default())
}

/// Whether the installed units of stack `id` are rootful ones that still use paths of the home
/// directly (written before [`stage`]).
pub fn unstaged(sd: &SystemdConfig, id: i64) -> io::Result<bool> {
    let read = |name: &str| match std::fs::read_to_string(sd.unit_path(name)) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    };
    // Rootless units name their user.
    if read(&pod_unit(id))?.is_none_or(|pod| pod.contains("\nUser=")) {
        return Ok(false);
    }
    let mut units = existing_units(sd, id)?;
    units.extend([pod_unit(id), build_unit(id), pull_unit(id)]);
    for u in units {
        if read(&u)?.is_some_and(|text| !text.contains(STAGED)) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Rewrites the units of an installed rootful stack that are [`unstaged`]. Starts, stops and
/// enables nothing: a running service changes over at its next start.
pub fn harden(
    cfg: &ContainerConfig,
    sd: &SystemdConfig,
    system: bool,
    st: &Stack,
) -> io::Result<()> {
    let w = st.wire;
    if !unstaged(sd, w.id)? {
        return Ok(());
    }
    if !w.rootful {
        return Err(io::Error::other(
            "the compose file no longer asks for rootful Podman: rebuild the stack",
        ));
    }
    w.validate()?;
    let mut units = vec![
        (pod_unit(w.id), render_pod(cfg, st)?),
        (build_unit(w.id), render_build(cfg, sd, st, false)?),
        (pull_unit(w.id), render_build(cfg, sd, st, true)?),
    ];
    let mut env = vec![(build_env_name(w.id), render_env(&build_args(w)?))];
    for s in &w.services {
        let name = service_unit(w.id, &s.name);
        if sd.unit_path(&name).exists() {
            env.push((env_name(w.id, &s.name), render_env(&s.env)));
            units.push((name, render_service(cfg, sd, st, s)?));
        }
    }
    prepare_rootful(cfg, &w.user, system)?;
    for (name, text) in env {
        write_file(&sd.env_dir.join(name), &text, 0o600)?;
    }
    for (name, text) in &units {
        sd.write_unit(name, text)?;
    }
    sd.daemon_reload()?;
    if unstaged(sd, w.id)? {
        return Err(io::Error::other(
            "units of services that left the compose file remain: rebuild the stack",
        ));
    }
    Ok(())
}

/// Starts the pod and waits for it (its infra process and network helper must live in the pod
/// unit: a service started first would create them in its own cgroup), then queues the
/// services (their healthcheck waits may take minutes).
fn start(sd: &SystemdConfig, id: i64, service_units: &[String]) -> io::Result<()> {
    sd.ctl(&["start", &pod_unit(id)])?;
    if service_units.is_empty() {
        return Ok(());
    }
    let mut args = vec!["start", "--no-block"];
    args.extend(service_units.iter().map(String::as_str));
    sd.ctl(&args)
}

/// Stops (and disables) or enables and starts a stack whose units exist.
pub fn set_running(sd: &SystemdConfig, id: i64, services: &[String], on: bool) -> io::Result<()> {
    let mut all = vec![pod_unit(id)];
    all.extend(services.iter().map(|s| service_unit(id, s)));
    let all: Vec<&str> = all.iter().map(String::as_str).collect();
    let mut args = vec![if on { "enable" } else { "disable" }];
    args.extend(&all);
    sd.ctl(&args)?;
    if on {
        let units: Vec<String> = services.iter().map(|s| service_unit(id, s)).collect();
        return start(sd, id, &units);
    }
    let mut args = vec!["stop"];
    args.extend(all.iter().rev());
    sd.ctl(&args)
}

/// Stops and removes every unit and environment file of a stack. Idempotent.
pub fn remove(sd: &SystemdConfig, id: i64) -> io::Result<()> {
    let mut names = existing_units(sd, id)?;
    names.push(pod_unit(id));
    names.push(build_unit(id));
    names.push(pull_unit(id));
    let changed = remove_units(sd, &names)?;
    let prefix = format!("metrial-stack-{id}.");
    if let Ok(dir) = std::fs::read_dir(&sd.env_dir) {
        for e in dir.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n.starts_with(&prefix) && n.ends_with(".env") {
                crate::hosting::systemd::remove_file(&e.path())?;
            }
        }
    }
    crate::hosting::systemd::remove_file(&sd.env_dir.join(build_env_name(id)))?;
    if changed {
        sd.daemon_reload()?;
    }
    Ok(())
}

/// Status of a unit by name (dev mode: whether the file exists).
fn unit_status(sd: &SystemdConfig, name: &str) -> io::Result<AppStatus> {
    if !sd.unit_path(name).exists() {
        return Ok(AppStatus::not_installed());
    }
    let prop = format!("--property={}", crate::hosting::runtime::STATUS_PROPERTIES);
    let Some(show) = sd.ctl_output(&["show", "--timestamp=unix", &prop, name])? else {
        return Ok(AppStatus {
            installed: true,
            ..AppStatus::not_installed()
        });
    };
    Ok(crate::hosting::runtime::parse_status(&show, now()))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StackStatus {
    pub pod: AppStatus,
    /// In the order asked.
    pub services: Vec<AppStatus>,
}

pub fn status(sd: &SystemdConfig, id: i64, services: &[String]) -> io::Result<StackStatus> {
    Ok(StackStatus {
        pod: unit_status(sd, &pod_unit(id))?,
        services: services
            .iter()
            .map(|s| unit_status(sd, &service_unit(id, s)))
            .collect::<io::Result<_>>()?,
    })
}

/// The last `lines` of a service's journal, or of the whole stack (pod, services, builds).
pub fn logs(
    sd: &SystemdConfig,
    id: i64,
    service: Option<&str>,
    lines: usize,
) -> io::Result<Vec<String>> {
    let n = lines.clamp(1, 1000).to_string();
    let units: Vec<String> = match service {
        Some(s) => vec![service_unit(id, s)],
        None => {
            let mut u = existing_units(sd, id)?;
            u.extend([pod_unit(id), build_unit(id), pull_unit(id)]);
            u
        }
    };
    let mut args: Vec<&str> = Vec::new();
    for u in &units {
        args.extend(["-u", u.as_str()]);
    }
    args.extend(["-n", &n, "--no-pager", "-o", "short-iso"]);
    let out = sd.journal_output(&args)?;
    Ok(out.map_or_else(Vec::new, |o| {
        o.lines()
            .filter(|l| !l.starts_with("-- "))
            .map(String::from)
            .collect()
    }))
}

fn journal_tail(sd: &SystemdConfig, unit: &str, since: u64) -> io::Result<Vec<String>> {
    let (n, since) = (BUILD_TAIL.to_string(), format!("@{since}"));
    let out = sd.journal_output(&[
        "-u",
        unit,
        "--since",
        &since,
        "-n",
        &n,
        "--no-pager",
        "-o",
        "cat",
    ])?;
    Ok(out.map_or_else(Vec::new, |o| {
        o.lines()
            .filter(|l| !l.starts_with("-- "))
            .map(String::from)
            .collect()
    }))
}

/// Absolute paths the helper checks with the guard (all relative to the home).
pub fn paths(w: &StackWire) -> Vec<(&'static str, &Path)> {
    let mut out: Vec<(&'static str, &Path)> = Vec::new();
    for f in &w.folders {
        out.push(("volume folder", f));
    }
    for s in &w.services {
        for m in &s.mounts {
            out.push(("volume source", &m.source));
        }
        for f in &s.env_files {
            out.push(("env_file", f));
        }
        if let ImageRef::Build {
            context,
            dockerfile,
            ..
        } = &s.image
        {
            out.push(("build context", context));
            out.push(("Dockerfile", dockerfile));
        }
    }
    out
}
