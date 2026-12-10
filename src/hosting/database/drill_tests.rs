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
