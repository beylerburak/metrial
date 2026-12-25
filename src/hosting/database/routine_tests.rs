//! A MariaDB/MySQL dump carries everything a database holds besides its data, on every server
//! version the panel meets (see `tests.rs` for the variables; skipped without them).

use sqlx::{Connection, MySqlConnection};
use tokio::io::AsyncReadExt;

use super::url::AdminUrl;
use super::*;

fn env(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|v| !v.is_empty())
}

async fn customer(admin: &str, db: &CreatedDatabase) -> MySqlConnection {
    let a = AdminUrl::parse(admin).unwrap();
    let url = format!(
        "mysql://{}:{}@{}:{}/{}",
        db.user,
        db.password,
        a.host,
        a.port.unwrap(),
        db.name
    );
    MySqlConnection::connect(&url).await.unwrap()
}

async fn run(conn: &mut MySqlConnection, sql: &str) {
    super::raw_sql(sql).execute(conn).await.unwrap();
}

#[tokio::test]
async fn mysql_dump_restores_routines_triggers_views_and_events() {
    let Some(admin) = env("METRIAL_TEST_MYSQL_URL") else {
        eprintln!("skipped: METRIAL_TEST_MYSQL_URL not set");
        return;
    };
    let svc = DatabaseService::new(&DatabaseConfig {
        mysql_admin_url: Some(admin.clone()),
        mysql_user_host: "%".into(),
        mysqldump: env("METRIAL_TEST_MYSQLDUMP").unwrap_or_else(|| "mysqldump".into()),
        mysql_cli: env("METRIAL_TEST_MYSQL_CLI").unwrap_or_else(|| "mysql".into()),
        ..Default::default()
    });
    let n = std::process::id() % 10000;
    let (owner, other) = (format!("rt{n}"), format!("ro{n}"));
    let limit = DEFAULT_CONNECTION_LIMIT;
    let theirs = svc.create(Engine::Mysql, &other, "x", limit).await.unwrap();
    run(
        &mut customer(&admin, &theirs).await,
        "CREATE PROCEDURE neighbours_secret() SELECT 'hidden'",
    )
    .await;
    let db = svc
        .create(Engine::Mysql, &owner, "app", limit)
        .await
        .unwrap();
    let mut c = customer(&admin, &db).await;
    for sql in [
        "CREATE TABLE t (id int PRIMARY KEY, v int)",
        "CREATE TRIGGER doubles BEFORE INSERT ON t FOR EACH ROW SET NEW.v = NEW.id * 2",
        "INSERT INTO t (id) VALUES (1), (2)",
        "CREATE FUNCTION plus_one(x int) RETURNS int DETERMINISTIC RETURN x + 1",
        "CREATE PROCEDURE `odd``name`() SELECT plus_one(COUNT(*)) FROM t",
        "CREATE VIEW v AS SELECT plus_one(v) AS w FROM t",
        "CREATE EVENT nightly ON SCHEDULE EVERY 1 DAY DO DELETE FROM t WHERE id < 0",
    ] {
        run(&mut c, sql).await;
    }
    c.close().await.unwrap();

    let mut sql = String::new();
    let mut dump = svc.export(Engine::Mysql, &owner, &db.name).await.unwrap();
    dump.stdout.read_to_string(&mut sql).await.unwrap();
    dump.finish().await.unwrap();
    assert!(!sql.contains("neighbours_secret"));
    let left = svc
        .temp_accounts_of(Engine::Mysql, &owner, &db.name)
        .await
        .unwrap();
    assert_eq!(left, Vec::<String>::new());

    // Into an empty database of the same name, as its own user.
    svc.delete(Engine::Mysql, &owner, &db.name).await.unwrap();
    let db = svc
        .create(Engine::Mysql, &owner, "app", limit)
        .await
        .unwrap();
    svc.import(
        Engine::Mysql,
        &owner,
        &db.name,
        &db.password,
        None,
        sql.as_bytes(),
    )
    .await
    .unwrap();
    let mut c = customer(&admin, &db).await;
    let called: i64 = sqlx::query_scalar("SELECT CAST(plus_one(41) AS SIGNED)")
        .fetch_one(&mut c)
        .await
        .unwrap();
    super::raw_sql("CALL `odd``name`()")
        .fetch_one(&mut c)
        .await
        .unwrap();
    run(&mut c, "INSERT INTO t (id) VALUES (5)").await;
    let view: i64 = sqlx::query_scalar("SELECT CAST(SUM(w) AS SIGNED) FROM v")
        .fetch_one(&mut c)
        .await
        .unwrap();
    let events: i64 = sqlx::query_scalar(
        "SELECT CAST(COUNT(*) AS SIGNED) FROM information_schema.events \
         WHERE event_schema = DATABASE()",
    )
    .fetch_one(&mut c)
    .await
    .unwrap();
    c.close().await.unwrap();
    svc.delete(Engine::Mysql, &owner, &db.name).await.unwrap();
    svc.delete(Engine::Mysql, &other, &theirs.name)
        .await
        .unwrap();
    // 3 + 5 + 11: the data came back and the trigger fires again.
    assert_eq!((called, view, events), (42, 19, 1));
}
