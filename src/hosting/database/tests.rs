//! Integration tests against real servers. They run only when the test URLs are set:
//!
//! ```text
//! METRIAL_TEST_MYSQL_URL=mysql://root:rootpw@127.0.0.1:53306/   (container mt-dbphp-mariadb)
//! METRIAL_TEST_PG_URL=postgres://postgres:rootpw@127.0.0.1:55432/postgres (mt-dbphp-pg)
//! METRIAL_TEST_MYSQLDUMP / METRIAL_TEST_MYSQL_CLI  optional client wrappers (no host client)
//! ```

use sqlx::{Connection, MySqlConnection, PgConnection};

use super::*;

fn env(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|v| !v.is_empty())
}

fn unique(tag: &str) -> String {
    format!("{tag}{}", std::process::id() % 10000)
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

use super::url::AdminUrl;

async fn read_all(mut dump: Dump) -> String {
    use tokio::io::AsyncReadExt;
    let mut s = String::new();
    dump.stdout.read_to_string(&mut s).await.unwrap();
    dump.finish().await.unwrap();
    s
}

#[tokio::test]
async fn mysql_isolation_and_lifecycle() {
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
    assert_eq!(svc.enabled(), vec![Engine::Mysql]);
    let (oa, ob) = (unique("ta"), unique("tb"));
    let a = svc.create(Engine::Mysql, &oa, "shop").await.unwrap();
    let b = svc.create(Engine::Mysql, &ob, "shop").await.unwrap();
    assert_eq!(a.name, format!("{oa}_shop"));
    assert!(matches!(
        svc.create(Engine::Mysql, &oa, "shop").await,
        Err(DbError::AlreadyExists(_))
    ));
    // A decoy that only matches the unescaped `_` wildcard of A's grant.
    let decoy = format!("{oa}xshop");
    let mut root = MySqlConnection::connect(&admin).await.unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("CREATE DATABASE `{decoy}`")))
        .execute(&mut root)
        .await
        .unwrap();

    // A works in own database.
    let mut ca = MySqlConnection::connect(&url_with(&admin, &a.user, &a.password, &a.name))
        .await
        .unwrap();
    sqlx::query("CREATE TABLE t (id INT PRIMARY KEY, v TEXT)")
        .execute(&mut ca)
        .await
        .unwrap();
    sqlx::query("INSERT INTO t VALUES (1, 'hello')")
        .execute(&mut ca)
        .await
        .unwrap();
    // A cannot enter B's database or the decoy, nor read B via qualified names.
    for other in [&b.name, &decoy, &"mysql".to_string()] {
        let denied = async {
            let mut c =
                MySqlConnection::connect(&url_with(&admin, &a.user, &a.password, other)).await?;
            sqlx::query("SHOW TABLES").execute(&mut c).await
        };
        assert!(denied.await.is_err(), "{} reached {other}", a.user);
    }
    assert!(
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "CREATE TABLE `{}`.x (i INT)",
            b.name
        )))
        .execute(&mut ca)
        .await
        .is_err()
    );
    // Not allowed to grant or create users.
    assert!(
        sqlx::query("CREATE USER zzz IDENTIFIED BY 'x'")
            .execute(&mut ca)
            .await
            .is_err()
    );

    // Listing is per owner and reports size.
    let list = svc.list(&oa).await.unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, a.name);
    assert!(list[0].size_bytes > 0);

    // Cross-owner operations are refused before any SQL.
    assert!(svc.delete(Engine::Mysql, &ob, &a.name).await.is_err());
    assert!(
        svc.change_password(Engine::Mysql, &ob, &a.name)
            .await
            .is_err()
    );

    // Password change invalidates the old password.
    let new_pw = svc
        .change_password(Engine::Mysql, &oa, &a.name)
        .await
        .unwrap();
    assert!(
        MySqlConnection::connect(&url_with(&admin, &a.user, &a.password, &a.name))
            .await
            .is_err()
    );
    MySqlConnection::connect(&url_with(&admin, &a.user, &new_pw, &a.name))
        .await
        .unwrap();

    // Export, import into B (as B's user), verify.
    let sql = read_all(svc.export(Engine::Mysql, &oa, &a.name).unwrap()).await;
    assert!(sql.contains("CREATE TABLE") && sql.contains("hello"));
    svc.import(
        Engine::Mysql,
        &ob,
        &b.name,
        &b.password,
        None,
        sql.as_bytes(),
    )
    .await
    .unwrap();
    let mut cb = MySqlConnection::connect(&url_with(&admin, &b.user, &b.password, &b.name))
        .await
        .unwrap();
    let v: String = sqlx::query_scalar("SELECT v FROM t WHERE id = 1")
        .fetch_one(&mut cb)
        .await
        .unwrap();
    assert_eq!(v, "hello");
    // Broken SQL fails loudly.
    assert!(
        svc.import(
            Engine::Mysql,
            &ob,
            &b.name,
            &b.password,
            None,
            &b"NOT SQL;"[..]
        )
        .await
        .is_err()
    );

    svc.delete(Engine::Mysql, &oa, &a.name).await.unwrap();
    svc.delete(Engine::Mysql, &ob, &b.name).await.unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("DROP DATABASE `{decoy}`")))
        .execute(&mut root)
        .await
        .unwrap();
    assert!(svc.list(&oa).await.unwrap().is_empty());
    assert!(
        MySqlConnection::connect(&url_with(&admin, &a.user, &new_pw, &a.name))
            .await
            .is_err()
    );
    assert!(matches!(
        svc.delete(Engine::Mysql, &oa, &a.name).await,
        Err(DbError::NotFound(_))
    ));
}

