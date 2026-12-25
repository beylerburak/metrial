use super::*;

fn cfg() -> ContainerConfig {
    ContainerConfig {
        enabled: true,
        storage_dir: "/var/lib/metrial/containers".into(),
        podman: "/usr/bin/podman".into(),
        network: network::Backend::Slirp4netns,
        unit_seccomp: true,
        old_podman: false,
    }
}

fn sd() -> SystemdConfig {
    SystemdConfig {
        env_dir: "/etc/metrial/app-env".into(),
        ..SystemdConfig::dev()
    }
}

fn spec() -> ContainerSpec {
    ContainerSpec {
        domain: "app.example.com".into(),
        user: "m5".into(),
        home: "/var/www/vhosts/example.com".into(),
        port: 20123,
        container_port: 3000,
        source: Source::Build {
            context: "repo".into(),
            dockerfile: "Dockerfile".into(),
        },
        env: BTreeMap::from([
            ("NODE_ENV".into(), "production".into()),
            ("TOKEN".into(), "s3cret".into()),
        ]),
        volumes: vec![Volume {
            name: "data".into(),
            path: "volumes/data".into(),
            target: "/data".into(),
        }],
        limits: Limits {
            memory_mb: Some(256),
            ..Limits::default()
        },
        cap_add: Vec::new(),
        security: tier::Security::default(),
        tier: tier::Tier::Standard,
        build_limits: Some(crate::hosting::git::BuildLimits { memory_mb: 2048 }),
    }
}

const PODMAN: &str = "/usr/bin/podman --root /var/lib/metrial/containers/m5/storage --runroot /run/metrial-containers/m5 --cgroup-manager=cgroupfs --events-backend=file";

#[test]
fn app_unit_runs_rootless_in_the_slice() {
    let s = render_app(&cfg(), &sd(), &spec()).unwrap();
    for want in [
        "BindsTo=metrial-podman-m5.service\n",
        "User=m5\nGroup=m5\nSlice=metrial-m5.slice\n",
        "Environment=XDG_RUNTIME_DIR=/run/metrial-containers/m5 HOME=/var/www/vhosts/example.com\n",
        "ReadWritePaths=/var/www/vhosts/example.com /var/lib/metrial/containers/m5 /run/metrial-containers/m5\n",
        "ProtectHome=tmpfs\n",
        "EnvironmentFile=/etc/metrial/app-env/metrial-app-app.example.com.env\n",
        "ExecStartPre=/bin/mkdir -p \"/var/www/vhosts/example.com/volumes/data\"\n",
        &format!(
            "ExecStart={PODMAN} run --rm --replace --name metrial-app.example.com --cgroups=disabled --log-driver=none --pull=never --network slirp4netns --publish 127.0.0.1:20123:3000 --env PORT=3000 --env NODE_ENV --env TOKEN --volume \"/var/www/vhosts/example.com/volumes/data:/data\" localhost/metrial-app.example.com:latest\n"
        ),
        "Restart=on-failure\n",
        "MemoryMax=256M\n",
        "WantedBy=multi-user.target",
    ] {
        assert!(s.contains(want), "missing {want:?} in\n{s}");
    }
    // Never rootful, never secrets in the unit.
    for bad in [
        "s3cret",
        "production",
        "--privileged",
        "docker.sock",
        "User=root",
        "NoNewPrivileges",
    ] {
        assert!(!s.contains(bad), "{bad} in\n{s}");
    }
}

#[test]
fn build_and_pull_units() {
    let s = render_build(&cfg(), &sd(), &spec()).unwrap();
    assert!(s.contains(&format!(
        "ExecStart={PODMAN} build --pull=missing --force-rm --network slirp4netns --tag localhost/metrial-app.example.com:latest --file \"/var/www/vhosts/example.com/repo/Dockerfile\" --build-arg NODE_ENV --build-arg TOKEN \"/var/www/vhosts/example.com/repo\"\n"
    )), "{s}");
    assert!(s.contains("Type=oneshot\n") && s.contains("Slice=metrial-m5.slice\n"));
    assert!(!s.contains("s3cret"));
    let mut img = spec();
    img.source = Source::Image {
        reference: "docker.io/library/nginx:alpine".into(),
    };
    let b = render_build(&cfg(), &sd(), &img).unwrap();
    assert!(b.contains(&format!(
        "ExecStart={PODMAN} pull docker.io/library/nginx:alpine\n"
    )));
    let a = render_app(&cfg(), &sd(), &img).unwrap();
    assert!(a.contains("--pull=missing") && a.ends_with("WantedBy=multi-user.target\n"));
    assert!(a.contains(" docker.io/library/nginx:alpine\n"));
}

