use std::{collections::BTreeMap, path::Path};

use super::{
    HealthTest, ImageRef, Publish, Restart,
    parse::{Input, Translated, duration_secs, size_mib, split_words, translate},
    pod_unit, service_unit,
    units::{Stack, harden, render_build, render_pod, render_service, unstaged},
};
use crate::hosting::{
    container::{
        ContainerConfig,
        tier::{Seccomp, Tier},
    },
    systemd::{Limits, SystemdConfig},
};

const HOME: &str = "/var/www/vhosts/a.test";

fn run_in(yaml: &str, project: &str, vars: &[(&str, &str)]) -> Result<Translated, String> {
    run_tier(yaml, project, vars, Tier::Standard)
}

fn run_tier(
    yaml: &str,
    project: &str,
    vars: &[(&str, &str)],
    ceiling: Tier,
) -> Result<Translated, String> {
    let vars: BTreeMap<String, String> = vars
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    translate(&Input {
        id: 4,
        name: "app",
        main: "a.test",
        user: "m3",
        home: Path::new(HOME),
        project: Path::new(project),
        yaml,
        vars: &vars,
        publish: vec![Publish {
            host_port: 20400,
            container_port: 80,
        }],
        ceiling,
        plan: Limits {
            memory_mb: Some(1024),
            cpu_percent: Some(100),
            tasks_max: Some(512),
        },
    })
}

fn run(yaml: &str, vars: &[(&str, &str)]) -> Result<Translated, String> {
    run_in(yaml, "stacks/app", vars)
}

fn refused(yaml: &str, needle: &str) {
    match run(yaml, &[("PW", "x")]) {
        Ok(_) => panic!("accepted, expected a refusal with {needle:?}:\n{yaml}"),
        Err(e) => assert!(e.contains(needle), "{e:?} does not mention {needle:?}"),
    }
}

/// Shaped like a typical monorepo app: Postgres + API + web built from the repository,
/// Traefik labels, the platform's external network, host ports from variables, an alias.
const MONOREPO: &str = r#"
services:
  postgres:
    image: postgres:17-alpine
    restart: unless-stopped
    environment:
      POSTGRES_DB: app
      POSTGRES_USER: app
      POSTGRES_PASSWORD: ${POSTGRES_PASSWORD:?set POSTGRES_PASSWORD}
    volumes:
      - postgres_data:/var/lib/postgresql/data
    ports:
      - 127.0.0.1:${DB_HOST_PORT:-15481}:5432
    healthcheck:
      test: [CMD-SHELL, pg_isready -U app -d app]
      interval: 5s
      timeout: 5s
      retries: 10
  api:
    build:
      context: .
      dockerfile: apps/api/Dockerfile
    restart: unless-stopped
    depends_on:
      postgres:
        condition: service_healthy
    environment:
      DATABASE_URL: postgres://app:${POSTGRES_PASSWORD}@postgres:5432/app
      AUTH_URL: ${AUTH_URL:-}
      PORT: 3000
    ports:
      - 127.0.0.1:${API_HOST_PORT:-18482}:3000
    networks:
      default:
        aliases:
          - app-api
  web:
    build:
      context: .
      dockerfile: apps/web/Dockerfile
    restart: unless-stopped
    depends_on: [api]
    ports:
      - 127.0.0.1:${WEB_HOST_PORT:-18481}:80
    labels:
      - traefik.enable=true
    networks:
      - platform-network
      - default
volumes:
  postgres_data: null
networks:
  platform-network:
    external: true
"#;

#[test]
fn monorepo_stack_runs_from_the_release() {
    let t = run_in(MONOREPO, "httpdocs", &[("POSTGRES_PASSWORD", "pw")]).unwrap();
    let names: Vec<&str> = t.wire.services.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["postgres", "api", "web"], "dependencies first");
    let api = t.wire.service("api").unwrap();
    match &api.image {
        ImageRef::Build {
            context,
            dockerfile,
            ..
        } => {
            assert_eq!(context, Path::new("httpdocs"));
            assert_eq!(dockerfile, Path::new("httpdocs/apps/api/Dockerfile"));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        api.env["DATABASE_URL"],
        "postgres://app:pw@postgres:5432/app"
    );
    assert_eq!(api.env["PORT"], "3000", "PORT is the app's own here");
    assert_eq!(api.env["AUTH_URL"], "");
    assert!(api.depends_on[0].healthy);
    assert_eq!(api.restart, Restart::UnlessStopped);
    let pg = t.wire.service("postgres").unwrap();
    assert_eq!(
        pg.mounts[0].source,
        Path::new("stacks/app/volumes/postgres_data")
    );
    assert_eq!(
        t.wire.folders,
        vec![Path::new("stacks/app/volumes/postgres_data")]
    );
    let hosts: Vec<&str> = t.wire.hosts.iter().map(|h| h.name.as_str()).collect();
    assert_eq!(hosts, ["postgres", "api", "app-api", "web"]);
    assert_eq!(t.services[2].ports, vec![80]);
    let w = t.warnings.join("\n");
    assert!(
        w.contains("platform-network is external and ignored"),
        "{w}"
    );
    assert!(w.contains("labels is ignored"), "{w}");
    assert!(w.contains("ports are not published"), "{w}");
    // Without the variable the `:?` message is the refusal.
    let e = run_in(MONOREPO, "httpdocs", &[]).unwrap_err();
    assert_eq!(
        e,
        "variable POSTGRES_PASSWORD is required: set POSTGRES_PASSWORD"
    );
}

