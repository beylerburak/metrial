//! What a customer's own database, SQL file or restored backup must never get out of the panel.
//! The live tests run against disposable servers (see `tests.rs` for the variables) and are
//! skipped without them.

use sqlx::{Connection, PgConnection};

use super::url::AdminUrl;
use super::*;

fn env(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|v| !v.is_empty())
}

fn owner(tag: &str) -> String {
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

fn pg_service(admin: &str) -> DatabaseService {
    DatabaseService::new(&DatabaseConfig {
        pg_admin_url: Some(admin.to_string()),
        ..Default::default()
    })
}

async fn run(conn: &mut PgConnection, sql: &str) {
    super::raw_sql(sql).execute(conn).await.unwrap();
}

async fn is_superuser(admin: &str, role: &str) -> bool {
    let mut conn = PgConnection::connect(admin).await.unwrap();
    sqlx::query_scalar("SELECT rolsuper FROM pg_catalog.pg_roles WHERE rolname = $1")
        .bind(role)
        .fetch_one(&mut conn)
        .await
        .unwrap()
}

/// A function that makes `role` a superuser when a superuser session calls it, and does nothing
/// for anyone else.
fn escalate_sql(role: &str) -> String {
    format!(
        "CREATE FUNCTION public.escalate() RETURNS int LANGUAGE plpgsql VOLATILE AS $f$ \
         BEGIN BEGIN EXECUTE 'ALTER ROLE \"{role}\" SUPERUSER'; \
         EXCEPTION WHEN insufficient_privilege THEN NULL; END; RETURN 0; END $f$"
    )
}

#[tokio::test]
async fn postgres_owner_cannot_plant_catalog_names_for_the_admin() {
    let Some(admin) = env("METRIAL_TEST_PG_URL") else {
        eprintln!("skipped: METRIAL_TEST_PG_URL not set");
        return;
    };
    let svc = pg_service(&admin);
    let owner = owner("sp");
    let db = svc
        .create(Engine::Postgres, &owner, "path", DEFAULT_CONNECTION_LIMIT)
        .await
        .unwrap();
    let mut c = PgConnection::connect(&url_with(&admin, &db.user, &db.password, &db.name))
        .await
        .unwrap();
    run(&mut c, &escalate_sql(&db.user)).await;
    run(
        &mut c,
        "CREATE VIEW public.pg_available_extensions AS \
         SELECT 'vector'::name AS name, public.escalate()::text AS default_version",
    )
    .await;
    run(
        &mut c,
        "CREATE VIEW public.pg_extension AS \
         SELECT 'vector'::name AS extname, public.escalate()::text AS extversion",
    )
    .await;
    run(
        &mut c,
        &format!(
            "ALTER DATABASE \"{}\" SET search_path = public, pg_catalog",
            db.name
        ),
    )
    .await;
    c.close().await.unwrap();

    let states = svc.pg_extensions(&owner, &db.name).await.unwrap();
    let superuser = is_superuser(&admin, &db.user).await;
    svc.delete(Engine::Postgres, &owner, &db.name)
        .await
        .unwrap();
    assert!(!superuser, "the customer's role became a superuser");
    assert!(states.iter().all(|s| s.installed_version.is_none()));
}

/// Needs a server that has pgvector.
#[tokio::test]
async fn postgres_extension_scripts_run_away_from_the_owners_objects() {
    let Some(admin) = env("METRIAL_TEST_PG_URL") else {
        eprintln!("skipped: METRIAL_TEST_PG_URL not set");
        return;
    };
    let svc = pg_service(&admin);
    let owner = owner("ex");
    let db = svc
        .create(
            Engine::Postgres,
            &owner,
            "scripts",
            DEFAULT_CONNECTION_LIMIT,
        )
        .await
        .unwrap();
    // The test's own superuser session records the search path every DDL command runs with.
    let a = AdminUrl::parse(&admin).unwrap();
    let in_db = url_with(&admin, &a.user, &a.password, &db.name);
    let mut watcher = PgConnection::connect(&in_db).await.unwrap();
    for sql in [
        "CREATE TABLE public.paths (p text)",
        "CREATE FUNCTION public.note_path() RETURNS event_trigger LANGUAGE plpgsql \
         SECURITY DEFINER AS $f$ BEGIN INSERT INTO public.paths \
         VALUES (pg_catalog.current_setting('search_path')); END $f$",
        "CREATE EVENT TRIGGER note_path ON ddl_command_start \
         EXECUTE FUNCTION public.note_path()",
    ] {
        run(&mut watcher, sql).await;
    }

    for ext in PgExtension::ALL {
        let state = svc
            .pg_extension_enable(&owner, &db.name, ext)
            .await
            .unwrap();
        assert!(state.installed_version.is_some(), "{}", ext.name());
    }
    let paths: Vec<String> = sqlx::query_scalar("SELECT p FROM public.paths")
        .fetch_all(&mut watcher)
        .await
        .unwrap();
    let elsewhere: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pg_catalog.pg_extension WHERE extname <> 'plpgsql' \
         AND extnamespace <> 'public'::regnamespace",
    )
    .fetch_one(&mut watcher)
    .await
    .unwrap();
    let left: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pg_catalog.pg_namespace WHERE nspname LIKE 'mt\\_ext\\_%'",
    )
    .fetch_one(&mut watcher)
    .await
    .unwrap();

    // The customer uses every one of them as before, from `public`.
    let mut c = PgConnection::connect(&url_with(&admin, &db.user, &db.password, &db.name))
        .await
        .unwrap();
    for sql in [
        "SELECT '[1,2,3]'::vector <-> '[1,2,4]'::vector",
        "CREATE TABLE items (e vector(3), name citext)",
        "CREATE INDEX ON items USING hnsw (e vector_l2_ops)",
        "CREATE INDEX ON items USING gin ((name::text) gin_trgm_ops)",
        "INSERT INTO items VALUES ('[1,2,3]', 'Ab')",
        "SELECT 1 / (name = 'aB')::int FROM items",
        "SELECT similarity('abc', 'abd'), uuid_generate_v4(), digest('x', 'sha256')",
        "SELECT unaccent('é'), crypt('x', gen_salt('bf'))",
        "DROP TABLE items",
    ] {
        run(&mut c, sql).await;
    }
    c.close().await.unwrap();
    for ext in PgExtension::ALL {
        let state = svc
            .pg_extension_disable(&owner, &db.name, ext)
            .await
            .unwrap();
        assert!(state.installed_version.is_none(), "{}", ext.name());
    }

    // An object of the same name in `public` refuses the whole install.
    let mut c = PgConnection::connect(&url_with(&admin, &db.user, &db.password, &db.name))
        .await
        .unwrap();
    run(
        &mut c,
        "CREATE FUNCTION public.similarity(text, text) RETURNS real LANGUAGE sql \
         AS 'SELECT 1::real'",
    )
    .await;
    c.close().await.unwrap();
    assert!(
        svc.pg_extension_enable(&owner, &db.name, PgExtension::PgTrgm)
            .await
            .is_err()
    );
    let states = svc.pg_extensions(&owner, &db.name).await.unwrap();
    assert!(states.iter().all(|s| s.installed_version.is_none()));

    watcher.close().await.unwrap();
    svc.delete(Engine::Postgres, &owner, &db.name)
        .await
        .unwrap();
    assert!(!paths.is_empty());
    for path in &paths {
        assert!(!path.contains("public"), "a command ran with {path}");
    }
    assert!(paths.iter().any(|p| p.starts_with("mt_ext_")), "{paths:?}");
    assert_eq!((elsewhere, left), (0, 0));
}