#[test]
fn holder_owns_the_runtime_folder() {
    let h = render_holder(&cfg(), "m5", Path::new("/var/www/vhosts/example.com")).unwrap();
    for want in [
        "Type=oneshot\nRemainAfterExit=yes\n",
        "RuntimeDirectory=metrial-containers/m5\n",
        "ReadWritePaths=/var/www/vhosts/example.com /var/lib/metrial/containers/m5\n",
        &format!("ExecStart={PODMAN} ps --quiet\n"),
    ] {
        assert!(h.contains(want), "missing {want:?} in\n{h}");
    }
    assert!(render_holder(&cfg(), "root", Path::new("/x")).is_err());
}

#[test]
fn validation() {
    let bad = |f: &dyn Fn(&mut ContainerSpec)| {
        let mut s = spec();
        f(&mut s);
        assert!(s.validate().is_err(), "{s:?}");
        assert!(render_app(&cfg(), &sd(), &s).is_err());
    };
    bad(&|s| s.domain = "bad domain".into());
    bad(&|s| s.user = "root".into());
    bad(&|s| s.home = "relative".into());
    bad(&|s| s.home = "/var/www/vhosts/a b".into());
    bad(&|s| s.port = 80);
    bad(&|s| s.container_port = 0);
    for k in [
        "PORT",
        "CONTAINERS_CONF",
        "XDG_RUNTIME_DIR",
        "PATH",
        "BAD KEY",
        "PODMAN_X",
    ] {
        bad(&|s| {
            s.env.insert(k.into(), "1".into());
        });
    }
    for (c, d) in [
        ("../x", "Dockerfile"),
        ("/abs", "Dockerfile"),
        ("repo", ""),
        ("repo", "../D"),
        ("repo", "."),
    ] {
        bad(&|s| {
            s.source = Source::Build {
                context: c.into(),
                dockerfile: d.into(),
            }
        });
    }
    bad(&|s| {
        s.source = Source::Image {
            reference: "nginx".into(), // not normalized
        }
    });
    bad(&|s| {
        s.source = Source::Image {
            reference: "docker://x".into(),
        }
    });
    for (n, p, t) in [
        ("Data", "v", "/data"),
        ("data", ".", "/data"),
        ("data", "../x", "/data"),
        ("data", "/etc", "/data"),
        ("data", "v", "data"),
        ("data", "v", "/"),
        ("data", "v", "/proc/x"),
        ("data", "v", "/a/../b"),
        ("data", "v", "/a:/b"),
        ("data", "v", "/a b"),
    ] {
        bad(&|s| {
            s.volumes = vec![Volume {
                name: n.into(),
                path: p.into(),
                target: t.into(),
            }]
        });
    }
    bad(&|s| {
        let v = s.volumes[0].clone();
        s.volumes.push(Volume {
            name: "other".into(),
            ..v
        })
    });
    let mut ok = spec();
    ok.source = Source::Build {
        context: ".".into(),
        dockerfile: "docker/web.Dockerfile".into(),
    };
    ok.volumes.clear();
    let s = render_app(&cfg(), &sd(), &ok).unwrap();
    assert!(!s.contains("ExecStartPre"));
    assert!(
        render_build(&cfg(), &sd(), &ok)
            .unwrap()
            .contains("/var/www/vhosts/example.com/docker/web.Dockerfile")
    );
}

#[test]
fn disabled_or_dev_mode() {
    let root = tempfile::tempdir().unwrap();
    let sd = SystemdConfig {
        unit_dir: root.path().join("units"),
        env_dir: root.path().join("env"),
        ..SystemdConfig::dev()
    };
    let mut cfg = ContainerConfig {
        enabled: false,
        storage_dir: root.path().join("containers"),
        podman: "/usr/bin/podman".into(),
        network: network::Backend::Slirp4netns,
        unit_seccomp: true,
        old_podman: false,
    };
    let mut s = spec();
    s.home = root.path().join("home");
    assert!(
        install(&cfg, &sd, false, &s, true, true).is_err(),
        "disabled"
    );
    cfg.enabled = true;
    assert_eq!(
        install(&cfg, &sd, false, &s, true, true).unwrap(),
        InstallReport::default()
    );
    for f in [
        "units/metrial-app-app.example.com.service",
        "units/metrial-build-app.example.com.service",
        "units/metrial-podman-m5.service",
        "units/metrial-m5.slice",
        "env/metrial-app-app.example.com.env",
        "containers/m5",
    ] {
        assert!(root.path().join(f).exists(), "{f}");
    }
    let env =
        std::fs::read_to_string(root.path().join("env/metrial-app-app.example.com.env")).unwrap();
    assert!(env.contains("TOKEN=\"s3cret\""));
    remove_build(&sd, "app.example.com").unwrap();
    assert!(
        !root
            .path()
            .join("units/metrial-build-app.example.com.service")
            .exists()
    );
    purge(&cfg, &sd, "m5").unwrap();
    purge(&cfg, &sd, "m5").unwrap();
    assert!(!root.path().join("containers/m5").exists());
    assert!(!root.path().join("units/metrial-podman-m5.service").exists());
    assert!(logs(&sd, "app.example.com", "m5", 10).unwrap().is_empty());
    assert!(logs(&sd, "a b", "m5", 10).is_err());
}

