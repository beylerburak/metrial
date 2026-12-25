//! Integration test with a real systemd (PID 1 in a privileged container). Runs only when
//! `METRIAL_TEST_SYSTEMD_IMAGE=mt-cronrt-systemd` is set (see `tests/docker/systemd/Dockerfile`).

use std::path::Path;

use super::*;
use crate::hosting::systemd_docker::{SdBox, image};

const DOMAIN: &str = "app.test";
const HOME: &str = "/var/www/vhosts/app.test";

fn spec(command: &str, port: u16) -> AppSpec {
    AppSpec {
        domain: DOMAIN.into(),
        process: None,
        user: "m1".into(),
        home: HOME.into(),
        workdir: ".".into(),
        command: command.into(),
        env: BTreeMap::from([("GREETING".into(), "hello \"world\" $x".into())]),
        port: Some(port),
        limits: Limits {
            memory_mb: Some(128),
            tasks_max: Some(64),
            ..Default::default()
        },
    }
}

fn http(b: &SdBox, port: u16, path: &str) -> Option<String> {
    let o = b.sh(&format!(
        "curl -sf --max-time 2 http://127.0.0.1:{port}{path}"
    ));
    o.status
        .success()
        .then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

#[test]
fn app_service_runs_sandboxed_and_restarts() {
    let Some(image) = image() else { return };
    let b = SdBox::start("rt", &image);
    let cfg = &b.cfg;
    b.add_user("m1", Path::new(HOME));
    // Another account's home must stay invisible; /etc must stay read-only.
    b.sh("mkdir -p /home/victim && echo secret > /home/victim/secret && chmod 755 /home/victim && chmod 644 /home/victim/secret");
    b.sh(&format!(
        "echo from-app > {HOME}/index.html && chown m1:m1 {HOME}/index.html"
    ));
    cfg.ensure_slice(
        "m1",
        &Limits {
            memory_mb: Some(512),
            ..Default::default()
        },
    )
    .unwrap();

    let port = pick_free_port(41000..=41100, &Default::default()).unwrap();
    let cmd = "(touch /etc/evil 2>/dev/null && echo write-escaped || echo write-denied); \
               (touch /tmp-check 2>/dev/null; true); \
               echo \"homes: $(ls /home | wc -l)\"; echo \"greeting: $GREETING\"; \
               touch ./started-marker; echo \"whoami: $(id -un) port=$PORT host=$HOST\"; \
               exec python3 -m http.server $PORT --bind $HOST";
    install(cfg, &spec(cmd, port), true).unwrap();

    // Serves HTTP on its port.
    let page = b.wait("http", 30, || http(&b, port, "/index.html"));
    assert_eq!(page.trim(), "from-app");

    // Status: active, pid, memory, uptime.
    let st = status(cfg, DOMAIN, None, "m1").unwrap();
    assert!(st.installed && st.is_running(), "{st:?}");
    let pid = st.pid.expect("main pid");
    assert!(st.memory_bytes.is_some_and(|m| m > 0));
    assert!(st.uptime_secs.is_some_and(|u| u < 60));

    // Runs as the user, in the user's slice, with the limits.
    assert_eq!(b.out(&format!("ps -o user= -p {pid}")), "m1");
    assert_eq!(
        b.out("ps -o user= -C python3"),
        "m1",
        "python runs as m1, not root"
    );
    assert_eq!(
        b.out(&format!(
            "systemctl show {} -p Slice --value",
            unit_name(DOMAIN)
        )),
        "metrial-m1.slice"
    );
    assert_eq!(
        b.out(&format!(
            "systemctl show {} -p MemoryMax --value",
            unit_name(DOMAIN)
        )),
        "134217728"
    );
    assert_eq!(b.out(&format!("stat -c %U {HOME}/started-marker")), "m1");

    // Sandbox: no writes outside the home, other homes hidden, env arrives intact.
    let log = logs(cfg, DOMAIN, None, "m1", 100).unwrap().join("\n");
    assert!(log.contains("write-denied"), "{log}");
    assert!(!log.contains("write-escaped"));
    assert!(log.contains("homes: 0"), "{log}");
    assert!(log.contains("greeting: hello \"world\" $x"), "{log}");
    assert!(log.contains("whoami: m1 port="), "{log}");
    assert!(log.contains("host=127.0.0.1"), "{log}");
    assert_eq!(
        b.out("ls /etc/evil 2>&1 | head -1"),
        "ls: cannot access '/etc/evil': No such file or directory"
    );
    // The env file is not readable by the unprivileged user.
    let env_path = cfg.env_dir.join(env_file_name(DOMAIN));
    assert_eq!(b.out(&format!("stat -c %a {}", env_path.display())), "600");

    // Restarts after a crash.
    b.sh("pkill -9 -u m1 python3");
    b.wait("restart after crash", 30, || {
        let s = status(cfg, DOMAIN, None, "m1").unwrap();
        (s.is_running() && s.pid != Some(pid) && s.restarts >= 1).then_some(())
    });
    b.wait("http after crash", 30, || http(&b, port, "/index.html"));

    // Stop / start / restart.
    stop(cfg, DOMAIN, None, "m1").unwrap();
    assert_eq!(
        status(cfg, DOMAIN, None, "m1").unwrap().active_state,
        "inactive"
    );
    assert!(http(&b, port, "/").is_none());
    start(cfg, DOMAIN, None, "m1").unwrap();
    b.wait("http after start", 30, || http(&b, port, "/index.html"));
    restart(cfg, DOMAIN, None, "m1").unwrap();
    b.wait("http after restart", 30, || http(&b, port, "/index.html"));

    // Update: new command and port; the unit is rewritten and restarted.
    let port2 = pick_free_port(41101..=41200, &Default::default()).unwrap();
    update(
        cfg,
        &spec("exec python3 -m http.server $PORT --bind $HOST", port2),
        true,
    )
    .unwrap();
    b.wait("http on new port", 30, || http(&b, port2, "/index.html"));
    assert!(http(&b, port, "/").is_none());

    // Remove: stopped, files gone.
    remove(cfg, DOMAIN, None, "m1").unwrap();
    assert!(!status(cfg, DOMAIN, None, "m1").unwrap().installed);
    assert!(http(&b, port2, "/").is_none());
    assert!(!env_path.exists());
}
