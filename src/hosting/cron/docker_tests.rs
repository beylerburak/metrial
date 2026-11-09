//! Integration test with a real systemd (PID 1 in a privileged container). Runs only when
//! `METRIAL_TEST_SYSTEMD_IMAGE=mt-cronrt-systemd` is set (see `tests/docker/systemd/Dockerfile`).

use std::path::Path;

use super::*;
use crate::hosting::systemd_docker::{SdBox, image};

fn job(id: i64, schedule: &str, command: &str, timeout_secs: u32) -> CronJob {
    CronJob {
        id,
        user: "m1".into(),
        home: "/var/www/vhosts/a.test".into(),
        schedule: schedule.into(),
        command: command.into(),
        timeout_secs,
        limits: Limits::default(),
    }
}

#[test]
fn timer_job_runs_as_user_and_logs() {
    let Some(image) = image() else { return };
    let b = SdBox::start("cron", &image);
    let cfg = &b.cfg;
    b.add_user("m1", Path::new("/var/www/vhosts/a.test"));
    cfg.ensure_slice(
        "m1",
        &Limits {
            memory_mb: Some(256),
            tasks_max: Some(100),
            ..Default::default()
        },
    )
    .unwrap();

    // Timer-driven run: fires on the minute.
    let script = "id -un; pwd; echo to-stderr >&2; touch ./cron-ran; \
                  (touch /etc/cron-evil 2>/dev/null && echo escaped) || echo sandboxed";
    install(cfg, &job(1, "* * * * *", script, 60), true).unwrap();
    assert_eq!(is_enabled(cfg, "m1", 1).unwrap(), Some(true));
    let run = b.wait("timer run", 100, || {
        last_runs(cfg, "m1", 1, 5)
            .unwrap()
            .into_iter()
            .find(|r| r.exit_code == Some(0))
    });
    assert!(run.output_tail.contains("m1"), "{}", run.output_tail);
    assert!(run.output_tail.contains("/var/www/vhosts/a.test"));
    assert!(run.output_tail.contains("to-stderr"));
    assert!(run.output_tail.contains("sandboxed"));
    assert!(!run.output_tail.contains("escaped"));
    assert!(run.ended_ms.unwrap() >= run.started_ms);
    assert_eq!(
        b.out("stat -c %U /var/www/vhosts/a.test/cron-ran"),
        "m1",
        "file created by the job is owned by the user"
    );
    // The job ran inside the user's slice with its limits.
    assert_eq!(
        b.out("systemctl show metrial-cron-m1-1.service -p Slice --value"),
        "metrial-m1.slice"
    );
    assert_eq!(
        b.out("systemctl show metrial-m1.slice -p MemoryMax --value"),
        "268435456"
    );

    // Disable stops scheduling; run-now still works on demand.
    set_enabled(cfg, "m1", 1, false).unwrap();
    assert_eq!(is_enabled(cfg, "m1", 1).unwrap(), Some(false));
    assert_eq!(
        b.out("systemctl is-active metrial-cron-m1-1.timer || true"),
        "inactive"
    );

    // Failing job: exit code is reported.
    install(cfg, &job(2, "@yearly", "echo bad; exit 7", 60), false).unwrap();
    run_now(cfg, "m1", 2).unwrap();
    let run = b.wait("failing run", 30, || {
        last_runs(cfg, "m1", 2, 5)
            .unwrap()
            .into_iter()
            .next()
            .filter(|r| r.result != "running")
    });
    assert_eq!(run.exit_code, Some(7));
    assert_eq!(run.result, "exit-code");
    assert!(run.output_tail.contains("bad"));

    // Timeout kills the run.
    install(cfg, &job(3, "@yearly", "echo start; sleep 60", 2), false).unwrap();
    run_now(cfg, "m1", 3).unwrap();
    let run = b.wait("timeout", 30, || {
        last_runs(cfg, "m1", 3, 5)
            .unwrap()
            .into_iter()
            .next()
            .filter(|r| r.result != "running")
    });
    assert_eq!(run.result, "timeout", "{run:?}");
    assert!(run.output_tail.contains("start"));

    // Update changes the schedule; remove cleans up.
    install(cfg, &job(1, "0 3 * * *", "true", 60), true).unwrap();
    assert!(
        b.out("systemctl show metrial-cron-m1-1.timer -p TimersCalendar --value")
            .contains("03:00:00")
    );
    for id in [1, 2, 3] {
        remove(cfg, "m1", id).unwrap();
    }
    assert!(!cfg.unit_path("metrial-cron-m1-1.timer").exists());
    assert_eq!(
        b.out("systemctl list-unit-files 'metrial-cron-*' --no-legend | wc -l"),
        "0"
    );
}