/// Shaped like a Tailscale sidecar with two services in its network namespace.
const SIDECAR: &str = r#"
services:
  ts:
    image: tailscale/tailscale:stable
    container_name: bridge-ts
    hostname: bridge
    restart: unless-stopped
    environment:
      TS_HOSTNAME: bridge
      TS_STATE_DIR: /var/lib/tailscale
      TS_USERSPACE: "false"
      TS_EXTRA_ARGS: --exit-node=${EXIT_NODE:?set EXIT_NODE in .env}
    volumes:
      - ts-state:/var/lib/tailscale
    devices:
      - /dev/net/tun:/dev/net/tun
    cap_add:
      - NET_ADMIN
  bridge:
    build: .
    restart: unless-stopped
    network_mode: service:ts
    depends_on: [ts]
    environment:
      MCP_TOKEN: ${MCP_TOKEN:?set MCP_TOKEN}
    volumes:
      - bridge-data:/data
  bridge-ro:
    build: .
    restart: unless-stopped
    network_mode: service:ts
    depends_on: [ts]
    environment:
      MCP_PORT: "8791"
    volumes:
      - bridge-ro-data:/data
volumes:
  ts-state:
  bridge-data:
  bridge-ro-data:
"#;

#[test]
fn tailscale_sidecar_runs_with_kernel_tun_in_extended() {
    let vars = [("EXIT_NODE", "100.64.0.1"), ("MCP_TOKEN", "t")];
    // standard: the device is refused, naming the tier.
    let e = run(SIDECAR, &vars).unwrap_err();
    assert!(
        e.contains("service ts: devices /dev/net/tun:/dev/net/tun needs the extended container tier (this subscription: standard)"),
        "{e}"
    );
    // extended: unchanged file, kernel TUN, still rootless and confined.
    let t = run_tier(SIDECAR, "stacks/app", &vars, Tier::Extended).unwrap();
    assert_eq!(t.wire.tier, Tier::Extended);
    assert!(!t.wire.rootful);
    let ts = t.wire.service("ts").unwrap();
    assert_eq!(ts.security.devices[0].host, "/dev/net/tun");
    assert_eq!(
        ts.security.seccomp,
        Seccomp::Default,
        "TUN alone needs no profile"
    );
    assert_eq!(t.services[0].tier, Tier::Extended);
    let bridge = t.services.iter().find(|s| s.name == "bridge").unwrap();
    assert_eq!(bridge.tier, Tier::Standard);
    let (c, sd) = cfg();
    let st = Stack {
        wire: &t.wire,
        home: HOME.into(),
    };
    let unit = render_service(&c, &sd, &st, ts).unwrap();
    assert!(
        unit.contains(" --cap-add NET_ADMIN --device /dev/net/tun:/dev/net/tun:rwm"),
        "{unit}"
    );
    assert!(unit.contains("User=m3\n"));
    assert!(!unit.contains("--privileged") && !unit.contains("unconfined"));
    // Named volume copy-up (ownership of the image's folder), in the user's namespace.
    assert!(
        unit.contains("ExecStartPre=-/usr/bin/podman --root /var/lib/metrial/containers/m3/storage --runroot /run/metrial-containers/m3 --cgroup-manager=cgroupfs --events-backend=file unshare /bin/sh -c "),
        "{unit}"
    );
    assert!(unit.contains(" copy-up \"/var/www/vhosts/a.test/stacks/app/volumes/ts-state\" docker.io/tailscale/tailscale:stable \"/var/lib/tailscale\"\n"), "{unit}");
    assert!(
        unit.contains("stat -c %%u:%%g"),
        "systemd specifiers escaped"
    );
    // An unknown device stays trusted-only, even in extended.
    let kvm = SIDECAR.replace("/dev/net/tun:/dev/net/tun", "/dev/kvm");
    let e = run_tier(&kvm, "stacks/app", &vars, Tier::Extended).unwrap_err();
    assert!(e.contains("needs the trusted container tier"), "{e}");
    // Userspace mode stays possible on standard.
    let fixed = SIDECAR
        .replace("    devices:\n      - /dev/net/tun:/dev/net/tun\n", "")
        .replace("TS_USERSPACE: \"false\"", "TS_USERSPACE: \"true\"");
    let t = run(&fixed, &vars).unwrap();
    let ts = t.wire.service("ts").unwrap();
    assert_eq!(ts.cap_add, vec!["NET_ADMIN"]);
    assert_eq!(ts.hostname.as_deref(), Some("bridge"));
    assert_eq!(ts.env["TS_EXTRA_ARGS"], "--exit-node=100.64.0.1");
    let b = t.wire.service("bridge").unwrap();
    assert_eq!(b.depends_on[0].service, "ts");
    // Both build from the same folder, each with its own tag.
    assert!(matches!(b.image, ImageRef::Build { .. }));
    assert!(
        t.warnings
            .iter()
            .any(|w| w.contains("container_name is ignored"))
    );
    assert_eq!(
        run(&fixed, &[("MCP_TOKEN", "t")]).unwrap_err(),
        "variable EXIT_NODE is required: set EXIT_NODE in .env"
    );
}

/// Shaped like a server + sandbox runner sharing a socket volume, with host paths, a seccomp
/// profile and ulimits.
const RUNNER: &str = r#"
services:
  serve:
    image: app-serve
    build:
      context: ../build
      dockerfile: ../deploy/Dockerfile
    ports: ["127.0.0.1:7420:7420"]
    env_file: /opt/app/cloud.env
    volumes:
      - /opt/app/data:/data
      - sock:/run/app
    depends_on: [runner]
  runner:
    image: app-runner
    build:
      context: ../build
      dockerfile: ../deploy/Dockerfile.runner
    command: ["--socket", "/run/app/runner.sock", "--cache", "/cache"]
    volumes:
      - sock:/run/app
      - cache:/cache
    cap_drop: [ALL]
    cap_add: [NET_ADMIN, SETUID, SETGID, CHOWN, FOWNER, KILL]
    security_opt:
      - seccomp=./runner-seccomp.json
      - no-new-privileges:true
    cpus: 2
    mem_limit: 4g
    pids_limit: 512
volumes:
  sock:
  cache:
"#;

