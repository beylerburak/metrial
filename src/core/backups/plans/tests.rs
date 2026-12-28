use super::*;

fn at(s: &str) -> DateTime<Utc> {
    s.parse().unwrap()
}

fn input() -> PlanInput {
    serde_json::from_value(json!({"name": "Nightly", "frequency": "daily"})).unwrap()
}

fn plan(frequency: &str) -> Plan {
    let i = input();
    Plan {
        id: 1,
        name: i.name,
        enabled: true,
        destination_id: None,
        destination_name: "Local storage".into(),
        destination_kind: "local".into(),
        frequency: frequency.into(),
        every_hours: 6,
        times: vec!["03:00".into(), "03:30".into(), "15:45".into()],
        hour: 2,
        minute: 15,
        weekday: 3,
        day_of_month: 8,
        mode: "incremental".into(),
        keep_last: 0,
        keep_daily: 7,
        keep_weekly: 4,
        keep_monthly: 0,
        include_panel: true,
        subscriptions: "all".into(),
        content: Content::default(),
        excludes: vec![],
        concurrency: 1,
        selected: vec![],
        last_run: None,
        next_run: None,
        created_at: Utc::now(),
        updated_at: Utc::now(),
    }
}

#[test]
fn defaults_of_a_minimal_input_are_sane() {
    let mut i = input();
    assert!(validate(&mut i).is_ok());
    assert!(i.enabled && i.include_panel);
    assert_eq!(i.subscriptions, "all");
    assert_eq!(i.mode, "incremental");
    assert_eq!(
        (i.hour, i.minute, i.keep_daily, i.keep_weekly),
        (3, 0, 7, 4)
    );
    assert_eq!(i.content, Content::default());
}

#[test]
fn validation() {
    type Change = Box<dyn Fn(&mut PlanInput)>;
    let cases: Vec<Change> = vec![
        Box::new(|p| p.name = " ".into()),
        Box::new(|p| p.frequency = "hourly".into()),
        Box::new(|p| p.every_hours = 5),
        Box::new(|p| {
            p.frequency = "times".into();
            p.times = vec![];
        }),
        Box::new(|p| {
            p.frequency = "times".into();
            p.times = vec!["24:00".into()];
        }),
        Box::new(|p| {
            p.frequency = "times".into();
            p.times = vec!["3:00".into()];
        }),
        Box::new(|p| p.mode = "mirror".into()),
        Box::new(|p| p.minute = 60),
        Box::new(|p| p.weekday = 0),
        Box::new(|p| p.day_of_month = 29),
        Box::new(|p| {
            p.keep_daily = 0;
            p.keep_weekly = 0;
        }),
        Box::new(|p| p.subscriptions = "some".into()),
        Box::new(|p| {
            p.subscriptions = "none".into();
            p.include_panel = false;
        }),
        Box::new(|p| {
            p.content = Content {
                files: false,
                databases: false,
                mail: false,
            }
        }),
        Box::new(|p| p.concurrency = 5),
        Box::new(|p| p.excludes = vec!["../x".into()]),
        Box::new(|p| {
            let s = PlanSubscription {
                subscription_id: 4,
                domain: String::new(),
                listed: true,
                content: Content::default(),
            };
            p.selected = vec![s.clone(), s];
        }),
    ];
    for (i, change) in cases.iter().enumerate() {
        let mut p = input();
        change(&mut p);
        assert!(validate(&mut p).is_err(), "case {i}");
    }
    // Only the panel: no subscription content needed.
    let mut p = input();
    p.subscriptions = "none".into();
    p.content = Content {
        files: false,
        databases: false,
        mail: false,
    };
    assert!(validate(&mut p).is_ok());
    // Times are sorted and deduplicated; entries that change nothing are dropped.
    let mut p = input();
    p.frequency = "times".into();
    p.times = vec!["15:00".into(), "03:00".into(), "15:00".into()];
    p.selected = vec![PlanSubscription {
        subscription_id: 9,
        domain: String::new(),
        listed: false,
        content: Content::default(),
    }];
    validate(&mut p).unwrap();
    assert_eq!(p.times, vec!["03:00", "15:00"]);
    assert!(p.selected.is_empty());
}

#[test]
fn every_n_hours_counts_from_the_start_hour() {
    let p = plan("hours"); // every 6 h from 02:15
    assert_eq!(
        due_slot(&p, at("2026-11-08T02:15:00Z")).as_deref(),
        Some("2026-11-08T02")
    );
    assert_eq!(
        due_slot(&p, at("2026-11-08T08:40:00Z")).as_deref(),
        Some("2026-11-08T08")
    );
    assert_eq!(
        due_slot(&p, at("2026-11-08T20:59:00Z")).as_deref(),
        Some("2026-11-08T20")
    );
    assert_eq!(due_slot(&p, at("2026-11-08T08:14:00Z")), None);
    assert_eq!(due_slot(&p, at("2026-11-08T09:20:00Z")), None);
    let mut hourly = plan("hours");
    hourly.every_hours = 1;
    hourly.minute = 0;
    assert_eq!(
        due_slot(&hourly, at("2026-11-08T17:00:00Z")).as_deref(),
        Some("2026-11-08T17")
    );
}

