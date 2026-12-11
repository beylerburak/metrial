//! Restore-test scratch databases against real servers (same switches as `tests.rs`): created
//! under their own name, an account that reaches that database and nothing else, counted,
//! listed, dropped (also twice).

use sqlx::{Connection, MySqlConnection, PgConnection};

use super::url::AdminUrl;
use super::*;

fn env(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|v| !v.is_empty())
}

fn url_with(base: &str, user: &str, password: &str, db: &str) -> String {
    let a = AdminUrl::parse(base).unwrap();
    let scheme = base.split("://").next().unwrap();
    format!(
        "{scheme}://{user}:{password}@{}:{}/{db}",
        a.host,
        a.port.unwrap()
    )
}

#[tokio::test]
async fn mysql_drill_database_is_isolated_and_dropped() {
    let Some(admin) = env("METRIAL_TEST_MYSQL_URL") else {
        eprintln!("skipped: METRIAL_TEST_MYSQL_URL not set");
        return;
    };
    let svc = DatabaseService::new(&DatabaseConfig {
        mysql_admin_url: Some(admin.clone()),
        mysql_user_host: "%".into(),
        ..Default::default()
    });
    let db = svc.drill_create(Engine::Mysql).await.unwrap();
    assert!(drill::check_name(&db.name).is_ok());
    assert_eq!(db.name, db.user);
    assert_eq!(svc.drill_tables(Engine::Mysql, &db.name).await.unwrap(), 0);
    assert!(
        svc.drill_list(Engine::Mysql)
            .await
            .unwrap()
            .contains(&db.name)
    );
    let mut conn = MySqlConnection::connect(&url_with(&admin, &db.user, &db.password, &db.name))
        .await
        .unwrap();
    sqlx::query("CREATE TABLE t (id INT)")
        .execute(&mut conn)
        .await
        .unwrap();
    assert_eq!(svc.drill_tables(Engine::Mysql, &db.name).await.unwrap(), 1);
    sqlx::query("INSERT INTO t VALUES (1), (2), (3)")
        .execute(&mut conn)
        .await
        .unwrap();
    assert_eq!(svc.drill_rows(Engine::Mysql, &db.name).await.unwrap(), 3);
    // A view does not count; on MariaDB a system-versioned table is a table.
    sqlx::query("CREATE VIEW v AS SELECT * FROM t")
        .execute(&mut conn)
        .await
        .unwrap();
    assert_eq!(svc.drill_tables(Engine::Mysql, &db.name).await.unwrap(), 1);
    let version: String = sqlx::query_scalar("SELECT CAST(VERSION() AS CHAR)")
        .fetch_one(&mut conn)
        .await
        .unwrap();
    if version.to_ascii_lowercase().contains("mariadb") {
        sqlx::query("CREATE TABLE versioned (id INT) WITH SYSTEM VERSIONING")
            .execute(&mut conn)
            .await
            .unwrap();
        sqlx::query("INSERT INTO versioned VALUES (1), (2)")
            .execute(&mut conn)
            .await
            .unwrap();
        assert_eq!(svc.drill_tables(Engine::Mysql, &db.name).await.unwrap(), 2);
        assert_eq!(svc.drill_rows(Engine::Mysql, &db.name).await.unwrap(), 5);
    }
    // Nothing but its own database.
    assert!(
        sqlx::query("SELECT * FROM mysql.user LIMIT 1")
            .fetch_all(&mut conn)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("CREATE DATABASE mt_drill_escape")
            .execute(&mut conn)
            .await
            .is_err()
    );
    drop(conn);
    // Only scratch names are ever dropped.
    assert!(svc.drill_drop(Engine::Mysql, "mysql").await.is_err());
    svc.drill_drop(Engine::Mysql, &db.name).await.unwrap();
    svc.drill_drop(Engine::Mysql, &db.name).await.unwrap();
    assert!(
        !svc.drill_list(Engine::Mysql)
            .await
            .unwrap()
            .contains(&db.name)
    );
}

