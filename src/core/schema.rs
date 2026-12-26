//! Applying the panel database's migrations at start.
//!
//! An upgrade that fails its health check puts the previous binary back, but the new one may
//! already have migrated the database. So a binary accepts migrations **newer than its own
//! newest** and leaves them alone; it still refuses a database with an unknown older one. This is
//! why a release's migrations must be additive for the release before it (the test below).

use sqlx::{PgPool, migrate::Migrator};

/// Whether every applied migration this binary does not know is newer than all it knows.
fn only_newer(known: &[i64], applied: &[i64]) -> Option<usize> {
    let newest = known.iter().copied().max()?;
    let unknown: Vec<i64> = applied
        .iter()
        .copied()
        .filter(|v| !known.contains(v))
        .collect();
    (!unknown.is_empty() && unknown.iter().all(|v| *v > newest)).then_some(unknown.len())
}

async fn run_with(mut migrator: Migrator, db: &PgPool) -> Result<(), String> {
    let exists: bool = sqlx::query_scalar("SELECT to_regclass('_sqlx_migrations') IS NOT NULL")
        .fetch_one(db)
        .await
        .map_err(|e| e.to_string())?;
    let applied: Vec<i64> = if exists {
        sqlx::query_scalar("SELECT version FROM _sqlx_migrations")
            .fetch_all(db)
            .await
            .map_err(|e| e.to_string())?
    } else {
        Vec::new()
    };
    let known: Vec<i64> = migrator.iter().map(|m| m.version).collect();
    if let Some(count) = only_newer(&known, &applied) {
        eprintln!(
            "database: {count} migration(s) of a newer metrial are applied (a failed or rolled \
             back upgrade); continuing"
        );
        migrator.set_ignore_missing(true);
    }
    migrator.run(db).await.map_err(|e| e.to_string())
}

pub async fn migrate(db: &PgPool) -> Result<(), String> {
    run_with(sqlx::migrate!(), db).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tolerates_newer_migrations_only() {
        assert_eq!(only_newer(&[1, 2, 4], &[1, 2, 4]), None);
        assert_eq!(only_newer(&[1, 2, 4], &[1, 2]), None);
        assert_eq!(only_newer(&[1, 2, 4], &[1, 2, 4, 5, 9]), Some(2));
        assert_eq!(only_newer(&[1, 2, 4], &[1, 3, 4]), None);
        assert_eq!(only_newer(&[1, 2, 4], &[1, 3, 4, 5]), None);
    }

    /// The last migration of the first release. Everything after it must keep the release before
    /// it working, so a failed upgrade can put that binary back: add, never drop, rename or
    /// tighten. A step that has been checked to be harmless to the previous release says so in a
    /// `-- compatible-with-previous-release: <why>` line.
    const FIRST_RELEASE: i64 = 61;

    /// What in a migration would break the previous release's binary.
    fn breaking(sql: &str) -> Vec<&'static str> {
        let code: String = sql
            .lines()
            .map(|line| line.split("--").next().unwrap_or(""))
            .collect::<Vec<_>>()
            .join(" ")
            .to_uppercase();
        let mut found = Vec::new();
        for statement in code.split(';') {
            let words: Vec<&str> = statement.split_whitespace().collect();
            let text = words.join(" ");
            for step in [
                "DROP TABLE",
                "DROP COLUMN",
                "DROP TYPE",
                "RENAME ",
                "SET NOT NULL",
                "SET DATA TYPE",
                "TRUNCATE",
            ] {
                if text.contains(step) {
                    found.push(step);
                }
            }
            if words
                .windows(4)
                .any(|w| w[0] == "ALTER" && w[1] == "COLUMN" && w[3] == "TYPE")
            {
                found.push("ALTER COLUMN TYPE");
            }
            // The old binary inserts rows without the new column.
            if text.contains("ADD COLUMN")
                && text.contains("NOT NULL")
                && !text.contains("DEFAULT")
                && !text.contains("GENERATED")
            {
                found.push("ADD COLUMN NOT NULL without DEFAULT");
            }
        }
        found
    }

    #[test]
    fn migrations_after_the_first_release_are_additive() {
        for migration in sqlx::migrate!().iter() {
            let sql = migration.sql.as_str();
            if migration.version <= FIRST_RELEASE
                || sql.contains("-- compatible-with-previous-release:")
            {
                continue;
            }
            assert_eq!(
                breaking(sql),
                Vec::<&str>::new(),
                "migration {}: the previous release must still run",
                migration.version
            );
        }
    }

    #[test]
    fn recognises_breaking_steps() {
        assert!(breaking("CREATE TYPE x AS ENUM ('a'); CREATE TABLE t (y x NOT NULL);").is_empty());
        assert!(
            breaking("ALTER TABLE t ADD COLUMN a int NOT NULL DEFAULT 0; -- DROP TABLE").is_empty()
        );
        for sql in [
            "DROP TABLE t;",
            "alter table t\n  drop column a;",
            "ALTER TABLE t RENAME TO u;",
            "ALTER TABLE t ALTER COLUMN a TYPE bigint;",
            "ALTER TABLE t ALTER COLUMN a SET NOT NULL;",
            "ALTER TABLE t ADD COLUMN a int NOT NULL;",
        ] {
            assert!(!breaking(sql).is_empty(), "{sql}");
        }
    }
}