#[tokio::test]
async fn postgres_isolation_and_lifecycle() {
    let Some(admin) = env("METRIAL_TEST_PG_URL") else {
        eprintln!("skipped: METRIAL_TEST_PG_URL not set");
        return;
    };
    let svc = DatabaseService::new(&DatabaseConfig {
        pg_admin_url: Some(admin.clone()),
        pg_dump: env("METRIAL_TEST_PG_DUMP").unwrap_or_else(|| "pg_dump".into()),
        psql: env("METRIAL_TEST_PSQL").unwrap_or_else(|| "psql".into()),
        ..Default::default()
    });
    assert_eq!(svc.enabled(), vec![Engine::Postgres]);
    let (oa, ob) = (unique("pa"), unique("pb"));
    let a = svc.create(Engine::Postgres, &oa, "shop").await.unwrap();
    let b = svc.create(Engine::Postgres, &ob, "shop").await.unwrap();
    assert!(matches!(
        svc.create(Engine::Postgres, &oa, "shop").await,
        Err(DbError::AlreadyExists(_))
    ));

    let mut ca = PgConnection::connect(&url_with(&admin, &a.user, &a.password, &a.name))
        .await
        .unwrap();
    sqlx::query("CREATE TABLE t (id INT PRIMARY KEY, v TEXT)")
        .execute(&mut ca)
        .await
        .unwrap();
    sqlx::query("INSERT INTO t VALUES (1, 'hello')")
        .execute(&mut ca)
        .await
        .unwrap();
    for other in [&b.name, &"postgres".to_string(), &"template1".to_string()] {
        assert!(
            PgConnection::connect(&url_with(&admin, &a.user, &a.password, other))
                .await
                .is_err(),
            "{} connected to {other}",
            a.user
        );
    }
    assert!(
        sqlx::query("CREATE DATABASE evil")
            .execute(&mut ca)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("CREATE ROLE evil")
            .execute(&mut ca)
            .await
            .is_err()
    );

    let list = svc.list(&oa).await.unwrap();
    assert_eq!(list.len(), 1);
    assert!(list[0].size_bytes > 0);
    assert!(svc.delete(Engine::Postgres, &ob, &a.name).await.is_err());

    let new_pw = svc
        .change_password(Engine::Postgres, &oa, &a.name)
        .await
        .unwrap();
    assert!(
        PgConnection::connect(&url_with(&admin, &a.user, &a.password, &a.name))
            .await
            .is_err()
    );
    PgConnection::connect(&url_with(&admin, &a.user, &new_pw, &a.name))
        .await
        .unwrap();

    let sql = read_all(svc.export(Engine::Postgres, &oa, &a.name).unwrap()).await;
    assert!(sql.contains("CREATE TABLE") && sql.contains("hello"));
    svc.import(
        Engine::Postgres,
        &ob,
        &b.name,
        &b.password,
        None,
        sql.as_bytes(),
    )
    .await
    .unwrap();
    let mut cb = PgConnection::connect(&url_with(&admin, &b.user, &b.password, &b.name))
        .await
        .unwrap();
    let v: String = sqlx::query_scalar("SELECT v FROM t WHERE id = 1")
        .fetch_one(&mut cb)
        .await
        .unwrap();
    assert_eq!(v, "hello");
    assert!(
        svc.import(
            Engine::Postgres,
            &ob,
            &b.name,
            &b.password,
            None,
            &b"NOT SQL;"[..]
        )
        .await
        .is_err()
    );

    drop((ca, cb));
    svc.delete(Engine::Postgres, &oa, &a.name).await.unwrap();
    svc.delete(Engine::Postgres, &ob, &b.name).await.unwrap();
    assert!(svc.list(&oa).await.unwrap().is_empty());
}

