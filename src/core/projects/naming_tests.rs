//! With a database (`METRIAL_TEST_DATABASE_URL`, a throwaway one): a project's life without a
//! domain, with one added, taken away and changed.

use std::path::{Path, PathBuf};

use super::*;
use crate::core::{apps, customers, domains, plans};

fn files(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .map(|d| d.map(|e| e.unwrap().file_name().into_string().unwrap()))
        .into_iter()
        .flatten()
        .filter(|n| !n.starts_with('.'))
        .collect();
    out.sort();
    out
}

fn read(p: PathBuf) -> String {
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn named(name: &str, domain: &str) -> NewProject {
    NewProject {
        admin_only: None,
        customer_id: None,
        plan_id: None,
        name: (!name.is_empty()).then(|| name.into()),
        domain: domain.into(),
        php_enabled: Some(false),
        starts_at: None,
        ends_at: None,
        features: None,
    }
}

#[tokio::test]
async fn a_project_without_a_domain_gets_and_loses_one() {
    let Some(url) = crate::test_env::server_url("METRIAL_TEST_DATABASE_URL") else {
        return;
    };
    let db = sqlx::PgPool::connect(&url).await.unwrap();
    sqlx::migrate!().run(&db).await.unwrap();
    crate::core::crypto::init(&db).await.ok();
    let temp = tempfile::tempdir().unwrap();
    let mut cfg = crate::hosting::HostingConfig::dev();
    cfg.vhosts_root = temp.path().join("vhosts");
    cfg.nginx_sites = temp.path().join("nginx/sites");
    cfg.tls_dir = temp.path().join("tls");
    cfg.php_pool_dir = temp.path().join("php").display().to_string();
    let mut core = Core::new(db.clone(), std::sync::Arc::new(cfg.clone()));
    let mut systemd = crate::hosting::systemd::SystemdConfig::dev();
    systemd.unit_dir = temp.path().join("units");
    systemd.env_dir = temp.path().join("env");
    core.systemd = std::sync::Arc::new(systemd);
    let tag = format!("{:x}", chrono::Utc::now().timestamp_micros());
    let actor = Actor::Cli;
    let title = format!("Şube {tag}");
    let address = format!("s-{tag}.example.com");
    let confirm = |s: &str| s.to_string();

    // Opened with a name alone.
    assert!(create(&core, &actor, named("", "")).await.is_err());
    let p = create(&core, &actor, named(&title, "")).await.unwrap();
    let key = format!("sube-{tag}.metrial.internal");
    assert_eq!((p.domain.as_str(), p.address.as_deref()), (&*key, None));
    assert_eq!(p.label(), title);
    assert_eq!(resolve(&core, &title.to_uppercase()).await.unwrap(), p.id);
    let twin = create(&core, &actor, named(&title.to_lowercase(), "")).await;
    assert!(matches!(twin, Err(CoreError::Conflict(_))), "name taken");
    // Another name with the same slug gets a number.
    let other = create(&core, &actor, named(&format!("Sube-{tag}"), ""))
        .await
        .unwrap();
    assert_eq!(other.domain, format!("sube-{tag}-2.metrial.internal"));

    // It is a site like any other: an app runs in it.
    let main = domains::resolve(&core, &key).await.unwrap();
    // The project's name stands for its main domain, except where a domain is removed.
    let spaced = format!("  {} ", title.to_uppercase());
    assert_eq!(domains::resolve(&core, &spaced).await.unwrap(), main);
    assert!(domains::resolve(&core, "no such project").await.is_err());
    assert!(domains::resolve_exact(&core, &title).await.is_err());
    assert_eq!(domains::resolve_exact(&core, &key).await.unwrap(), main);
    let v = domains::get(&core, main).await.unwrap();
    assert!(v.private && v.dns_records.is_empty());
    assert!(domains::self_signed(&core, &actor, main).await.is_err());
    assert!(
        domains::issue_with(
            &core,
            &actor,
            domains::SslIssue {
                id: main,
                ..Default::default()
            }
        )
        .await
        .is_err(),
        "no certificate for a private name"
    );
    assert!(
        crate::core::mail::domains_of(&core, p.id)
            .await
            .unwrap()
            .is_empty()
    );
    let app: apps::RuntimeChange =
        serde_json::from_value(serde_json::json!({"runtime": "node", "command": "node a.js"}))
            .unwrap();
    apps::set(
        &core,
        &actor,
        apps::RuntimeChange {
            domain_id: main,
            ..app
        },
    )
    .await
    .unwrap();
    let units = files(&temp.path().join("units"));
    assert!(units.iter().any(|u| u.contains("sube-")), "{units:?}");
    let vhost = || read(cfg.nginx_sites.join(format!("{key}.conf")));
    assert!(vhost().contains(&format!("server_name {key}")));

    // A customer's needs a domain; a private name is nobody's to type.
    let customer = customers::create(
        &core,
        &actor,
        customers::NewCustomer {
            name: "Names".into(),
            email: format!("names-{tag}@example.test"),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let plan = plans::create(
        &core,
        &actor,
        plans::NewPlan {
            php_version: "8.2".into(),
            ..plans::NewPlan::named(format!("Names {tag}"))
        },
    )
    .await
    .unwrap();
    let give = ProjectChanges {
        plan_id: Some(Some(plan.id)),
        customer_id: Some(Some(customer.id)),
        ..Default::default()
    };
    let refused = update(&core, &actor, p.id, give.clone()).await;
    assert!(matches!(refused, Err(CoreError::Conflict(_))));
    let theirs = NewProject {
        admin_only: None,
        customer_id: Some(customer.id),
        plan_id: Some(plan.id),
        ..named("X", "x.test")
    };
    assert!(create(&core, &actor, theirs).await.is_err());
    assert!(
        create(&core, &actor, named("", "a.metrial.internal"))
            .await
            .is_err()
    );

    // The first domain is the address of the same site: same row, same units, same vhost file.
    let add = |name: &str| domains::NewDomain {
        kind: Some("domain".into()),
        ..domains::NewDomain::plain(p.id, name)
    };
    let v = domains::add(&core, &actor, add(&address)).await.unwrap();
    assert_eq!((v.domain.id, v.domain.kind.as_str()), (main, "main"));
    assert!(!v.private);
    assert_eq!(files(&temp.path().join("units")), units);
    assert_eq!(
        files(&cfg.nginx_sites),
        [format!("{}.conf", other.domain), format!("{key}.conf")]
    );
    assert!(vhost().contains(&format!("server_name {address}")));
    assert!(vhost().contains("proxy_pass"), "still the app");
    let p = find(&core, p.id).await.unwrap();
    assert_eq!(
        (p.domain.as_str(), p.address.as_deref()),
        (&*key, Some(&*address))
    );
    assert_eq!(resolve(&core, &address).await.unwrap(), p.id);
    // The next one is a site of its own.
    let second = domains::add(&core, &actor, add(&format!("t-{tag}.example.com")))
        .await
        .unwrap();
    assert_eq!(second.domain.kind, "domain");

    // Suspending and resuming writes the same file, not a second one.
    for change in [true, false] {
        if change {
            suspend(&core, &actor, p.id).await.unwrap();
            assert!(!vhost().contains("proxy_pass"));
        } else {
            resume(&core, &actor, p.id).await.unwrap();
            assert!(vhost().contains("proxy_pass"));
        }
        assert!(vhost().contains(&format!("server_name {address}")));
        assert_eq!(files(&cfg.nginx_sites).len(), 3);
    }

    // Renamed; the server side does not move.
    let rename = |n: Option<&str>| ProjectChanges {
        name: Some(n.map(str::to_string)),
        ..Default::default()
    };
    let p = update(&core, &actor, p.id, rename(Some(&format!("New {tag}"))))
        .await
        .unwrap();
    assert_eq!(
        (p.label(), p.domain.as_str()),
        (&*format!("New {tag}"), &*key)
    );
    assert!(update(&core, &actor, p.id, rename(None)).await.is_err());
    assert!(
        update(&core, &actor, p.id, rename(Some(&other.domain)))
            .await
            .is_err()
    );

    // The address goes, the site stays.
    let gone = domains::remove(
        &core,
        &actor,
        domains::RemoveDomain {
            id: main,
            confirm: confirm(&address),
        },
    )
    .await
    .unwrap();
    assert_eq!(gone.name, address);
    let v = domains::get(&core, main).await.unwrap();
    assert!(v.private && v.domain.name == key);
    assert!(vhost().contains(&format!("server_name {key}")));
    assert!(vhost().contains("proxy_pass"));
    assert_eq!(files(&temp.path().join("units")), units);
    assert!(
        domains::remove(
            &core,
            &actor,
            domains::RemoveDomain {
                id: main,
                confirm: key.clone()
            }
        )
        .await
        .is_err(),
        "nothing to remove"
    );
    // The name is free again.
    let q = create(&core, &actor, named(&format!("Q {tag}"), &address))
        .await
        .unwrap();
    assert_eq!(q.address.as_deref(), Some(&*address));
    assert_eq!(q.domain, format!("q-{tag}.metrial.internal"));
    let taken = create(&core, &actor, named(&format!("R {tag}"), &address)).await;
    assert!(matches!(taken, Err(CoreError::Conflict(_))));
    assert!(
        !cfg.vhosts_root
            .join(format!("r-{tag}.metrial.internal"))
            .exists()
    );

    // With a domain it can go to a customer.
    let given = update(&core, &actor, q.id, give).await.unwrap();
    assert_eq!(given.customer_id, Some(customer.id));
    // It goes by that domain from then on, and keeps it.
    assert_eq!(given.label(), address);
    let kept = domains::RemoveDomain {
        id: domains::resolve(&core, &address).await.unwrap(),
        confirm: confirm(&address),
    };
    assert!(domains::remove(&core, &actor, kept).await.is_err());

    // A project with a domain and no name can take one and drop it again.
    let old = create(&core, &actor, named("", &format!("old-{tag}.test")))
        .await
        .unwrap();
    assert_eq!(
        (old.name.as_deref(), old.address.as_deref()),
        (None, Some(&*old.domain))
    );
    let o = update(&core, &actor, old.id, rename(Some(&format!("Old {tag}"))))
        .await
        .unwrap();
    assert_eq!(o.label(), format!("Old {tag}"));
    let o = update(&core, &actor, old.id, rename(None)).await.unwrap();
    assert_eq!(o.label(), old.domain);
    let m = domains::resolve(&core, &old.domain).await.unwrap();
    assert!(
        domains::remove(
            &core,
            &actor,
            domains::RemoveDomain {
                id: m,
                confirm: old.domain.clone()
            }
        )
        .await
        .is_err(),
        "its folder is named after the domain: it goes with the project"
    );

    // Deleted by any of its names.
    for (id, typed) in [
        (p.id, format!("New {tag}")),
        (q.id, address.clone()),
        (other.id, other.domain.clone()),
        (old.id, old.domain.clone()),
    ] {
        let wrong = RemoveProject {
            id,
            confirm: "x".into(),
        };
        assert!(remove(&core, &actor, wrong).await.is_err());
        remove(&core, &actor, RemoveProject { id, confirm: typed })
            .await
            .unwrap();
    }
    assert!(files(&cfg.nginx_sites).is_empty());
    assert!(files(&cfg.vhosts_root).is_empty());
}
