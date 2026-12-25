//! What an import may not do to the panel. Needs a throwaway database
//! (`METRIAL_TEST_DATABASE_URL`).
use crate::core::{Actor, Core, CoreError, domains, plans, subscriptions};
use std::sync::Arc;

async fn core() -> Option<Core> {
    let Ok(url) = std::env::var("METRIAL_TEST_DATABASE_URL") else {
        eprintln!("METRIAL_TEST_DATABASE_URL not set; skipping the import guard test");
        return None;
    };
    let db = sqlx::postgres::PgPoolOptions::new()
        .max_connections(4)
        .connect(&url)
        .await
        .unwrap();
    sqlx::migrate!().run(&db).await.unwrap();
    let mut core = Core::new(db, Arc::new(crate::hosting::HostingConfig::dev()));
    let mut mail = (*core.mail).clone();
    mail.hostname = "mx.guard-test.example".into();
    core.mail = Arc::new(mail);
    Some(core)
}

fn refused<T>(result: Result<T, CoreError>) {
    match result {
        Err(CoreError::Conflict(m)) => assert!(m.contains("reserved"), "{m}"),
        Err(e) => panic!("expected a refusal, got {e}"),
        Ok(_) => panic!("a server name was accepted"),
    }
}

#[tokio::test]
async fn imports_and_restores_cannot_take_the_servers_names() {
    let Some(core) = core().await else { return };
    let subscription = subscriptions::NewSubscription {
        customer_id: None,
        plan_id: 1,
        domain: "MX.guard-test.example.".into(),
        php_enabled: None,
        starts_at: None,
        ends_at: None,
    };
    refused(subscriptions::create_for_recovery(&core, &Actor::Cli, subscription).await);
    let domain = domains::NewDomain {
        subscription_id: 1,
        name: "mx.guard-test.example".into(),
        kind: Some("alias".into()),
        docroot: None,
        www: None,
        redirect_url: None,
        redirect_code: None,
        redirect_keep_path: None,
    };
    refused(domains::add_existing(&core, &Actor::Cli, domain).await);
}

#[tokio::test]
async fn a_plan_named_like_a_number_is_found_by_its_name() {
    let Some(core) = core().await else { return };
    let tag = chrono::Utc::now().timestamp_micros();
    let insert = "INSERT INTO plans (name, disk_mb, traffic_mb, max_domains, max_databases, \
                  max_mailboxes, php_version) VALUES ($1, 1, 1, 1, 1, 0, '8.3') RETURNING id";
    let first: i64 = sqlx::query_scalar(insert)
        .bind(format!("guard-{tag}"))
        .fetch_one(&core.db)
        .await
        .unwrap();
    let named = first.to_string();
    assert!(plans::find_by_name(&core, &named).await.unwrap().is_none());
    let second: i64 = sqlx::query_scalar(insert)
        .bind(&named)
        .fetch_one(&core.db)
        .await
        .unwrap();
    let found = plans::find_by_name(&core, &named).await.unwrap().unwrap();
    assert_eq!(found.id, second);
    sqlx::query("DELETE FROM plans WHERE id IN ($1, $2)")
        .bind(first)
        .bind(second)
        .execute(&core.db)
        .await
        .unwrap();
}