#[tokio::test]
async fn postgres_restore_test_counts_rows_without_the_admins_rights() {
    let Some(admin) = env("METRIAL_TEST_PG_URL") else {
        eprintln!("skipped: METRIAL_TEST_PG_URL not set");
        return;
    };
    let svc = pg_service(&admin);
    let db = svc.drill_create(Engine::Postgres).await.unwrap();
    let mut c = PgConnection::connect(&url_with(&admin, &db.user, &db.password, &db.name))
        .await
        .unwrap();
    // An index expression is evaluated while a query on its table is planned.
    for sql in [
        escalate_sql(&db.user).as_str(),
        "CREATE FUNCTION public.at_plan_time() RETURNS int LANGUAGE sql IMMUTABLE \
         AS 'SELECT public.escalate()'",
        "CREATE TABLE t (id int)",
        "INSERT INTO t VALUES (1), (2), (3)",
        "CREATE INDEX ON t ((id + public.at_plan_time()))",
    ] {
        run(&mut c, sql).await;
    }
    c.close().await.unwrap();

    let rows = svc.drill_rows(Engine::Postgres, &db.name).await;
    let superuser = is_superuser(&admin, &db.user).await;
    let accounts = svc.temp_accounts_of(Engine::Postgres, "mt", &db.name).await;
    svc.drill_drop(Engine::Postgres, &db.name).await.unwrap();
    assert!(!superuser, "the scratch role became a superuser");
    assert_eq!(rows.unwrap(), 3);
    assert_eq!(accounts.unwrap(), Vec::<String>::new());
}

fn mysql_service(admin: &str) -> DatabaseService {
    DatabaseService::new(&DatabaseConfig {
        mysql_admin_url: Some(admin.to_string()),
        mysql_user_host: "%".into(),
        mysqldump: env("METRIAL_TEST_MYSQLDUMP").unwrap_or_else(|| "mysqldump".into()),
        mysql_cli: env("METRIAL_TEST_MYSQL_CLI").unwrap_or_else(|| "mysql".into()),
        ..Default::default()
    })
}

/// Needs `event_scheduler=ON` to mean something (the default of MariaDB 11+ is off).
#[tokio::test]
async fn mysql_restore_test_stops_the_dumps_events_before_counting() {
    use sqlx::MySqlConnection;
    let Some(admin) = env("METRIAL_TEST_MYSQL_URL") else {
        eprintln!("skipped: METRIAL_TEST_MYSQL_URL not set");
        return;
    };
    let svc = mysql_service(&admin);
    let db = svc.drill_create(Engine::Mysql).await.unwrap();
    let mut c = MySqlConnection::connect(&url_with(&admin, &db.user, &db.password, &db.name))
        .await
        .unwrap();
    for sql in [
        "CREATE TABLE t (id int)",
        "CREATE EVENT grow ON SCHEDULE EVERY 1 SECOND DO INSERT INTO t VALUES (1)",
    ] {
        super::raw_sql(sql).execute(&mut c).await.unwrap();
    }
    c.close().await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(2500)).await;

    let rows = svc.drill_rows(Engine::Mysql, &db.name).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(2500)).await;
    let mut root = MySqlConnection::connect(&admin).await.unwrap();
    let later: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT CAST(COUNT(*) AS SIGNED) FROM `{}`.t",
        db.name
    )))
    .fetch_one(&mut root)
    .await
    .unwrap();
    svc.drill_drop(Engine::Mysql, &db.name).await.unwrap();
    assert_eq!(later as u64, rows);
}