#[test]
fn runner_stack_shows_what_to_change() {
    let e = run_in(RUNNER, "httpdocs/deploy", &[]).unwrap_err();
    assert!(
        e.contains("security_opt seccomp=./runner-seccomp.json"),
        "{e}"
    );
    let no_seccomp = RUNNER.replace("      - seccomp=./runner-seccomp.json\n", "");
    let e = run_in(&no_seccomp, "httpdocs/deploy", &[]).unwrap_err();
    assert!(e.contains("env_file /opt/app/cloud.env"), "{e}");
    assert!(e.contains("subscription home"), "{e}");
    let ok = no_seccomp
        .replace("/opt/app/cloud.env", "./cloud.env")
        .replace("/opt/app/data:/data", "../../data:/data");
    let t = run_in(&ok, "httpdocs/deploy", &[]).unwrap();
    let serve = t.wire.service("serve").unwrap();
    assert_eq!(
        serve.env_files,
        vec![Path::new("httpdocs/deploy/cloud.env")]
    );
    assert_eq!(serve.mounts[0].source, Path::new("data"));
    assert_eq!(serve.mounts[1].source, Path::new("stacks/app/volumes/sock"));
    let runner = t.wire.service("runner").unwrap();
    assert_eq!(
        runner.mounts[0].source, serve.mounts[1].source,
        "shared socket volume"
    );
    assert_eq!(runner.limits.memory_mb, Some(4096));
    assert_eq!(runner.limits.cpu_percent, Some(200));
    assert_eq!(runner.limits.tasks_max, Some(512));
    assert!(runner.no_new_privileges);
    assert_eq!(runner.cap_drop, vec!["ALL"]);
    match &runner.image {
        ImageRef::Build {
            context,
            dockerfile,
            ..
        } => {
            assert_eq!(context, Path::new("httpdocs/build"));
            assert_eq!(dockerfile, Path::new("httpdocs/deploy/Dockerfile.runner"));
        }
        other => panic!("{other:?}"),
    }
    let ulimits = ok.replace(
        "    pids_limit: 512\n",
        "    pids_limit: 512\n    ulimits:\n      nofile: 4096\n",
    );
    assert!(
        run_in(&ulimits, "httpdocs/deploy", &[])
            .unwrap_err()
            .contains("ulimits.nofile needs the extended container tier")
    );
}

/// The runner stack as it is (security_opt seccomp/apparmor/systempaths, ulimits) runs in
/// `extended`: the file's profile is replaced by metrial's, AppArmor is ignored rootless.
#[test]
fn runner_stack_runs_in_extended() {
    let full = RUNNER
        .replace("/opt/app/cloud.env", "./cloud.env")
        .replace("/opt/app/data:/data", "../../data:/data")
        .replace(
            "      - no-new-privileges:true\n",
            "      - no-new-privileges:true\n      - apparmor=app-runner\n      - systempaths=unconfined\n",
        )
        .replace(
            "    pids_limit: 512\n",
            "    pids_limit: 512\n    ulimits:\n      nofile: 4096\n",
        );
    let e = run_in(&full, "httpdocs/deploy", &[]).unwrap_err();
    assert!(e.contains("needs the extended container tier"), "{e}");
    let t = run_tier(&full, "httpdocs/deploy", &[], Tier::Extended).unwrap();
    assert_eq!(t.wire.tier, Tier::Extended);
    let r = t.wire.service("runner").unwrap();
    assert_eq!(r.security.seccomp, Seccomp::Extended);
    assert!(r.security.unmask);
    assert_eq!(r.security.apparmor, None, "rootless: no AppArmor profile");
    assert_eq!(r.security.ulimits[0].name, "nofile");
    assert_eq!(
        (r.security.ulimits[0].soft, r.security.ulimits[0].hard),
        (4096, 4096)
    );
    assert!(
        t.warnings
            .iter()
            .any(|w| w.contains("replaced by metrial's extended profile"))
    );
    assert!(
        t.warnings
            .iter()
            .any(|w| w.contains("apparmor=app-runner is ignored"))
    );
    let serve = t.wire.service("serve").unwrap();
    assert_eq!(serve.tier(), Tier::Standard, "least privilege per service");
    assert_eq!(serve.security.seccomp, Seccomp::Default);
    let (c, sd) = cfg();
    let st = Stack {
        wire: &t.wire,
        home: HOME.into(),
    };
    let unit = render_service(&c, &sd, &st, r).unwrap();
    assert!(unit.contains(" --security-opt seccomp=/var/lib/metrial/containers/seccomp-extended.json --security-opt unmask=ALL --ulimit nofile=4096:4096"), "{unit}");
    assert!(unit.contains("LimitNOFILE=4096\n"));
    assert!(unit.contains("TasksMax=512\n"));
    // ulimits stay within the plan (tasks 512, memory 1024 MiB) unless trusted.
    let big = full.replace("nofile: 4096", "nproc: 100000");
    let e = run_tier(&big, "httpdocs/deploy", &[], Tier::Extended).unwrap_err();
    assert!(
        e.contains("ulimits.nproc must be at most 512 on this plan"),
        "{e}"
    );
    assert!(run_tier(&big, "httpdocs/deploy", &[], Tier::Trusted).is_ok());
    let unlimited = full.replace("nofile: 4096", "memlock: -1");
    assert!(run_tier(&unlimited, "httpdocs/deploy", &[], Tier::Extended).is_err());
    let t = run_tier(&unlimited, "httpdocs/deploy", &[], Tier::Trusted).unwrap();
    assert_eq!(t.wire.tier, Tier::Trusted);
    // Never unconfined below trusted.
    let unconfined = full.replace("seccomp=./runner-seccomp.json", "seccomp=unconfined");
    let e = run_tier(&unconfined, "httpdocs/deploy", &[], Tier::Extended).unwrap_err();
    assert!(
        e.contains("security_opt seccomp=unconfined needs the trusted container tier"),
        "{e}"
    );
    let t = run_tier(&unconfined, "httpdocs/deploy", &[], Tier::Trusted).unwrap();
    assert_eq!(
        t.wire.service("runner").unwrap().security.seccomp,
        Seccomp::Unconfined
    );
}

