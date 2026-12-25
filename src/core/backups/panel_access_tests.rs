//! Staff must not reach the panel's own backups (subscription 0). Needs a throwaway database
//! (`METRIAL_TEST_DATABASE_URL`).
use super::*;
use crate::core::actions::ActionFilter;
use crate::core::scoped;
use serde_json::json;
use std::sync::Arc;

#[tokio::test]
async fn panel_backups_are_the_admins_alone() {
    let Ok(url) = std::env::var("METRIAL_TEST_DATABASE_URL") else {
        eprintln!("METRIAL_TEST_DATABASE_URL not set; skipping the panel backup access test");
        return;
    };
    let db = sqlx::postgres::PgPoolOptions::new()
        .max_connections(4)
        .connect(&url)
        .await
        .unwrap();
    sqlx::migrate!().run(&db).await.unwrap();
    let core = Core::new(db, Arc::new(crate::hosting::HostingConfig::dev()));
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO backups(subscription_id, domain, status, mode) \
         VALUES (0, 'metrial-panel', 'succeeded', 'incremental') RETURNING id",
    )
    .fetch_one(&core.db)
    .await
    .unwrap();
    let mut taken = Entry::new("backup.panel");
    taken.set_target("backup", id);
    taken
        .finish(&core, &Actor::System, Ok::<_, CoreError>(()))
        .await
        .unwrap();
    let staff = Actor::Staff {
        id: 2,
        email: "s@x.test".into(),
    };
    let token = Actor::StaffToken {
        token: "t".into(),
        user_id: 2,
    };
    let forbidden = CoreError::forbidden();

    for actor in [&staff, &token] {
        let denied = [
            download(&core, actor, id).await.map(|_| ()),
            remove(&core, actor, id, true).await.map(|_| ()),
            recovery_key(&core, actor, id).await.map(|_| ()),
            restore(
                &core,
                actor,
                Restore {
                    id,
                    subscription_id: 1,
                    path: None,
                    safety_snapshot: false,
                    confirm: "x".into(),
                    mode: None,
                    database: None,
                    mailbox: None,
                    clone_domain: None,
                    passwords: Default::default(),
                },
            )
            .await
            .map(|_| ()),
            collect(&core, actor, 0, None).await.map(|_| ()),
        ];
        for result in denied {
            assert_eq!(result, Err(forbidden.clone()));
        }
        for (tool, args) in [
            ("backup_download", json!({"id": id})),
            ("backup_remove", json!({"id": id, "confirm": true})),
        ] {
            let call = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": {"name": tool, "arguments": args}});
            let reply = crate::mcp::handle(&core, actor, call).await.unwrap();
            assert_eq!(reply["result"]["isError"], json!(true), "{tool}: {reply}");
            assert!(reply.to_string().contains("forbidden"), "{tool}: {reply}");
        }
        for sub in [None, Some(0)] {
            let listed = scoped::backups(&core, actor, sub).await.unwrap();
            assert!(listed.iter().all(|b| b.subscription_id != 0));
        }
        let filter = ActionFilter {
            limit: Some(200),
            ..Default::default()
        };
        let page = scoped::actions(&core, actor, &filter).await.unwrap();
        assert!(
            page.items
                .iter()
                .all(|e| e.subscription_id != Some(0) && e.action != "backup.panel")
        );
    }
    // Nothing was removed, and the admin still sees the row and its history.
    let listed = scoped::backups(&core, &Actor::Cli, Some(0)).await.unwrap();
    assert!(listed.iter().any(|b| b.id == id));
    let filter = ActionFilter {
        action: Some("backup.panel".into()),
        ..Default::default()
    };
    let page = scoped::actions(&core, &Actor::Cli, &filter).await.unwrap();
    assert!(!page.items.is_empty());

    sqlx::query("DELETE FROM backups WHERE id = $1")
        .bind(id)
        .execute(&core.db)
        .await
        .unwrap();
}