#[tokio::test]
async fn disabled_engine_is_reported() {
    let svc = DatabaseService::new(&DatabaseConfig::default());
    assert!(svc.enabled().is_empty());
    assert!(matches!(
        svc.create(Engine::Mysql, "m1", "x").await,
        Err(DbError::Disabled(Engine::Mysql))
    ));
}

/// Opens `n` connections as one account; stops at the first refusal.
async fn open_connections(url: &str, n: usize) -> (Vec<MySqlConnection>, Option<sqlx::Error>) {
    let mut open = Vec::new();
    for _ in 0..n {
        match MySqlConnection::connect(url).await {
            Ok(c) => open.push(c),
            Err(e) => return (open, Some(e)),
        }
    }
    (open, None)
}

#[tokio::test]
async fn mysql_connection_limit_per_account() {
    let Some(admin) = env("METRIAL_TEST_MYSQL_URL") else {
        eprintln!("skipped: METRIAL_TEST_MYSQL_URL not set");
        return;
    };
    let svc = DatabaseService::new(&DatabaseConfig {
        mysql_admin_url: Some(admin.clone()),
        mysql_user_host: "%".into(),
        ..Default::default()
    });
    let limit = MAX_CONNECTIONS_PER_USER as usize;
    let (oa, ob, oc) = (unique("la"), unique("lb"), unique("lc"));
    let a = svc.create(Engine::Mysql, &oa, "x").await.unwrap();
    let b = svc.create(Engine::Mysql, &ob, "x").await.unwrap();
    // An account created before the limit existed, and one the panel does not manage.
    let old = svc.create(Engine::Mysql, &oc, "x").await.unwrap();
    let mut root = MySqlConnection::connect(&admin).await.unwrap();
    for sql in [
        format!("ALTER USER `{}`@'%' WITH MAX_USER_CONNECTIONS 0", old.user),
        "CREATE USER IF NOT EXISTS `foreign_acct`@'%' IDENTIFIED BY 'x' WITH MAX_USER_CONNECTIONS 0"
            .to_string(),
    ] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
            .execute(&mut root)
            .await
            .unwrap();
    }

    // 20 connections work, the 21st is refused, and another customer is unaffected.
    let url_a = url_with(&admin, &a.user, &a.password, &a.name);
    let (held, refused) = open_connections(&url_a, limit + 1).await;
    assert_eq!(held.len(), limit, "exactly {limit} connections are allowed");
    assert!(refused.is_some(), "connection {} was accepted", limit + 1);
    MySqlConnection::connect(&url_with(&admin, &b.user, &b.password, &b.name))
        .await
        .expect("another customer can still connect");
    drop(held);

    // The limit survives a password change.
    let pw = svc
        .change_password(Engine::Mysql, &oa, &a.name)
        .await
        .unwrap();
    let url_a = url_with(&admin, &a.user, &pw, &a.name);
    let (held, refused) = open_connections(&url_a, limit + 1).await;
    assert_eq!((held.len(), refused.is_some()), (limit, true));
    drop(held);

    // Repair brings the legacy account to the limit, and leaves the foreign one alone.
    let url_old = url_with(&admin, &old.user, &old.password, &old.name);
    let (held, refused) = open_connections(&url_old, limit + 1).await;
    assert_eq!((held.len(), refused.is_some()), (limit + 1, false));
    drop(held);
    let users = vec![old.user.clone(), "no_such_account".to_string()];
    assert_eq!(svc.enforce_mysql_limits(&users).await.unwrap(), 1);
    assert_eq!(svc.enforce_mysql_limits(&users).await.unwrap(), 1); // idempotent
    let (held, refused) = open_connections(&url_old, limit + 1).await;
    assert_eq!((held.len(), refused.is_some()), (limit, true));
    drop(held);
    let foreign: i64 = sqlx::query_scalar(
        "SELECT max_user_connections FROM mysql.user WHERE User = 'foreign_acct'",
    )
    .fetch_one(&mut root)
    .await
    .unwrap();
    assert_eq!(
        foreign, 0,
        "accounts the panel does not manage are untouched"
    );

    sqlx::raw_sql("DROP USER `foreign_acct`@'%'")
        .execute(&mut root)
        .await
        .unwrap();
    for (o, d) in [(&oa, &a), (&ob, &b), (&oc, &old)] {
        svc.delete(Engine::Mysql, o, &d.name).await.unwrap();
    }
}

