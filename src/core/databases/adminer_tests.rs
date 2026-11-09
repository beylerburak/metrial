//! Token and sweep behaviour against a real panel database. Runs only when
//! `METRIAL_ADMINER_TEST_DATABASE_URL` names a database called `metrial_adminer`.

use super::adminer::*;
use super::*;

async fn core() -> Option<Core> {
    let url = std::env::var("METRIAL_ADMINER_TEST_DATABASE_URL").ok()?;
    let db = sqlx::PgPool::connect(&url).await.unwrap();
    let name: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(name, "metrial_adminer", "test refuses any other database");
    sqlx::migrate!().run(&db).await.unwrap();
    Some(Core::new(
        db,
        std::sync::Arc::new(crate::hosting::HostingConfig::dev()),
    ))
}

fn payload(expires_at: i64) -> Redeemed {
    Redeemed {
        ui: Ui::Phpmyadmin,
        lang: Lang::Tr,
        driver: "server".into(),
        server: "127.0.0.1:3306".into(),
        username: "mt_tmp_00000010_deadbeef".into(),
        password: "pw".into(),
        db: "m1_shop".into(),
        expires_at,
    }
}

#[tokio::test]
async fn token_is_single_use_and_expires() {
    let Some(core) = core().await else {
        eprintln!("skipped: METRIAL_ADMINER_TEST_DATABASE_URL not set");
        return;
    };
    crate::core::crypto::init(&core.db).await.ok();
    let now = chrono::Utc::now().timestamp();

    // Redeem once: the credentials come back, the row is gone, a second try is refused.
    let token = mint(&core, &payload(now + 600), now).await.unwrap();
    let stored: String = sqlx::query_scalar("SELECT value FROM panel_settings WHERE key LIKE 'adminer\\_token:%' ORDER BY updated_at DESC LIMIT 1")
        .fetch_one(&core.db)
        .await
        .unwrap();
    assert!(
        !stored.contains("pw") && stored.contains("enc:v1:"),
        "payload is encrypted"
    );
    let got = redeem(&core, &token).await.unwrap();
    assert_eq!(got, payload(now + 600));
    assert!(redeem(&core, &token).await.is_err());

    // A wrong key does not open it, and the attempt burns the token.
    let token = mint(&core, &payload(now + 600), now).await.unwrap();
    let (id, _) = token.split_once('.').unwrap();
    let wrong = format!("{id}.{}", "ab".repeat(32));
    assert!(redeem(&core, &wrong).await.is_err());
    assert!(redeem(&core, &token).await.is_err());

    // An old token (minted a minute and a bit ago) is refused.
    let token = mint(&core, &payload(now + 600), now - TOKEN_SECONDS - 5)
        .await
        .unwrap();
    assert!(redeem(&core, &token).await.is_err());

    // A token whose temporary account already ended is refused too.
    let token = mint(&core, &payload(now - 1), now).await.unwrap();
    assert!(redeem(&core, &token).await.is_err());

    // Garbage is refused without touching the table.
    for bad in ["", "x", "0123456789abcdef.zz"] {
        assert!(redeem(&core, bad).await.is_err());
    }

    // The sweep removes tokens that expired unused.
    let _ = mint(&core, &payload(now + 600), now - TOKEN_SECONDS - 5)
        .await
        .unwrap();
    let _fresh = mint(&core, &payload(now + 600), now).await.unwrap();
    let swept = sweep(&core).await.unwrap();
    assert!(swept.tokens >= 1);
    let left: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM panel_settings WHERE key LIKE 'adminer\\_token:%'",
    )
    .fetch_one(&core.db)
    .await
    .unwrap();
    assert_eq!(left, 1, "the fresh token stays");
    sqlx::query("DELETE FROM panel_settings WHERE key LIKE 'adminer\\_token:%'")
        .execute(&core.db)
        .await
        .unwrap();
}