#[test]
fn trusted_only_features() {
    let priv_ = "services:\n  w:\n    image: busybox\n    privileged: true\n";
    for t in [Tier::Standard, Tier::Extended] {
        let e = run_tier(priv_, "stacks/app", &[], t).unwrap_err();
        assert!(e.contains("privileged"), "{e}");
        assert!(e.contains("needs the trusted container tier"), "{e}");
    }
    let t = run_tier(priv_, "stacks/app", &[], Tier::Trusted).unwrap();
    assert!(t.wire.services[0].security.privileged);
    assert_eq!(t.wire.tier, Tier::Trusted);
    // SYS_ADMIN: extended (inside the user namespace), with metrial's profile for mounts.
    let sys =
        "services:\n  w:\n    image: busybox\n    cap_add: [SYS_ADMIN]\n    devices: [/dev/fuse]\n";
    let e = run_tier(sys, "stacks/app", &[], Tier::Standard).unwrap_err();
    assert!(
        e.contains("cap_add SYS_ADMIN is not allowed: it needs the extended container tier"),
        "{e}"
    );
    let t = run_tier(sys, "stacks/app", &[], Tier::Extended).unwrap();
    assert_eq!(t.wire.services[0].security.seccomp, Seccomp::Extended);
    let module = "services:\n  w:\n    image: busybox\n    cap_add: [SYS_MODULE]\n";
    assert!(run_tier(module, "stacks/app", &[], Tier::Extended).is_err());
    assert!(run_tier(module, "stacks/app", &[], Tier::Trusted).is_ok());
    // Rootful Podman: trusted only, units run as root with their own storage.
    let rootful = "x-metrial:\n  rootful: true\nservices:\n  w:\n    image: busybox\n    security_opt: [apparmor=unconfined]\n    volumes: [d:/d]\nvolumes:\n  d:\n";
    let e = run_tier(rootful, "stacks/app", &[], Tier::Extended).unwrap_err();
    assert!(
        e.contains("x-metrial.rootful (rootful Podman) needs the trusted container tier"),
        "{e}"
    );
    let t = run_tier(rootful, "stacks/app", &[], Tier::Trusted).unwrap();
    assert!(t.wire.rootful);
    assert_eq!(t.wire.tier, Tier::Trusted);
    assert_eq!(
        t.wire.services[0].security.apparmor.as_deref(),
        Some("unconfined")
    );
    let (c, sd) = cfg();
    let st = Stack {
        wire: &t.wire,
        home: HOME.into(),
    };
    let unit = render_service(&c, &sd, &st, &t.wire.services[0]).unwrap();
    assert!(!unit.contains("User="), "{unit}");
    assert!(unit.contains("Slice=metrial-m3.slice"));
    assert!(unit.contains("/usr/bin/podman --root /var/lib/metrial/containers/rootful/m3/storage --runroot /run/metrial-containers/rootful-m3"), "{unit}");
    assert!(unit.contains("--security-opt apparmor=unconfined"));
    assert!(
        unit.contains("ExecStartPre=-/bin/sh -c "),
        "rootful copy-up without unshare"
    );
    let mut old = c.clone();
    old.old_podman = true;
    assert!(
        render_pod(&old, &st)
            .unwrap()
            .contains(" --share-parent=false")
    );
    let pod = render_pod(&c, &st).unwrap();
    assert!(!pod.contains("--share-parent"), "{pod}");
    assert!(
        !pod.contains("User=") && pod.contains("rootful/m3/storage"),
        "{pod}"
    );
    assert!(
        !pod.contains("--network"),
        "rootful keeps the bridge network: {pod}"
    );
    assert!(
        run_tier(
            "x-metrial:\n  other: 1\nservices:\n  w:\n    image: busybox\n",
            "stacks/app",
            &[],
            Tier::Trusted
        )
        .is_err()
    );
}

const HOME_PATHS: &str = r#"
x-metrial:
  rootful: true
services:
  w:
    build: { context: ./api, dockerfile: Dockerfile }
    env_file: .env
    volumes: [./conf:/etc/conf:ro, data:/data]
volumes:
  data:
"#;

#[test]
fn rootful_units_never_use_a_home_path_directly() {
    let t = run_tier(HOME_PATHS, "stacks/app", &[], Tier::Trusted).unwrap();
    let (c, sd) = cfg();
    let st = Stack {
        wire: &t.wire,
        home: HOME.into(),
    };
    let service = render_service(&c, &sd, &st, &t.wire.services[0]).unwrap();
    let build = render_build(&c, &sd, &st, false).unwrap();
    let pull = render_build(&c, &sd, &st, true).unwrap();
    let pod = render_pod(&c, &st).unwrap();
    for unit in [&pod, &service, &build, &pull] {
        assert!(unit.contains("__stack-mounts"), "{unit}");
        assert!(
            unit.contains("\nEnvironment=HOME=/var/lib/metrial/containers/rootful/m3\n"),
            "{unit}"
        );
        // A mount namespace of its own would hide the pinned paths from Podman.
        assert!(!unit.contains("PrivateTmp="), "{unit}");
        // The home is only named where the staging program gets it to open safely.
        for line in unit.lines().filter(|l| l.contains(HOME)) {
            assert!(
                line.contains(" __stack-mounts stage ") || line.contains(" __stack-mounts mkdir "),
                "{line}"
            );
        }
    }
    let dir = "/run/metrial-stacks/4/w";
    assert!(service.contains("ExecStartPre=+"), "{service}");
    assert!(
        service.contains(&format!("--env-file \"{dir}/p0\"")),
        "{service}"
    );
    assert!(
        service.contains(&format!("{dir}/p1:/etc/conf:ro")),
        "{service}"
    );
    assert!(service.contains(&format!("{dir}/p2:/data")), "{service}");
    assert!(service.contains(" __stack-mounts copy-up "), "{service}");
    assert!(
        service.contains(&format!("__stack-mounts clean \"{dir}\"")),
        "{service}"
    );
    assert!(
        build.contains("--file \"/run/metrial-stacks/4/.build/p0\""),
        "{build}"
    );
    assert!(
        // The context comes after the Dockerfile and its two ignore files.
        build.contains("\"/run/metrial-stacks/4/.build/p3\""),
        "{build}"
    );
    assert!(
        pull.contains("\"/run/metrial-stacks/4/.pull/p3\""),
        "{pull}"
    );

    // Rootless units run as the user and are as before.
    let rootless = HOME_PATHS.replace("rootful: true", "rootful: false");
    let t = run_tier(&rootless, "stacks/app", &[], Tier::Trusted).unwrap();
    let st = Stack {
        wire: &t.wire,
        home: HOME.into(),
    };
    for unit in [
        render_pod(&c, &st).unwrap(),
        render_service(&c, &sd, &st, &t.wire.services[0]).unwrap(),
        render_build(&c, &sd, &st, false).unwrap(),
    ] {
        assert!(!unit.contains("__stack-mounts"), "{unit}");
        assert!(!unit.contains("/run/metrial-stacks"), "{unit}");
        assert!(unit.contains("User=m3\n"), "{unit}");
    }
}