/// Temporary accounts: scoped to one database, limited, listed, dropped (and swept by name).
#[tokio::test]
async fn mysql_temporary_accounts() {
    let Some(admin) = env("METRIAL_TEST_MYSQL_URL") else {
        eprintln!("skipped: METRIAL_TEST_MYSQL_URL not set");
        return;
    };
    let svc = DatabaseService::new(&DatabaseConfig {
        mysql_admin_url: Some(admin.clone()),
        mysql_user_host: "%".into(),
        ..Default::default()
    });
    let (oa, ob) = (unique("xa"), unique("xb"));
    let a = svc.create(Engine::Mysql, &oa, "shop").await.unwrap();
    let b = svc.create(Engine::Mysql, &ob, "shop").await.unwrap();
    let mut ca = MySqlConnection::connect(&url_with(&admin, &a.user, &a.password, &a.name))
        .await
        .unwrap();
    sqlx::query("CREATE TABLE t (id INT)")
        .execute(&mut ca)
        .await
        .unwrap();
    // Another owner's database, or a name that is not a database, is refused.
    assert!(
        svc.create_temp(Engine::Mysql, &oa, &b.name, 4_000_000_000)
            .await
            .is_err()
    );
    assert!(matches!(
        svc.create_temp(Engine::Mysql, &oa, &format!("{oa}_none"), 4_000_000_000)
            .await,
        Err(DbError::NotFound(_))
    ));

    let t = svc
        .create_temp(Engine::Mysql, &oa, &a.name, 4_000_000_000)
        .await
        .unwrap();
    assert_eq!(temp::expiry_of(&t.user), Some(4_000_000_000));
    assert!(svc.adminer_server(Engine::Mysql).unwrap().contains(':'));
    assert_eq!(
        svc.temp_accounts_of(Engine::Mysql, &oa, &a.name)
            .await
            .unwrap(),
        vec![t.user.clone()]
    );
    assert!(
        svc.temp_accounts_of(Engine::Mysql, &ob, &b.name)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        svc.list_temp(Engine::Mysql)
            .await
            .unwrap()
            .contains(&t.user)
    );

    // Same rights on its database as the customer: sees the table, can write.
    let mut ct = MySqlConnection::connect(&url_with(&admin, &t.user, &t.password, &a.name))
        .await
        .unwrap();
    sqlx::query("INSERT INTO t VALUES (1)")
        .execute(&mut ct)
        .await
        .unwrap();
    // But not another customer's database.
    assert!(
        MySqlConnection::connect(&url_with(&admin, &t.user, &t.password, &b.name))
            .await
            .is_err()
    );
    assert!(
        sqlx::query("SELECT user FROM mysql.user")
            .execute(&mut ct)
            .await
            .is_err()
    );

    // Dropping ends the session and the login.
    svc.drop_temp(Engine::Mysql, &t.user).await.unwrap();
    assert!(
        sqlx::query("SELECT 1 FROM t")
            .execute(&mut ct)
            .await
            .is_err()
    );
    assert!(
        MySqlConnection::connect(&url_with(&admin, &t.user, &t.password, &a.name))
            .await
            .is_err()
    );
    // Only temporary names can be dropped through this door.
    assert!(svc.drop_temp(Engine::Mysql, &a.user).await.is_err());
    assert!(svc.drop_temp(Engine::Mysql, "root").await.is_err());

    // Dropping the customer's database first drops the accounts that hold rights on it.
    let t2 = svc
        .create_temp(Engine::Mysql, &oa, &a.name, 4_000_000_000)
        .await
        .unwrap();
    for user in svc
        .temp_accounts_of(Engine::Mysql, &oa, &a.name)
        .await
        .unwrap()
    {
        svc.drop_temp(Engine::Mysql, &user).await.unwrap();
    }
    assert!(
        !svc.list_temp(Engine::Mysql)
            .await
            .unwrap()
            .contains(&t2.user)
    );
    svc.delete(Engine::Mysql, &oa, &a.name).await.unwrap();
    svc.delete(Engine::Mysql, &ob, &b.name).await.unwrap();
}