#[test]
fn target_and_name_rules() {
    for t in [
        "/data",
        "/app/uploads",
        "/var/lib/postgresql/data",
        "/run/app",
    ] {
        assert!(valid_target(t), "{t}");
    }
    for n in ["data", "pg-data", "a_1", "0"] {
        assert!(valid_volume_name(n), "{n}");
    }
    for n in ["", "-a", "A", "a b", &"a".repeat(33)] {
        assert!(!valid_volume_name(n), "{n}");
    }
}

#[test]
fn extended_site_container_gets_devices_caps_and_the_profile() {
    let mut s = spec();
    s.tier = tier::Tier::Extended;
    s.cap_add = vec!["SYS_ADMIN".into(), "NET_ADMIN".into()];
    s.security = tier::Security {
        devices: vec![
            tier::Device::parse("/dev/fuse").unwrap(),
            tier::Device::parse("/dev/net/tun").unwrap(),
        ],
        seccomp: tier::Seccomp::Extended,
        unmask: true,
        ..tier::Security::default()
    };
    let unit = render_app(&cfg(), &sd(), &s).unwrap();
    assert!(
        unit.contains(" --env TOKEN --cap-add SYS_ADMIN --cap-add NET_ADMIN --device /dev/fuse:/dev/fuse:rwm --device /dev/net/tun:/dev/net/tun:rwm --security-opt seccomp=/var/lib/metrial/containers/seccomp-extended.json --security-opt unmask=ALL --volume"),
        "{unit}"
    );
    assert!(unit.contains("User=m5\n"), "still rootless");
    assert!(!unit.contains("--privileged") && !unit.contains("unconfined"));
    // The same settings on a standard subscription are refused.
    s.tier = tier::Tier::Standard;
    assert!(render_app(&cfg(), &sd(), &s).is_err());
    // Site containers are never rootful: an AppArmor profile is refused even when trusted.
    s.tier = tier::Tier::Trusted;
    s.security.apparmor = Some("unconfined".into());
    assert!(render_app(&cfg(), &sd(), &s).is_err());
}

#[test]
fn debian_12_units_have_no_option_that_implies_no_new_privileges() {
    assert!(!seccomp_without_nnp("systemd 252 (252.39-1~deb12u2)\n+PAM"));
    assert!(seccomp_without_nnp("systemd 255 (255.4-1ubuntu8.19)\n"));
    assert!(seccomp_without_nnp("systemd 257 (257.13-1~deb13u1)\n"));
    assert!(
        seccomp_without_nnp(""),
        "no systemd: units are only rendered"
    );

    let home = Path::new("/var/www/vhosts/x.test");
    let new = service_base(&cfg(), "m7", home).unwrap();
    assert!(new.contains("RestrictAddressFamilies="));
    let old = ContainerConfig {
        unit_seccomp: false,
        ..cfg()
    };
    let old = service_base(&old, "m7", home).unwrap();
    for option in [
        "NoNewPrivileges",
        "ProtectKernelModules",
        "LockPersonality",
        "RestrictAddressFamilies",
    ] {
        assert!(!old.contains(option), "{option}: {old}");
    }
    assert!(old.contains("ProtectSystem=strict\n"));
    assert!(old.contains("CapabilityBoundingSet=~CAP_SYS_MODULE\n"));
}

#[test]
fn builds_on_podman_43_do_not_name_the_backend() {
    let build = |cfg: &ContainerConfig| render_build(cfg, &sd(), &spec()).unwrap();
    assert!(build(&cfg()).contains(" --network slirp4netns "));
    let old = ContainerConfig {
        old_podman: true,
        ..cfg()
    };
    assert!(build(&old).contains(" --network private "));
}