#[test]
fn older_rootful_units_are_rewritten() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut c, mut sd) = cfg();
    c.storage_dir = tmp.path().join("containers");
    sd.unit_dir = tmp.path().join("units");
    sd.env_dir = tmp.path().join("env");
    std::fs::create_dir_all(&sd.unit_dir).unwrap();
    let t = run_tier(HOME_PATHS, "stacks/app", &[], Tier::Trusted).unwrap();
    let st = Stack {
        wire: &t.wire,
        home: HOME.into(),
    };
    assert!(!unstaged(&sd, 4).unwrap(), "nothing installed");
    let pod = sd.unit_path(&pod_unit(4));
    let service = sd.unit_path(&service_unit(4, "w"));
    std::fs::write(&pod, "[Service]\nSlice=metrial-m3.slice\n").unwrap();
    std::fs::write(&service, "[Service]\nExecStart=old\n").unwrap();
    assert!(unstaged(&sd, 4).unwrap());
    harden(&c, &sd, false, &st).unwrap();
    assert!(!unstaged(&sd, 4).unwrap());
    let text = std::fs::read_to_string(&service).unwrap();
    assert!(text.contains(" __stack-mounts stage "), "{text}");

    // A unit of a service that left the compose file cannot be rewritten: say so.
    std::fs::write(sd.unit_path(&service_unit(4, "gone")), "[Service]\n").unwrap();
    assert!(harden(&c, &sd, false, &st).is_err());

    // Rootless units are left alone.
    std::fs::write(&pod, "[Service]\nUser=m3\n").unwrap();
    assert!(!unstaged(&sd, 4).unwrap());
}

/// Shaped like an app + simulator on an image built on the host, with pgvector.
const LOCAL_IMAGE: &str = r#"
services:
  db:
    image: pgvector/pgvector:pg17
    environment:
      POSTGRES_PASSWORD: ${POSTGRES_PASSWORD:-dev}
    volumes: [pgdata:/var/lib/postgresql/data]
    healthcheck:
      test: [CMD-SHELL, pg_isready -U postgres]
      interval: 5s
      retries: 20
  app:
    image: demo-app:${TAG:-latest}
    pull_policy: never
    depends_on:
      db:
        condition: service_healthy
    environment:
      PORT: "4320"
    volumes: [appdata:/data]
    healthcheck:
      test: [CMD, node, -e, "fetch('http://127.0.0.1:4320/api/health').then(r=>process.exit(r.ok?0:1))"]
      interval: 30s
      timeout: 5s
      retries: 3
      start_period: 600s
  sim:
    image: demo-app:${TAG:-latest}
    pull_policy: never
    depends_on:
      app:
        condition: service_healthy
    entrypoint: [./node_modules/.bin/tsx, src/sim-live.ts]
    working_dir: /app/server
    environment:
      APP_URL: http://app:4320
volumes:
  pgdata: null
  appdata: null
"#;

#[test]
fn host_built_images_need_a_build_section() {
    let e = run(LOCAL_IMAGE, &[]).unwrap_err();
    assert!(
        e.contains("image demo-app:latest has pull_policy never"),
        "{e}"
    );
    let built = LOCAL_IMAGE.replacen(
        "    image: demo-app:${TAG:-latest}\n    pull_policy: never\n    depends_on:\n      db:",
        "    image: demo-app:${TAG:-latest}\n    build: .\n    depends_on:\n      db:",
        1,
    );
    let t = run(&built, &[]).unwrap();
    let names: Vec<&str> = t.wire.services.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["db", "app", "sim"]);
    let sim = t.wire.service("sim").unwrap();
    assert_eq!(
        sim.image,
        ImageRef::Local {
            service: "app".into()
        }
    );
    assert_eq!(
        super::parse::run_image(4, sim),
        "localhost/metrial-s4-app:latest"
    );
    assert_eq!(sim.working_dir.as_deref(), Some("/app/server"));
    assert_eq!(
        sim.entrypoint.as_deref(),
        Some(
            &[
                "./node_modules/.bin/tsx".to_string(),
                "src/sim-live.ts".to_string()
            ][..]
        )
    );
    let app = t.wire.service("app").unwrap();
    let h = app.health.as_ref().unwrap();
    assert_eq!(
        (
            h.interval_secs,
            h.timeout_secs,
            h.retries,
            h.start_period_secs
        ),
        (30, 5, 3, 600)
    );
    assert!(matches!(&h.test, HealthTest::Exec(a) if a[0] == "node"));
    assert_eq!(t.services[2].image, "image of app");
    assert!(matches!(
        &t.wire.service("db").unwrap().image,
        ImageRef::Pull { reference } if reference == "docker.io/pgvector/pgvector:pg17"
    ));
}