#[tokio::test]
async fn postgres_temporary_accounts() {
    let Some(admin) = env("METRIAL_TEST_PG_URL") else {
        eprintln!("skipped: METRIAL_TEST_PG_URL not set");
        return;
    };
    let svc = DatabaseService::new(&DatabaseConfig {
        pg_admin_url: Some(admin.clone()),
        ..Default::default()
    });
    let (oa, ob) = (unique("ya"), unique("yb"));
    let a = svc.create(Engine::Postgres, &oa, "shop").await.unwrap();
    let b = svc.create(Engine::Postgres, &ob, "shop").await.unwrap();
    let mut ca = PgConnection::connect(&url_with(&admin, &a.user, &a.password, &a.name))
        .await
        .unwrap();
    sqlx::query("CREATE TABLE t (id INT)")
        .execute(&mut ca)
        .await
        .unwrap();
    assert!(
        svc.create_temp(Engine::Postgres, &oa, &b.name, 4_000_000_000)
            .await
            .is_err()
    );

    let t = svc
        .create_temp(Engine::Postgres, &oa, &a.name, 4_000_000_000)
        .await
        .unwrap();
    assert_eq!(
        svc.temp_accounts_of(Engine::Postgres, &oa, &a.name)
            .await
            .unwrap(),
        vec![t.user.clone()]
    );
    assert!(
        svc.list_temp(Engine::Postgres)
            .await
            .unwrap()
            .contains(&t.user)
    );

    let mut ct = PgConnection::connect(&url_with(&admin, &t.user, &t.password, &a.name))
        .await
        .unwrap();
    // It sees and writes the customer's tables, and what it creates belongs to the customer.
    sqlx::query("INSERT INTO t VALUES (1)")
        .execute(&mut ct)
        .await
        .unwrap();
    sqlx::query("CREATE TABLE made_by_adminer (id INT)")
        .execute(&mut ct)
        .await
        .unwrap();
    let owner: String = sqlx::query_scalar(
        "SELECT tableowner::text FROM pg_tables WHERE tablename = 'made_by_adminer'",
    )
    .fetch_one(&mut ct)
    .await
    .unwrap();
    assert_eq!(owner, a.user);
    // Not another customer's database, the panel's, or maintenance databases.
    for other in [
        &b.name,
        &"postgres".to_string(),
        &"template1".to_string(),
        &"metrial".to_string(),
    ] {
        assert!(
            PgConnection::connect(&url_with(&admin, &t.user, &t.password, other))
                .await
                .is_err(),
            "{} connected to {other}",
            t.user
        );
    }
    // Not a superuser: cannot make roles.
    assert!(
        sqlx::query("CREATE ROLE sneaky")
            .execute(&mut ct)
            .await
            .is_err()
    );

    // Even an object made after RESET ROLE does not block the drop.
    sqlx::query("RESET ROLE").execute(&mut ct).await.unwrap();
    sqlx::query("CREATE TABLE made_as_temp (id INT)")
        .execute(&mut ct)
        .await
        .unwrap();
    svc.drop_temp(Engine::Postgres, &t.user).await.unwrap();
    assert!(sqlx::query("SELECT 1").execute(&mut ct).await.is_err());
    assert!(
        PgConnection::connect(&url_with(&admin, &t.user, &t.password, &a.name))
            .await
            .is_err()
    );
    assert!(
        !svc.list_temp(Engine::Postgres)
            .await
            .unwrap()
            .contains(&t.user)
    );
    assert!(svc.drop_temp(Engine::Postgres, &a.user).await.is_err());
    // The customer's account owns the leftovers now.
    let owner: String = sqlx::query_scalar(
        "SELECT tableowner::text FROM pg_tables WHERE tablename = 'made_as_temp'",
    )
    .fetch_one(&mut ca)
    .await
    .unwrap();
    assert_eq!(owner, a.user);

    svc.delete(Engine::Postgres, &oa, &a.name).await.unwrap();
    svc.delete(Engine::Postgres, &ob, &b.name).await.unwrap();
}
