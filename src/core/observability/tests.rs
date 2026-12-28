//! Opt-in real nginx + Postgres test. Only the dedicated metrial_obs database is accepted.
use super::*;
use crate::core::{customers, plans, projects};
use std::{process::Command, sync::Arc};
struct Container(String);
impl Drop for Container {
    fn drop(&mut self) {
        let _ = Command::new("docker").args(["rm", "-f", &self.0]).output();
    }
}
fn docker(args: &[&str]) -> String {
    let o = Command::new("docker").args(args).output().unwrap();
    assert!(
        o.status.success(),
        "docker: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8_lossy(&o.stdout).trim().into()
}
#[tokio::test]
async fn real_nginx_incremental_stats_and_scope() {
    let Ok(url) = std::env::var("METRIAL_OBS_TEST_DATABASE_URL") else {
        return;
    };
    let db = sqlx::PgPool::connect(&url).await.unwrap();
    let name: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(name, "metrial_obs", "test refuses any other database");
    sqlx::migrate!().run(&db).await.unwrap();
    let temp = tempfile::tempdir().unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(temp.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut cfg = crate::hosting::HostingConfig::dev();
    cfg.vhosts_root = temp.path().join("vhosts");
    cfg.nginx_sites = temp.path().join("nginx/sites");
    cfg.tls_dir = temp.path().join("tls");
    cfg.php_pool_dir = temp.path().join("php").display().to_string();
    let mut core = Core::new(db.clone(), Arc::new(cfg));
    let mut systemd = crate::hosting::systemd::SystemdConfig::dev();
    systemd.unit_dir = temp.path().join("units");
    systemd.env_dir = temp.path().join("env");
    core.systemd = Arc::new(systemd);
    let suffix = std::process::id();
    let domain = format!("obs-{suffix}.test");
    let customer = customers::create(
        &core,
        &Actor::Cli,
        customers::NewCustomer {
            name: "Observability test".into(),
            email: format!("obs-{suffix}@example.test"),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let plan = plans::create(
        &core,
        &Actor::Cli,
        plans::NewPlan::named(format!("Obs {suffix}")),
    )
    .await
    .unwrap();
    let subscription = projects::create(
        &core,
        &Actor::Cli,
        projects::NewProject {
            admin_only: None,
            customer_id: Some(customer.id),
            plan_id: Some(plan.id),
            name: None,
            domain: domain.clone(),
            php_enabled: Some(false),
            starts_at: None,
            ends_at: None,
            features: None,
        },
    )
    .await
    .unwrap();
    let id = crate::core::domains::resolve(&core, &domain).await.unwrap();
    for p in [
        core.hosting.vhosts_root.clone(),
        core.hosting.vhosts_root.join(&domain),
        core.hosting.vhosts_root.join(&domain).join("httpdocs"),
        core.hosting.vhosts_root.join(&domain).join("logs"),
    ] {
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let cname = format!("mt-obs-nginx-{suffix}");
    let _container = Container(cname.clone());
    docker(&[
        "run",
        "-d",
        "--name",
        &cname,
        "-p",
        "127.0.0.1::80",
        "-v",
        &format!("{}:{}", temp.path().display(), temp.path().display()),
        "-v",
        &format!(
            "{}:/etc/nginx/conf.d:ro",
            core.hosting.nginx_sites.display()
        ),
        "nginx:1.29-alpine",
    ]);
    let port = docker(&["port", &cname, "80/tcp"]);
    let base = format!("http://{}", port.lines().next().unwrap());
    let client = reqwest::Client::new();
    let mut ready = false;
    for _ in 0..40 {
        if client.get(format!("{base}/")).send().await.is_ok() {
            ready = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert!(ready);
    // Remove the readiness request so assertions cover exactly the generated traffic.
    docker(&[
        "exec",
        &cname,
        "sh",
        "-c",
        &format!(
            "truncate -s0 {}/access.log",
            crate::hosting::observability::sitelogs::domain_dir(&core.hosting, &domain, &domain)
                .unwrap()
                .display()
        ),
    ]);
    for path in ["/", "/", "/missing", "/missing"] {
        let r = client
            .get(format!("{base}{path}"))
            .header(
                "User-Agent",
                if path == "/" { "browser" } else { "testbot" },
            )
            .send()
            .await
            .unwrap();
        assert_eq!(r.status().as_u16(), if path == "/" { 200 } else { 404 });
        let _ = r.bytes().await.unwrap();
    }
    traffic::collect(&core, id).await.unwrap();
    traffic::collect(&core, id).await.unwrap();
    let customer_actor = Actor::CustomerToken {
        token: "obs".into(),
        customer_id: customer.id,
    };
    let rows = stats(&core, &customer_actor, subscription.id, Some(id), 1)
        .await
        .unwrap();
    assert_eq!(rows.iter().map(|h| h.requests).sum::<u64>(), 4);
    assert_eq!(rows.iter().map(|h| h.bots).sum::<u64>(), 2);
    assert_eq!(rows[0].statuses, [0, 2, 0, 2, 0]);
    assert_eq!(rows[0].unique_ips, 1);
    assert!(rows[0].bytes > 0);
    let filtered = logs(
        &core,
        &customer_actor,
        id,
        LogQuery {
            status: Some(404),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(filtered.lines.len(), 2);
    let first = follow_poll(&core, &customer_actor, id, LogQuery::default(), None)
        .await
        .unwrap();
    assert_eq!(first.lines.len(), 4);
    for _ in 0..2 {
        let r = client.get(format!("{base}/missing")).send().await.unwrap();
        let _ = r.bytes().await.unwrap();
    }
    let next = follow_poll(
        &core,
        &customer_actor,
        id,
        LogQuery::default(),
        Some(first.cursor),
    )
    .await
    .unwrap();
    assert_eq!(
        next.lines.len(),
        2,
        "identical repeated log messages must not disappear"
    );
    traffic::collect(&core, id).await.unwrap();
    let outsider = Actor::CustomerToken {
        token: "other".into(),
        customer_id: customer.id + 10000,
    };
    assert!(matches!(
        logs(&core, &outsider, id, LogQuery::default()).await,
        Err(CoreError::NotFound(_))
    ));
    assert!(
        stats(&core, &outsider, subscription.id, None, 1)
            .await
            .is_err()
    );
    assert!(resources(&core, &outsider, subscription.id).await.is_err());
    assert!(uptime(&core, &outsider, id).await.is_err());
    let config = UptimeConfig {
        enabled: true,
        https: true,
        expected_status: 200,
        timeout_ms: 100,
    };
    configure(&core, &customer_actor, id, config.clone())
        .await
        .unwrap();
    // A .test hostname cannot resolve publicly: first failure creates exactly one notification.
    uptime::check(&core, id).await.unwrap();
    uptime::check(&core, id).await.unwrap();
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM notifications WHERE subscription_id=$1 AND kind='uptime.down'",
    )
    .bind(subscription.id)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(n, 1);
    configure(&core, &customer_actor, id, config).await.unwrap();
    let state: Option<bool> = sqlx::query_scalar("SELECT up FROM uptime_checks WHERE domain_id=$1")
        .bind(id)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(
        state,
        Some(false),
        "saving settings must preserve the transition baseline"
    );
    let actions: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM action_log WHERE subscription_id=$1 AND action='uptime.configure'",
    )
    .bind(subscription.id)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(actions, 2);
    docker(&[
        "exec",
        &cname,
        "sh",
        "-c",
        &format!(
            "truncate -s0 {}/access.log",
            crate::hosting::observability::sitelogs::domain_dir(&core.hosting, &domain, &domain)
                .unwrap()
                .display()
        ),
    ]);
    let r = client.get(format!("{base}/")).send().await.unwrap();
    let _ = r.bytes().await.unwrap();
    traffic::collect(&core, id).await.unwrap();
    assert_eq!(
        stats(&core, &Actor::Cli, subscription.id, None, 1)
            .await
            .unwrap()
            .iter()
            .map(|h| h.requests)
            .sum::<u64>(),
        7
    );
    // SQL cascades clean observations, then the isolated DB is dropped by the E2E runner.
    sqlx::query("DELETE FROM subscriptions WHERE id=$1")
        .bind(subscription.id)
        .execute(&db)
        .await
        .unwrap();
    sqlx::query("DELETE FROM customers WHERE id=$1")
        .bind(customer.id)
        .execute(&db)
        .await
        .unwrap();
    sqlx::query("DELETE FROM plans WHERE id=$1")
        .bind(plan.id)
        .execute(&db)
        .await
        .unwrap();
}