#[test]
fn refusals_name_the_key() {
    let svc = |extra: &str| format!("services:\n  web:\n    image: nginx\n{extra}");
    refused(
        &svc("    privileged: true\n"),
        "service web: privileged is not supported",
    );
    refused(
        &svc("    network_mode: host\n"),
        "network_mode host is not supported",
    );
    refused(
        &svc("    network_mode: container:abc\n"),
        "use service:<name>",
    );
    refused(&svc("    pid: host\n"), "service web: pid is not supported");
    refused(
        &svc("    cap_add: [SYS_ADMIN]\n"),
        "cap_add SYS_ADMIN is not allowed",
    );
    refused(
        &svc("    security_opt: [apparmor=unconfined]\n"),
        "security_opt apparmor=unconfined",
    );
    refused(&svc("    volumes: [/data]\n"), "anonymous volume /data");
    refused(&svc("    volumes: [/etc:/host-etc]\n"), "bind mount /etc");
    refused(
        &svc("    volumes: [../../../etc:/x]\n"),
        "bind mount ../../../etc",
    );
    refused(&svc("    volumes: [~/x:/x]\n"), "bind mount ~/x");
    refused(
        &svc("    volumes: [data:/x]\n"),
        "volume data is not declared",
    );
    refused(
        &svc("    volumes: [./x:/proc]\n"),
        "the container path must be absolute",
    );
    refused(
        &svc("    frobnicate: 1\n"),
        "service web: key frobnicate is not supported",
    );
    refused(
        &svc("    depends_on: [db]\n"),
        "depends on db, which is not a service",
    );
    refused(
        &svc("    restart: sometimes\n"),
        "restart sometimes is not supported",
    );
    refused(&svc("    environment: [HOME=/x]\n"), "HOME is reserved");
    refused(
        &svc("    environment: [PODMAN_X=1]\n"),
        "PODMAN_X is reserved",
    );
    refused(
        &svc("    build: https://github.com/x/y.git\n"),
        "URLs are not supported",
    );
    refused(&svc("    deploy: {replicas: 3}\n"), "deploy.replicas");
    refused(
        &svc("    ports: [\"8000-8010:8000-8010\"]\n"),
        "not a range",
    );
    refused(
        "services:\n  web:\n    image: docker://evil\n",
        "must be a registry reference",
    );
    refused("services:\n  Web:\n    image: nginx\n", "service name Web");
    refused(
        "services:\n  web.1:\n    image: nginx\n",
        "service name web.1",
    );
    refused(
        "services:\n  web:\n    command: x\n",
        "needs an image or a build",
    );
    refused(
        "secrets:\n  a: {file: x}\nservices:\n  web:\n    image: nginx\n",
        "top-level secrets",
    );
    refused(
        "services:\n  web:\n    image: nginx\nvolumes:\n  d: {external: true}\n",
        "external volumes",
    );
    refused(
        "services:\n  web:\n    image: nginx\nvolumes:\n  d: {driver: nfs}\n",
        "driver is not supported",
    );
    refused("services: {}\n", "no services");
    refused("- a\n- b\n", "must be a mapping");
    refused("services: [\n", "not valid YAML");
    refused(
        "services:\n  a:\n    image: nginx\n    depends_on: [b]\n  b:\n    image: nginx\n    depends_on: [a]\n",
        "cycle",
    );
    refused(
        "services:\n  a:\n    image: nginx\n    depends_on: {b: {condition: service_healthy}}\n  b:\n    image: nginx\n",
        "b has no healthcheck",
    );
    refused(
        "services:\n  a:\n    image: nginx\n    depends_on: {b: {condition: service_completed_successfully}}\n  b:\n    image: nginx\n",
        "condition service_completed_successfully is not supported",
    );
}

#[test]
fn compose_details() {
    let yaml = r#"
x-common: &common
  restart: always
  environment:
    SHARED: "1"
services:
  web:
    <<: *common
    image: nginx:${TAG:-alpine}
    command: sh -c 'echo "$$HOME" > /x; exec nginx -g "daemon off;"'
    environment:
      - MODE=prod
      - TOKEN
      - EMPTY=
    volumes:
      - type: bind
        source: ./site
        target: /usr/share/nginx/html
        read_only: true
      - type: tmpfs
        target: /tmp/cache
    extra_hosts: ["db.internal:10.0.0.5"]
    stop_grace_period: 1m30s
    deploy:
      resources:
        limits:
          memory: 256M
  tool:
    image: busybox
    profiles: [debug]
"#;
    let t = run(yaml, &[("TOKEN", "from-stack")]).unwrap();
    let web = t.wire.service("web").unwrap();
    assert_eq!(web.restart, Restart::Always, "merge key");
    assert!(
        !web.env.contains_key("SHARED"),
        "merge keys are shallow, as in Compose"
    );
    assert_eq!(web.env["MODE"], "prod");
    assert_eq!(
        web.env["TOKEN"], "from-stack",
        "a bare name takes the stack's variable"
    );
    assert_eq!(web.env["EMPTY"], "");
    assert!(
        matches!(&web.image, ImageRef::Pull { reference } if reference == "docker.io/library/nginx:alpine")
    );
    assert_eq!(
        web.command.as_deref().unwrap(),
        [
            "sh",
            "-c",
            "echo \"$HOME\" > /x; exec nginx -g \"daemon off;\""
        ]
    );
    assert_eq!(web.mounts[0].source, Path::new("stacks/app/site"));
    assert!(web.mounts[0].read_only);
    assert_eq!(web.tmpfs, vec!["/tmp/cache"]);
    assert_eq!(web.stop_grace_secs, Some(90));
    assert_eq!(web.limits.memory_mb, Some(256));
    assert!(
        t.wire
            .hosts
            .iter()
            .any(|h| h.name == "db.internal" && h.ip == "10.0.0.5")
    );
    assert_eq!(t.wire.services.len(), 1, "profiled service skipped");
    assert!(t.warnings.iter().any(|w| w.contains("profiles")));
    // Absolute paths inside the home are fine.
    let t = run(
        "services:\n  web:\n    image: nginx\n    volumes: [/var/www/vhosts/a.test/httpdocs:/srv:ro]\n",
        &[],
    )
    .unwrap();
    assert_eq!(t.wire.services[0].mounts[0].source, Path::new("httpdocs"));
    // An alias bomb stays within the parser's budget.
    let mut bomb = String::from("x-a: &a [x, x, x, x, x, x, x, x, x, x]\n");
    for i in 0..12 {
        let prev = if i == 0 {
            "a".to_string()
        } else {
            format!("b{}", i - 1)
        };
        bomb.push_str(&format!("x-b{i}: &b{i} [*{prev}, *{prev}, *{prev}, *{prev}, *{prev}, *{prev}, *{prev}, *{prev}, *{prev}, *{prev}]\n"));
    }
    bomb.push_str("services:\n  web:\n    image: nginx\n");
    let e = run(&bomb, &[]).unwrap_err();
    assert!(e.contains("not valid YAML"), "{e}");
}

