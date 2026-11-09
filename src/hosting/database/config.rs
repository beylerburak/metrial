use super::Engine;

/// Database admin settings from the environment. An engine without an admin URL is disabled.
#[derive(Clone, Debug, Default)]
pub struct DatabaseConfig {
    /// `METRIAL_MYSQL_ADMIN_URL`, e.g. `mysql://root:pw@127.0.0.1:3306/`
    pub mysql_admin_url: Option<String>,
    /// `METRIAL_PG_ADMIN_URL`, e.g. `postgres://postgres:pw@127.0.0.1:5432/postgres`
    pub pg_admin_url: Option<String>,
    /// Host part of MySQL accounts (`METRIAL_MYSQL_USER_HOST`, default `localhost`).
    pub mysql_user_host: String,
    /// Client programs (`METRIAL_MYSQLDUMP`, `METRIAL_MYSQL_CLI`, `METRIAL_PG_DUMP`,
    /// `METRIAL_PSQL`); defaults are the plain program names on `PATH`.
    pub mysqldump: String,
    pub mysql_cli: String,
    pub pg_dump: String,
    pub psql: String,
}

impl DatabaseConfig {
    /// The admin URL of `engine`, if one is set.
    pub fn admin_url(&self, engine: Engine) -> Option<&str> {
        match engine {
            Engine::Mysql => self.mysql_admin_url.as_deref(),
            Engine::Postgres => self.pg_admin_url.as_deref(),
        }
    }

    /// Replaces the admin URL of `engine` (a panel setting wins over the environment).
    pub fn set_admin_url(&mut self, engine: Engine, url: String) {
        match engine {
            Engine::Mysql => self.mysql_admin_url = Some(url),
            Engine::Postgres => self.pg_admin_url = Some(url),
        }
    }

    pub fn from_env() -> Self {
        let opt = |key: &str| {
            std::env::var(key)
                .ok()
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };
        let var = |key: &str, default: &str| opt(key).unwrap_or_else(|| default.into());
        Self {
            mysql_admin_url: opt("METRIAL_MYSQL_ADMIN_URL"),
            pg_admin_url: opt("METRIAL_PG_ADMIN_URL"),
            mysql_user_host: var("METRIAL_MYSQL_USER_HOST", "localhost"),
            mysqldump: var("METRIAL_MYSQLDUMP", "mysqldump"),
            mysql_cli: var("METRIAL_MYSQL_CLI", "mysql"),
            pg_dump: var("METRIAL_PG_DUMP", "pg_dump"),
            psql: var("METRIAL_PSQL", "psql"),
        }
    }
}
