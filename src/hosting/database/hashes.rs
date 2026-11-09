//! Password hashes of customer database accounts, for disaster recovery (docs/backup-plans.md):
//! the panel never stores database passwords, so its snapshot keeps the server's own hashes
//! (MariaDB `mysql_native_password`, PostgreSQL SCRAM or md5) and a rebuilt server gets the
//! accounts back with the same passwords. Hashes are validated before they reach SQL.
use super::{
    DatabaseService, DbError, Engine,
    mysql::MysqlEngine,
    name::{check_owned, quote_pg},
    postgres::PgEngine,
};
use sqlx::Row;

/// `*` + 40 hex digits (MariaDB/MySQL `mysql_native_password`).
pub fn valid_mysql_hash(h: &str) -> bool {
    h.len() == 41
        && h.starts_with('*')
        && h[1..]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b))
}

/// `SCRAM-SHA-256$<iterations>:<salt>$<stored key>:<server key>` (base64) or `md5` + 32 hex.
pub fn valid_pg_hash(h: &str) -> bool {
    if let Some(rest) = h.strip_prefix("md5") {
        return rest.len() == 32 && rest.bytes().all(|b| b.is_ascii_hexdigit());
    }
    let Some(rest) = h.strip_prefix("SCRAM-SHA-256$") else {
        return false;
    };
    h.len() <= 300
        && rest
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"+/=:$".contains(&b))
        && rest.matches('$').count() == 1
        && rest.matches(':').count() == 2
}

impl PgEngine {
    async fn password_hash(&self, owner: &str, db: &str) -> Result<Option<String>, DbError> {
        check_owned(owner, db)?;
        let mut conn = self.connect().await?;
        // pg_authid is readable by superusers (the installer's metrial_admin is one).
        let row = sqlx::query("SELECT rolpassword FROM pg_authid WHERE rolname = $1")
            .bind(db)
            .fetch_optional(&mut conn)
            .await?;
        Ok(row
            .and_then(|r| r.try_get::<Option<String>, _>(0).ok().flatten())
            .filter(|h| valid_pg_hash(h)))
    }

    async fn set_password_hash(&self, owner: &str, db: &str, hash: &str) -> Result<(), DbError> {
        check_owned(owner, db)?;
        if !valid_pg_hash(hash) {
            return Err(DbError::InvalidName("password hash".into()));
        }
        let mut conn = self.connect().await?;
        super::raw_sql(&format!("ALTER ROLE {} PASSWORD '{hash}'", quote_pg(db)))
            .execute(&mut conn)
            .await?;
        Ok(())
    }
}

impl MysqlEngine {
    async fn password_hash(&self, owner: &str, db: &str) -> Result<Option<String>, DbError> {
        check_owned(owner, db)?;
        let mut conn = self.connect().await?;
        let row = sqlx::query(
            "SELECT CAST(plugin AS CHAR), CAST(authentication_string AS CHAR) FROM mysql.user WHERE User = ? AND Host = ?",
        )
        .bind(db)
        .bind(self.user_host.as_str())
        .fetch_optional(&mut conn)
        .await?;
        Ok(row.and_then(|r| {
            let plugin: String = r.try_get(0).ok()?;
            let hash: String = r.try_get(1).ok()?;
            (plugin.is_empty() || plugin == "mysql_native_password")
                .then_some(hash)
                .filter(|h| valid_mysql_hash(h))
        }))
    }

    async fn set_password_hash(&self, owner: &str, db: &str, hash: &str) -> Result<(), DbError> {
        check_owned(owner, db)?;
        if !valid_mysql_hash(hash) {
            return Err(DbError::InvalidName("password hash".into()));
        }
        let mut conn = self.connect().await?;
        super::raw_sql(&self.set_hash_sql(db, hash))
            .execute(&mut conn)
            .await?;
        Ok(())
    }
}

impl DatabaseService {
    /// The account's password hash on the server, when it is one metrial can put back.
    pub async fn password_hash(
        &self,
        engine: Engine,
        owner: &str,
        name: &str,
    ) -> Result<Option<String>, DbError> {
        match engine {
            Engine::Mysql => match &self.mysql {
                Some(e) => e.password_hash(owner, name).await,
                None => Err(DbError::Disabled(Engine::Mysql)),
            },
            Engine::Postgres => match &self.postgres {
                Some(e) => e.password_hash(owner, name).await,
                None => Err(DbError::Disabled(Engine::Postgres)),
            },
        }
    }

    /// Sets the account's password to the one behind `hash` (from [`Self::password_hash`]).
    pub async fn set_password_hash(
        &self,
        engine: Engine,
        owner: &str,
        name: &str,
        hash: &str,
    ) -> Result<(), DbError> {
        match engine {
            Engine::Mysql => match &self.mysql {
                Some(e) => e.set_password_hash(owner, name, hash).await,
                None => Err(DbError::Disabled(Engine::Mysql)),
            },
            Engine::Postgres => match &self.postgres {
                Some(e) => e.set_password_hash(owner, name, hash).await,
                None => Err(DbError::Disabled(Engine::Postgres)),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hashes_are_validated() {
        assert!(valid_mysql_hash(
            "*6C8989366EAF75BB670AD8EA7A7FC1176A95CEF4"
        ));
        assert!(!valid_mysql_hash(
            "*6c8989366eaf75bb670ad8ea7a7fc1176a95cef4"
        ));
        assert!(!valid_mysql_hash(
            "*6C8989366EAF75BB670AD8EA7A7FC1176A95CEF'"
        ));
        assert!(!valid_mysql_hash(
            "6C8989366EAF75BB670AD8EA7A7FC1176A95CEF4"
        ));
        assert!(valid_pg_hash(
            "SCRAM-SHA-256$4096:c2FsdHNhbHQ=$c3RvcmVkS2V5c3RvcmVkS2V5c3RvcmVkS2V5c3RvcmVkS2U=:c2VydmVyS2V5c2VydmVyS2V5c2VydmVyS2V5c2VydmVyS2U="
        ));
        assert!(valid_pg_hash("md5d41d8cd98f00b204e9800998ecf8427e"));
        assert!(!valid_pg_hash(
            "SCRAM-SHA-256$4096:salt$a:b'; DROP ROLE x; --"
        ));
        assert!(!valid_pg_hash("plain-password"));
        assert!(!valid_pg_hash("md5xyz"));
    }
}