#[test]
fn times_of_day_are_separate_slots() {
    let p = plan("times");
    assert_eq!(
        due_slot(&p, at("2026-11-08T03:10:00Z")).as_deref(),
        Some("2026-11-08T03:00")
    );
    assert_eq!(
        due_slot(&p, at("2026-11-08T03:31:00Z")).as_deref(),
        Some("2026-11-08T03:30")
    );
    assert_eq!(due_slot(&p, at("2026-11-08T15:44:00Z")), None);
    assert_eq!(
        due_slot(&p, at("2026-11-08T15:50:00Z")).as_deref(),
        Some("2026-11-08T15:45")
    );
    assert_eq!(due_slot(&p, at("2026-11-08T16:00:00Z")), None);
}

#[test]
fn daily_weekly_monthly() {
    let p = plan("daily");
    assert_eq!(
        due_slot(&p, at("2026-11-08T02:20:00Z")).as_deref(),
        Some("2026-11-08")
    );
    assert_eq!(due_slot(&p, at("2026-11-08T03:20:00Z")), None);
    let w = plan("weekly"); // Wednesday
    assert_eq!(due_slot(&w, at("2026-11-08T02:20:00Z")), None);
    assert_eq!(
        due_slot(&w, at("2026-11-11T02:20:00Z")).as_deref(),
        Some("2026-11-11")
    );
    let m = plan("monthly"); // the 8th
    assert_eq!(
        due_slot(&m, at("2026-11-08T02:20:00Z")).as_deref(),
        Some("2026-11")
    );
    assert_eq!(due_slot(&m, at("2026-11-09T02:20:00Z")), None);
}

#[test]
fn next_runs() {
    let p = plan("hours");
    assert_eq!(
        next_run(&p, at("2026-11-08T02:16:00Z")),
        Some(at("2026-11-08T08:15:00Z"))
    );
    assert_eq!(
        next_run(&p, at("2026-11-08T02:00:00Z")),
        Some(at("2026-11-08T02:15:00Z"))
    );
    let t = plan("times");
    assert_eq!(
        next_run(&t, at("2026-11-08T03:10:00Z")),
        Some(at("2026-11-08T03:30:00Z"))
    );
    assert_eq!(
        next_run(&t, at("2026-11-08T16:00:00Z")),
        Some(at("2026-11-09T03:00:00Z"))
    );
    let w = plan("weekly");
    assert_eq!(
        next_run(&w, at("2026-11-08T12:00:00Z")),
        Some(at("2026-11-11T02:15:00Z"))
    );
    let m = plan("monthly");
    assert_eq!(
        next_run(&m, at("2026-11-08T12:00:00Z")),
        Some(at("2026-12-08T02:15:00Z"))
    );
}

#[test]
fn subscription_selection_and_overrides() {
    let subs: Vec<(i64, String)> = (1..=4).map(|i| (i, format!("s{i}.test"))).collect();
    let entry = |id: i64, listed: bool, mail: bool| PlanSubscription {
        subscription_id: id,
        domain: String::new(),
        listed,
        content: Content {
            files: true,
            databases: true,
            mail,
        },
    };
    let ids = |t: Vec<Target>| t.into_iter().map(|t| t.subscription_id).collect::<Vec<_>>();
    // "all subs, but no mail for 2 and 3"
    let mut p = plan("daily");
    p.selected = vec![entry(2, false, false), entry(3, false, false)];
    let t = targets(&p, &subs);
    assert_eq!(ids(t.clone()), vec![1, 2, 3, 4]);
    assert!(t[0].content.mail && !t[1].content.mail && !t[2].content.mail);
    // "all subs except 4, and for 1 no mail" (new subscriptions are included)
    p.subscriptions = "except".into();
    p.selected = vec![entry(4, true, true), entry(1, false, false)];
    let mut more = subs.clone();
    more.push((5, "new.test".into()));
    let t = targets(&p, &more);
    assert_eq!(ids(t.clone()), vec![1, 2, 3, 5]);
    assert!(!t[0].content.mail && t[1].content.mail);
    // "only 2 and 3"
    p.subscriptions = "only".into();
    p.selected = vec![entry(2, true, true), entry(3, true, true)];
    assert_eq!(ids(targets(&p, &more)), vec![2, 3]);
    // The plan's own content narrows the overrides; nothing left = not backed up.
    p.subscriptions = "all".into();
    p.content = Content {
        files: false,
        databases: false,
        mail: true,
    };
    p.selected = vec![entry(2, false, false)];
    assert_eq!(ids(targets(&p, &subs)), vec![1, 3, 4]);
    p.subscriptions = "none".into();
    assert!(targets(&p, &subs).is_empty());
}