#[test]
fn helpers() {
    assert_eq!(duration_secs("1m30s"), Some(90));
    assert_eq!(duration_secs("500ms"), Some(1));
    assert_eq!(duration_secs("2h"), Some(7200));
    assert_eq!(duration_secs("10"), Some(10));
    assert_eq!(duration_secs("1.5s"), Some(2));
    assert_eq!(duration_secs("5x"), None);
    assert_eq!(duration_secs("5"), Some(5));
    assert_eq!(duration_secs(""), None);
    let mib = |s: &str| size_mib(&serde_json::json!(s));
    assert_eq!(mib("512m"), Some(512));
    assert_eq!(mib("1g"), Some(1024));
    assert_eq!(mib("1.5G"), Some(1536));
    assert_eq!(mib("256MB"), Some(256));
    assert_eq!(size_mib(&serde_json::json!(268_435_456)), Some(256));
    assert_eq!(mib("lots"), None);
    assert_eq!(
        split_words(r#"a "b c" 'd e' f\ g "h\"i""#).unwrap(),
        ["a", "b c", "d e", "f g", "h\"i"]
    );
    assert!(split_words("'open").is_none());
}

fn cfg() -> (ContainerConfig, SystemdConfig) {
    (
        ContainerConfig {
            enabled: true,
            storage_dir: "/var/lib/metrial/containers".into(),
            podman: "/usr/bin/podman".into(),
            network: crate::hosting::container::network::Backend::Slirp4netns,
            unit_seccomp: true,
            old_podman: false,
        },
        SystemdConfig {
            unit_dir: "/etc/systemd/system".into(),
            env_dir: "/etc/metrial/app-env".into(),
            enabled: false,
            ..SystemdConfig::dev()
        },
    )
}

#[test]
fn restart_policies() {
    let (c, sd) = cfg();
    // (restart line, policy, label, Restart=, burst, shown as default)
    let cases = [
        ("", Restart::Unset, "on-failure", "on-failure", 10, true),
        ("    restart: \"no\"\n", Restart::No, "no", "no", 10, false),
        (
            "    restart: always\n",
            Restart::Always,
            "always",
            "always",
            10,
            false,
        ),
        (
            "    restart: unless-stopped\n",
            Restart::UnlessStopped,
            "unless-stopped",
            "always",
            10,
            false,
        ),
        (
            "    restart: on-failure\n",
            Restart::OnFailure,
            "on-failure",
            "on-failure",
            10,
            false,
        ),
        (
            "    restart: on-failure:3\n",
            Restart::OnFailureMax(3),
            "on-failure:3",
            "on-failure",
            3,
            false,
        ),
    ];
    for (line, policy, label, systemd, burst, default) in cases {
        let t = run(&format!("services:\n  w:\n    image: busybox\n{line}"), &[]).unwrap();
        let s = &t.wire.services[0];
        assert_eq!(s.restart, policy, "{line}");
        assert_eq!(t.services[0].restart, label, "{line}");
        assert_eq!(t.services[0].restart_default, default, "{line}");
        let st = Stack {
            wire: &t.wire,
            home: HOME.into(),
        };
        let unit = render_service(&c, &sd, &st, s).unwrap();
        assert!(
            unit.contains(&format!("\nRestart={systemd}\n")),
            "{line}: {unit}"
        );
        assert!(unit.contains("\nRestartSec=5s\n"), "{unit}");
        assert!(unit.contains("StartLimitIntervalSec=300\n"), "{unit}");
        assert!(
            unit.contains(&format!("StartLimitBurst={burst}\n")),
            "{unit}"
        );
    }
    for bad in [
        "on-failure:0",
        "on-failure:x",
        "on-failure:",
        "on-failure:5000",
    ] {
        let e = run(
            &format!("services:\n  w:\n    image: busybox\n    restart: \"{bad}\"\n"),
            &[],
        )
        .unwrap_err();
        assert!(e.contains("the count must be a number"), "{bad}: {e}");
    }
}

#[test]
fn old_restart_wires_still_deserialize() {
    for (wire, want) in [
        ("\"no\"", Restart::No),
        ("\"always\"", Restart::Always),
        ("\"on_failure\"", Restart::OnFailure),
        ("\"unset\"", Restart::Unset),
        ("{\"on_failure_max\":4}", Restart::OnFailureMax(4)),
    ] {
        assert_eq!(serde_json::from_str::<Restart>(wire).unwrap(), want);
        assert_eq!(
            serde_json::to_string(&want).unwrap(),
            wire,
            "wire format is stable"
        );
    }
}

#[test]
fn units() {
    let t = run_in(MONOREPO, "httpdocs", &[("POSTGRES_PASSWORD", "pw$1%x")]).unwrap();
    let (c, sd) = cfg();
    let st = Stack {
        wire: &t.wire,
        home: HOME.into(),
    };
    let pod = render_pod(&c, &st).unwrap();
    assert!(
        pod.contains("pod create --replace --name metrial-stack-4 --share net"),
        "{pod}"
    );
    assert!(pod.contains("--add-host app-api:127.0.0.1"));
    assert!(pod.contains("--publish 127.0.0.1:20400:80"));
    assert!(
        pod.contains("--exit-policy=continue --network slirp4netns"),
        "the host's rootless backend: {pod}"
    );
    let pasta = ContainerConfig {
        network: crate::hosting::container::network::Backend::Pasta,
        ..c.clone()
    };
    assert!(
        render_pod(&pasta, &st)
            .unwrap()
            .contains(" --network pasta")
    );
    assert!(pod.contains("BindsTo=metrial-podman-m3.service"));
    assert!(pod.contains("User=m3\n"));
    assert!(pod.contains("Slice=metrial-m3.slice"));
    assert!(pod.contains(
        "ExecStartPre=/bin/mkdir -p \"/var/www/vhosts/a.test/stacks/app/volumes/postgres_data\""
    ));
    let api = render_service(&c, &sd, &st, t.wire.service("api").unwrap()).unwrap();
    assert!(api.contains("BindsTo=metrial-stack-4.service"));
    assert!(api.contains(
        "After=metrial-stack-4.postgres.service\nWants=metrial-stack-4.postgres.service"
    ));
    assert!(api.contains("healthcheck run s4-postgres"), "{api}");
    assert!(api.contains("$$((n+1))"));
    assert!(
        api.contains("--pod metrial-stack-4 --cgroups=disabled --log-driver=none --pull=never")
    );
    assert!(api.contains(" --env DATABASE_URL"));
    assert!(api.contains("EnvironmentFile=/etc/metrial/app-env/metrial-stack-4.api.env"));
    assert!(api.ends_with("WantedBy=multi-user.target\n"));
    assert!(api.contains(" localhost/metrial-s4-api:latest\n"));
    assert!(!api.contains("pw$1"), "secret values never reach a unit");
    let pg = render_service(&c, &sd, &st, t.wire.service("postgres").unwrap()).unwrap();
    assert!(
        pg.contains("--health-cmd \"pg_isready -U app -d app\" --health-interval disable"),
        "{pg}"
    );
    assert!(pg.contains("Restart=always"));
    let build = render_build(&c, &sd, &st, false).unwrap();
    assert!(build.contains("build --pull=missing --force-rm --network slirp4netns --tag localhost/metrial-s4-api:latest --file \"/var/www/vhosts/a.test/httpdocs/apps/api/Dockerfile\""), "{build}");
    assert!(build.contains("image exists docker.io/library/postgres:17-alpine || "));
    let pull = render_build(&c, &sd, &st, true).unwrap();
    assert!(pull.contains("ExecStart=/usr/bin/podman --root /var/lib/metrial/containers/m3/storage --runroot /run/metrial-containers/m3 --cgroup-manager=cgroupfs --events-backend=file pull docker.io/library/postgres:17-alpine"));
    assert!(pull.contains("--pull=always"));
    // `$` and `%` in commands are escaped for systemd.
    let t = run(
        "services:\n  w:\n    image: busybox\n    command: [sh, -c, 'echo $$HOME 100%']\n",
        &[],
    )
    .unwrap();
    let st = Stack {
        wire: &t.wire,
        home: HOME.into(),
    };
    let w = render_service(&c, &sd, &st, &t.wire.services[0]).unwrap();
    assert!(w.contains(" \"sh\" \"-c\" \"echo $$HOME 100%%\"\n"), "{w}");
}

#[test]
fn services_require_the_pod_infra() {
    let t = run("services:\n  w:\n    image: busybox\n", &[]).unwrap();
    let (c, sd) = cfg();
    let st = Stack {
        wire: &t.wire,
        home: HOME.into(),
    };
    let w = render_service(&c, &sd, &st, &t.wire.services[0]).unwrap();
    assert!(
        w.contains("ExecStartPre=/bin/sh -c 'test \"$$(/usr/bin/podman --root /var/lib/metrial/containers/m3/storage --runroot /run/metrial-containers/m3 --cgroup-manager=cgroupfs --events-backend=file container inspect --format {{.State.Running}} s4-infra 2>/dev/null)\" = true ||"),
        "{w}"
    );
}

#[test]
fn services_list_their_named_volumes() {
    let t = run(
        "
services:
  db:
    image: postgres:17
    volumes:
      - pgdata:/var/lib/postgresql/data
      - backups:/backups
      - ./init:/docker-entrypoint-initdb.d
  web:
    image: nginx
    volumes:
      - backups:/backups:ro
      - type: volume
        source: backups
        target: /again
  plain:
    image: redis
volumes:
  pgdata:
  backups:
",
        &[],
    )
    .unwrap();
    let vols = |name: &str| {
        t.services
            .iter()
            .find(|s| s.name == name)
            .unwrap()
            .volumes
            .clone()
    };
    // Sorted, deduplicated, named volumes only (a bind mount is not one).
    assert_eq!(vols("db"), ["backups", "pgdata"]);
    assert_eq!(vols("web"), ["backups"]);
    assert!(vols("plain").is_empty());
}

#[test]
fn hostile_nesting_and_expansion_are_refused() {
    // Nesting inside one value, far past what a stack overflow needs.
    let deep = format!("{}x{}", "${A:-".repeat(30_000), "}".repeat(30_000));
    let e = run(&format!("services:\n  web:\n    image: \"{deep}\"\n"), &[]).unwrap_err();
    assert!(e.contains("nested"), "{e}");
    // Deeply nested YAML stops in the parser.
    for (open, close) in [("[", "]"), ("{a: ", "}")] {
        let yaml = format!("x-a: {}1{}\n", open.repeat(20_000), close.repeat(20_000));
        let e = run(&yaml, &[]).unwrap_err();
        assert!(e.contains("not valid YAML"), "{e}");
    }
    // Aliases of one large scalar, few enough to pass the alias ratio check.
    let yaml = format!(
        "x-a: &a \"{}\"\nx-b: [{}]\nservices:\n  web:\n    image: nginx\n",
        "y".repeat(100_000),
        ["*a"; 99].join(", ")
    );
    let e = run(&yaml, &[]).unwrap_err();
    assert!(e.contains("more than 4 MiB"), "{e}");
}