/// With the default account host (`localhost`) the scratch account must still work when the
/// server sees the panel at another address (a container, another machine): it is made for
/// that address, and dropping the scratch database removes it whatever its host is.
#[tokio::test]
async fn mysql_drill_account_follows_the_panels_address() {
    let Some(admin) = env("METRIAL_TEST_MYSQL_URL") else {
        eprintln!("skipped: METRIAL_TEST_MYSQL_URL not set");
        return;
    };
    let svc = DatabaseService::new(&DatabaseConfig {
        mysql_admin_url: Some(admin.clone()),
        mysql_user_host: "localhost".into(),
        ..Default::default()
    });
    let mut root = MySqlConnection::connect(&admin).await.unwrap();
    let seen: String = sqlx::query_scalar("SELECT CAST(SUBSTRING_INDEX(USER(), '@', -1) AS CHAR)")
        .fetch_one(&mut root)
        .await
        .unwrap();
    let db = svc.drill_create(Engine::Mysql).await.unwrap();
    let hosts: Vec<String> =
        sqlx::query_scalar("SELECT CAST(Host AS CHAR) FROM mysql.user WHERE User = ?")
            .bind(&db.user)
            .fetch_all(&mut root)
            .await
            .unwrap();
    assert_eq!(hosts, vec![seen], "one account, for the panel's address");
    let mut conn = MySqlConnection::connect(&url_with(&admin, &db.user, &db.password, &db.name))
        .await
        .expect("the scratch account logs in over the same route as the panel");
    sqlx::query("CREATE TABLE t (id INT)")
        .execute(&mut conn)
        .await
        .unwrap();
    drop(conn);
    svc.drill_drop(Engine::Mysql, &db.name).await.unwrap();
    let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM mysql.user WHERE User = ?")
        .bind(&db.user)
        .fetch_one(&mut root)
        .await
        .unwrap();
    assert_eq!(left, 0, "no account left");
}

/// An abandoned test (timeout) may leave its import client running: dropping the scratch
/// database ends its connections, also in the middle of a statement.
#[tokio::test]
async fn mysql_drill_drop_ends_a_running_import() {
    let Some(admin) = env("METRIAL_TEST_MYSQL_URL") else {
        eprintln!("skipped: METRIAL_TEST_MYSQL_URL not set");
        return;
    };
    let svc = DatabaseService::new(&DatabaseConfig {
        mysql_admin_url: Some(admin.clone()),
        mysql_user_host: "%".into(),
        ..Default::default()
    });
    let db = svc.drill_create(Engine::Mysql).await.unwrap();
    let mut conn = MySqlConnection::connect(&url_with(&admin, &db.user, &db.password, &db.name))
        .await
        .unwrap();
    sqlx::query("CREATE TABLE t (id INT)")
        .execute(&mut conn)
        .await
        .unwrap();
    let started = std::time::Instant::now();
    let running = tokio::spawn(async move {
        sqlx::query("INSERT INTO t SELECT SLEEP(30)")
            .execute(&mut conn)
            .await
    });
    // The statement runs on the server.
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    svc.drill_drop(Engine::Mysql, &db.name).await.unwrap();
    assert!(running.await.unwrap().is_err(), "the statement was ended");
    assert!(
        started.elapsed().as_secs() < 20,
        "it did not run to its end"
    );
    assert!(
        !svc.drill_list(Engine::Mysql)
            .await
            .unwrap()
            .contains(&db.name)
    );
}

#[tokio::test]
async fn postgres_drill_database_is_isolated_and_dropped() {
    let Some(admin) = env("METRIAL_TEST_PG_URL") else {
        eprintln!("skipped: METRIAL_TEST_PG_URL not set");
        return;
    };
    let svc = DatabaseService::new(&DatabaseConfig {
        pg_admin_url: Some(admin.clone()),
        ..Default::default()
    });
    let db = svc.drill_create(Engine::Postgres).await.unwrap();
    assert!(drill::check_name(&db.name).is_ok());
    assert_eq!(
        svc.drill_tables(Engine::Postgres, &db.name).await.unwrap(),
        0
    );
    assert!(
        svc.drill_list(Engine::Postgres)
            .await
            .unwrap()
            .contains(&db.name)
    );
    let mut conn = PgConnection::connect(&url_with(&admin, &db.user, &db.password, &db.name))
        .await
        .unwrap();
    sqlx::query("CREATE TABLE t (id INT)")
        .execute(&mut conn)
        .await
        .unwrap();
    assert_eq!(
        svc.drill_tables(Engine::Postgres, &db.name).await.unwrap(),
        1
    );
    sqlx::query("INSERT INTO t VALUES (1), (2), (3)")
        .execute(&mut conn)
        .await
        .unwrap();
    assert_eq!(svc.drill_rows(Engine::Postgres, &db.name).await.unwrap(), 3);
    drop(conn);
    // Not the maintenance database, nor anyone else's.
    assert!(
        PgConnection::connect(&url_with(&admin, &db.user, &db.password, "postgres"))
            .await
            .is_err()
    );
    assert!(svc.drill_drop(Engine::Postgres, "postgres").await.is_err());
    svc.drill_drop(Engine::Postgres, &db.name).await.unwrap();
    svc.drill_drop(Engine::Postgres, &db.name).await.unwrap();
    assert!(
        !svc.drill_list(Engine::Postgres)
            .await
            .unwrap()
            .contains(&db.name)
    );
}