#[test]
fn starts_within_covers_the_quiet_window_before_a_run() {
    use super::due::starts_within;
    use chrono::TimeZone;
    let p = plan("daily"); // 02:15 UTC
    let at = |h, m| Utc.with_ymd_and_hms(2026, 12, 11, h, m, 0).unwrap();
    let two_hours = chrono::Duration::minutes(120);
    assert!(starts_within(&p, at(0, 30), two_hours));
    assert!(
        starts_within(&p, at(2, 40), two_hours),
        "inside the running slot"
    );
    assert!(!starts_within(&p, at(23, 0), two_hours));
    assert!(!starts_within(&p, at(4, 0), two_hours));
    let mut off = plan("daily");
    off.enabled = false;
    assert!(!starts_within(&off, at(1, 0), two_hours));
}

/// With a database (`METRIAL_TEST_DATABASE_URL`, a throwaway one).
#[tokio::test]
async fn recovery_waits_for_a_busy_project() {
    let Some(url) = crate::test_env::server_url("METRIAL_TEST_DATABASE_URL") else {
        return;
    };
    let db = sqlx::PgPool::connect(&url).await.unwrap();
    let cfg = crate::hosting::HostingConfig::dev();
    let core = Core::new(db, std::sync::Arc::new(cfg));
    let (id, poll) = (2_000_000_001, std::time::Duration::from_millis(20));
    // Free: at once.
    run::wait_until_free(&core, id, poll).await.unwrap();

    let held = crate::core::backups::lock(&core, id).await.unwrap();
    let waiting = run::wait_until_free(&core, id, poll);
    tokio::pin!(waiting);
    let early = tokio::time::timeout(std::time::Duration::from_millis(300), &mut waiting).await;
    assert!(early.is_err(), "went on while the project was busy");
    drop(held);
    tokio::time::timeout(std::time::Duration::from_secs(10), waiting)
        .await
        .expect("still waiting after the project was free")
        .unwrap();
}

#[tokio::test]
async fn project_switches_keep_content_and_serialize_per_plan() {
    use crate::auth::admin_only_tests::{Scratch, world};
    let Some(url) = crate::test_env::server_url("METRIAL_TEST_DATABASE_URL") else {
        return;
    };
    let scratch = Scratch::new(&url).await;
    let w = world(&scratch.url).await;
    let core = &w.f.core;
    let first = w.f.own.subscription;
    let second = w.f.other.subscription;
    let owner = &Actor::Cli;
    let staff = Actor::Staff {
        id: w.staff_id,
        email: "staff@example.test".into(),
    };
    let settings = |subscriptions: &str| {
        let mut p = input();
        p.subscriptions = subscriptions.into();
        p.selected = vec![
            PlanSubscription {
                subscription_id: first,
                domain: String::new(),
                listed: true,
                content: Content {
                    mail: false,
                    ..Default::default()
                },
            },
            PlanSubscription {
                subscription_id: second,
                domain: String::new(),
                listed: true,
                content: Content {
                    databases: false,
                    ..Default::default()
                },
            },
        ];
        p
    };

    let plan = create(core, owner, settings("all")).await.unwrap().id;
    assert!(project_plans(core, &staff, first).await.is_err());
    assert!(set_project(core, &staff, first, plan, false).await.is_err());
    set_project(core, owner, first, plan, false).await.unwrap();
    // The other's dormant list flag did not take it out.
    assert!(project_plans(core, owner, second).await.unwrap()[0].included);
    set_project(core, owner, first, plan, true).await.unwrap();
    let (a, b) = tokio::join!(
        set_project(core, owner, first, plan, false),
        set_project(core, owner, second, plan, false),
    );
    assert!(!a.unwrap().included && !b.unwrap().included);
    let saved = get(core, plan).await.unwrap();
    assert_eq!(saved.subscriptions, "except");
    assert!(
        sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM backups WHERE id = $1)")
            .bind(w.f.own.backup)
            .fetch_one(&core.db)
            .await
            .unwrap()
    );
    for expected in settings("all").selected {
        let actual = saved
            .selected
            .iter()
            .find(|s| s.subscription_id == expected.subscription_id)
            .unwrap();
        assert!(actual.listed);
        assert_eq!(actual.content, expected.content);
    }

    update(core, owner, plan, settings("only")).await.unwrap();
    let (a, b) = tokio::join!(
        set_project(core, owner, first, plan, false),
        set_project(core, owner, second, plan, false),
    );
    assert_ne!(a.is_ok(), b.is_ok(), "{a:?} {b:?}");
    let saved = get(core, plan).await.unwrap();
    assert_eq!(saved.subscriptions, "only");
    assert_eq!(saved.selected.iter().filter(|s| s.listed).count(), 1);
    assert_eq!(saved.selected.len(), 2);
    let switched_off = if a.is_ok() { first } else { second };
    assert!(
        set_project(core, owner, switched_off, plan, true)
            .await
            .unwrap()
            .included
    );

    update(core, owner, plan, settings("none")).await.unwrap();
    for included in [false, true] {
        assert!(
            set_project(core, owner, first, plan, included)
                .await
                .is_err()
        );
    }
    core.db.close().await;
    scratch.remove().await;
}
