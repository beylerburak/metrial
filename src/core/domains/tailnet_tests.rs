//! The pure rules, and with a database (`METRIAL_TEST_DATABASE_URL`, a throwaway one) the switch
//! from end to end: what follows, what is refused and what the vhosts say.

use std::path::PathBuf;

use super::*;
use crate::core::{domains, projects};

#[test]
fn shared_files_and_redirects_bind_domains_together() {
    assert!(same_files(Some("httpdocs"), Some("httpdocs")));
    assert!(same_files(Some("httpdocs"), Some("httpdocs/admin")));
    assert!(same_files(Some("a/b"), Some("a")));
    assert!(!same_files(Some("httpdocs"), Some("httpdocs2")));
    assert!(!same_files(None, Some("httpdocs")));
    assert!(!same_files(None, None));
}

#[tokio::test]
async fn private_domains_and_what_follows_them() {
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
    let core = Core::new(db.clone(), std::sync::Arc::new(cfg.clone()));
    let actor = Actor::Cli;
    let tag = format!("{:x}", chrono::Utc::now().timestamp_micros());
    let name = |p: &str| format!("{p}-{tag}.example.com");
    let vhost = |n: &str| -> String {
        let path: PathBuf = cfg.nginx_sites.join(format!("{n}.conf"));
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    };
    let main_name = name("p");
    let project = projects::create(
        &core,
        &actor,
        projects::NewProject {
            admin_only: None,
            customer_id: None,
            plan_id: None,
            name: None,
            domain: main_name.clone(),
            php_enabled: Some(false),
            starts_at: None,
            ends_at: None,
            features: None,
        },
    )
    .await
    .unwrap();
    let main = domains::resolve(&core, &main_name).await.unwrap();
    let new = |n: &str, kind: &str| domains::NewDomain {
        kind: Some(kind.into()),
        ..domains::NewDomain::plain(project.id, n)
    };
    let alias = domains::add(&core, &actor, new(&name("alias"), "alias"))
        .await
        .unwrap()
        .domain;
    let old = domains::add(
        &core,
        &actor,
        domains::NewDomain {
            redirect_url: Some(format!("https://{main_name}/x")),
            ..new(&name("old"), "redirect")
        },
    )
    .await
    .unwrap()
    .domain;
    let apart = domains::add(&core, &actor, new(&name("apart"), "domain"))
        .await
        .unwrap()
        .domain;
    let public_vhost = vhost(&apart.name);
    let set = |id: i64, on: bool, confirm: Option<String>| SetPrivate {
        id,
        tailnet_only: on,
        confirm,
    };

    // Fails closed: no Tailscale address, no private domain.
    let refused = set_private(&core, &actor, set(main, true, None)).await;
    assert!(matches!(refused, Err(CoreError::Conflict(m)) if m.contains("Tailscale")));
    assert!(!domains::get(&core, main).await.unwrap().domain.tailnet_only);

    std::fs::write(cfg.nginx_sites.join(".metrial-tailnet"), "100.64.0.1\n").unwrap();
    let v = set_private(&core, &actor, set(main, true, None))
        .await
        .unwrap();
    assert!(v.domain.tailnet_only && !v.domain.http3);
    assert_eq!(v.dns_records.len(), 1);
    assert_eq!(v.dns_records[0].value, "100.64.0.1");
    for d in [&alias, &old] {
        let got = domains::get(&core, d.id).await.unwrap().domain;
        assert!(got.tailnet_only, "{} follows", got.name);
    }
    for n in [&main_name, &alias.name, &old.name] {
        let conf = vhost(n);
        assert!(crate::hosting::tailnet::is_private_conf(&conf), "{n}");
        assert!(!conf.contains("listen 80;"), "{n}: {conf}");
    }
    // The neighbour keeps its own listen lines and gains the Tailscale one.
    let apart_now = vhost(&apart.name);
    assert!(
        !domains::get(&core, apart.id)
            .await
            .unwrap()
            .domain
            .tailnet_only
    );
    assert_eq!(
        crate::hosting::tailnet::mirror(&apart_now, None),
        public_vhost
    );

    // Whatever writes a vhost afterwards keeps it private.
    let private = |n: &str| crate::hosting::tailnet::is_private_conf(&vhost(n));
    domains::self_signed(&core, &actor, main).await.unwrap();
    assert!(private(&main_name) && !vhost(&main_name).contains("quic"));
    projects::suspend(&core, &actor, project.id).await.unwrap();
    assert!(private(&main_name) && private(&alias.name) && private(&old.name));
    projects::resume(&core, &actor, project.id).await.unwrap();
    assert!(private(&main_name) && private(&alias.name) && private(&old.name));
    assert!(!vhost(&main_name).contains("listen 80;"));

    // What cannot be on a private domain.
    let http3 = domains::configure(
        &core,
        &actor,
        domains::SslOptions {
            id: main,
            force_https: None,
            hsts: None,
            http3: Some(true),
            auto_renew: None,
        },
    )
    .await;
    assert!(matches!(http3, Err(CoreError::Invalid(m)) if m.contains("HTTP/3")));
    let order = domains::issue_with(
        &core,
        &actor,
        domains::SslIssue {
            id: main,
            ..Default::default()
        },
    )
    .await;
    assert!(matches!(order, Err(CoreError::Invalid(m)) if m.contains("dns-01")));
    assert!(domains::probe(&core, &actor, main).await.is_err());

    // A new domain serving its files or its name is private, whatever it did not say.
    let second = domains::add(&core, &actor, new(&name("alias2"), "alias"))
        .await
        .unwrap()
        .domain;
    assert!(second.tailnet_only);
    let asked_public = domains::NewDomain {
        tailnet_only: Some(false),
        ..new(&name("alias3"), "alias")
    };
    let refused = domains::add(&core, &actor, asked_public).await;
    assert!(matches!(refused, Err(CoreError::Conflict(m)) if m.contains("publish")));
    let shared = domains::NewDomain {
        docroot: Some(format!("{}/sub", apart.docroot.clone().unwrap())),
        tailnet_only: Some(true),
        ..new(&name("inner"), "domain")
    };
    let refused = domains::add(&core, &actor, shared).await;
    assert!(matches!(refused, Err(CoreError::Conflict(m)) if m.contains("publicly")));

    // Publishing needs the name, and a public redirect may not give a private name away.
    let refused = set_private(&core, &actor, set(main, false, None)).await;
    assert!(matches!(refused, Err(CoreError::Invalid(_))));
    let refused = set_private(&core, &actor, set(old.id, false, Some(old.name.clone()))).await;
    assert!(matches!(refused, Err(CoreError::Conflict(m)) if m.contains("redirects")));
    let v = set_private(&core, &actor, set(main, false, Some(main_name.clone())))
        .await
        .unwrap();
    assert!(!v.domain.tailnet_only);
    assert!(
        !domains::get(&core, alias.id)
            .await
            .unwrap()
            .domain
            .tailnet_only
    );
    // The redirect stays private until asked.
    assert!(
        domains::get(&core, old.id)
            .await
            .unwrap()
            .domain
            .tailnet_only
    );
    set_private(&core, &actor, set(old.id, false, Some(old.name.clone())))
        .await
        .unwrap();
    assert_eq!(vhost(&apart.name), public_vhost, "byte for byte");
    assert!(!vhost(&main_name).contains("100.64."));

    // A copy of a private site (backup restore) is private from its first vhost on.
    let copy_name = name("copy");
    projects::create_for_recovery(
        &core,
        &actor,
        projects::NewProject {
            admin_only: None,
            customer_id: None,
            plan_id: None,
            name: None,
            domain: copy_name.clone(),
            php_enabled: Some(false),
            starts_at: None,
            ends_at: None,
            features: None,
        },
        projects::Hidden {
            private: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let copy = domains::resolve(&core, &copy_name).await.unwrap();
    assert!(domains::get(&core, copy).await.unwrap().domain.tailnet_only);
    assert!(private(&copy_name) && !vhost(&copy_name).contains("listen 80;"));

    // Mail and private exclude each other.
    sqlx::query("INSERT INTO mail_domains (domain_id, enabled) VALUES ($1, true)")
        .bind(apart.id)
        .execute(&db)
        .await
        .unwrap();
    let refused = set_private(&core, &actor, set(apart.id, true, None)).await;
    assert!(matches!(refused, Err(CoreError::Conflict(m)) if m.contains("mail")));
}
