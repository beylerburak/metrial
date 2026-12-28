//! Environment variable lists (`[{"key","value","secret"}]`, secrets encrypted at rest) for
//! builds, and the subscription's shared environment that is merged under every site's own
//! variables (builds and node apps; the site wins).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::core::{Actor, Core, CoreError, CoreResult, actions::Entry};
use crate::hosting::git::build::{MAX_ENV_VARS, valid_env_key, valid_env_value};

/// One stored variable.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct StoredVar {
    pub(super) key: String,
    pub(super) value: String,
    #[serde(default)]
    pub(super) secret: bool,
}

/// A variable as shown: secret values are never returned.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EnvVarView {
    pub key: String,
    /// `null` for secrets.
    pub value: Option<String>,
    pub secret: bool,
}

/// A variable to set. `value: None` keeps the stored value of `key` (how a form sends a secret
/// it never saw).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnvVarInput {
    pub key: String,
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub secret: bool,
}

/// Stored variables with secret values decrypted.
pub(super) fn stored_env(mut value: Value) -> Vec<StoredVar> {
    crate::core::crypto::open_env(&mut value);
    serde_json::from_value(value).unwrap_or_default()
}

pub(super) fn views(env: &[StoredVar]) -> Vec<EnvVarView> {
    env.iter()
        .map(|v| EnvVarView {
            key: v.key.clone(),
            value: (!v.secret).then(|| v.value.clone()),
            secret: v.secret,
        })
        .collect()
}

/// The list as stored: secret values encrypted.
pub(super) fn sealed(env: &[StoredVar]) -> CoreResult<Value> {
    let mut stored = serde_json::to_value(env).map_err(|e| CoreError::Internal(e.to_string()))?;
    crate::core::crypto::seal_env(&mut stored, false)?;
    Ok(stored)
}

/// Validates the new list and fills kept values from `current`. `reserved` names are refused
/// on top of the build rules.
pub(super) fn resolve_env(
    input: Vec<EnvVarInput>,
    current: &[StoredVar],
    reserved: &[&str],
) -> CoreResult<Vec<StoredVar>> {
    if input.len() > MAX_ENV_VARS {
        return Err(CoreError::invalid(format!(
            "at most {MAX_ENV_VARS} variables"
        )));
    }
    let mut out: Vec<StoredVar> = Vec::with_capacity(input.len());
    for var in input {
        let key = var.key.trim().to_string();
        if !valid_env_key(&key) || reserved.contains(&key.as_str()) {
            return Err(CoreError::invalid(format!(
                "invalid variable name {key:?}: letters, digits and _ (not HOME, PATH-like panel names, GIT_* or METRIAL_*)"
            )));
        }
        if out.iter().any(|v| v.key == key) {
            return Err(CoreError::invalid(format!("variable {key} is given twice")));
        }
        let value = match var.value {
            Some(value) => value,
            None => match current.iter().find(|v| v.key == key) {
                Some(v) if v.secret && !var.secret => {
                    return Err(CoreError::invalid(format!(
                        "enter the value of {key} again to make it visible"
                    )));
                }
                Some(v) => v.value.clone(),
                None => return Err(CoreError::invalid(format!("{key} needs a value"))),
            },
        };
        if !valid_env_value(&value) {
            return Err(CoreError::invalid(format!(
                "value of {key} is too long (8 KB) or contains NUL"
            )));
        }
        out.push(StoredVar {
            key,
            value,
            secret: var.secret,
        });
    }
    Ok(out)
}

/// The shared variables under the site's own: a site variable replaces a shared one with the
/// same name. Shared first, then the site's, in their order.
pub(super) fn merge_vars(shared: Vec<StoredVar>, own: Vec<StoredVar>) -> Vec<StoredVar> {
    let mut out: Vec<StoredVar> = shared
        .into_iter()
        .filter(|s| !own.iter().any(|o| o.key == s.key))
        .collect();
    out.extend(own);
    out
}

/// A node app's environment: the subscription's shared variables (stored form, as in
/// `subscriptions.shared_env`) under the app's own.
pub(crate) fn merge_app_env(
    shared: &Value,
    own: BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut env: BTreeMap<String, String> = stored_env(shared.clone())
        .into_iter()
        .map(|v| (v.key, v.value))
        .collect();
    env.extend(own);
    env
}

/// Names the app runtime sets itself; refused in the shared list so it can reach node apps.
const APP_RESERVED: [&str; 5] = ["PORT", "HOST", "HOME", "USER", "LOGNAME"];

#[derive(Debug, Serialize)]
pub struct SharedEnv {
    pub env: Vec<EnvVarView>,
}

#[derive(Debug, Serialize)]
pub struct SharedEnvChange {
    pub env: Vec<EnvVarView>,
    /// Node apps restarted to pick up the change.
    pub restarted: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SetSharedEnv {
    pub subscription_id: i64,
    /// The complete list; variables not in it are removed.
    pub env: Vec<EnvVarInput>,
}

/// The subscription's shared variables (secret values hidden).
pub async fn shared_env(core: &Core, subscription_id: i64) -> CoreResult<SharedEnv> {
    let stored: Option<Value> =
        sqlx::query_scalar("SELECT shared_env FROM subscriptions WHERE id = $1")
            .bind(subscription_id)
            .fetch_optional(&core.db)
            .await?;
    let stored = stored.ok_or_else(|| CoreError::not_found("subscription"))?;
    Ok(SharedEnv {
        env: views(&stored_env(stored)),
    })
}

/// Replaces the shared variables; running node apps of the subscription are restarted with
/// the new environment, builds use it from the next deployment. Logged as `subscription.env`
/// with the variable names (never values).
pub async fn set_shared_env(
    core: &Core,
    actor: &Actor,
    input: SetSharedEnv,
) -> CoreResult<SharedEnvChange> {
    crate::core::access::subscription(core, actor, input.subscription_id).await?;
    let mut log = Entry::new("subscription.env").subscription(input.subscription_id);
    let result = save_shared(core, &mut log, input).await;
    log.finish(core, actor, result).await
}

async fn save_shared(
    core: &Core,
    log: &mut Entry,
    input: SetSharedEnv,
) -> CoreResult<SharedEnvChange> {
    let id = input.subscription_id;
    let mut tx = core.db.begin().await?;
    let row: Option<(String, String, Value)> = sqlx::query_as(
        "SELECT COALESCE(name, domain), status, shared_env FROM subscriptions WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let (domain, status, current) = row.ok_or_else(|| CoreError::not_found("subscription"))?;
    log.label(&domain);
    let env = resolve_env(input.env, &stored_env(current), &APP_RESERVED)?;
    let names = |secret: bool| -> Vec<&str> {
        env.iter()
            .filter(|v| v.secret == secret)
            .map(|v| v.key.as_str())
            .collect()
    };
    log.detail("env", names(false));
    log.detail("secrets", names(true));
    sqlx::query("UPDATE subscriptions SET shared_env = $2 WHERE id = $1")
        .bind(id)
        .bind(sealed(&env)?)
        .execute(&mut *tx)
        .await?;
    let restarted: Vec<String> = if status == "active" {
        sqlx::query_scalar(
            "SELECT d.name FROM site_runtimes r JOIN domains d ON d.id = r.domain_id
             WHERE d.subscription_id = $1 AND r.runtime = 'node' AND r.running ORDER BY d.id",
        )
        .bind(id)
        .fetch_all(&mut *tx)
        .await?
    } else {
        Vec::new()
    };
    // Rewrites the app units (environment files) and restarts the running apps.
    crate::core::apps::sync(core, &mut tx, id, &status).await?;
    tx.commit().await?;
    log.detail("restarted", &restarted);
    Ok(SharedEnvChange {
        env: views(&env),
        restarted,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn var(key: &str, value: Option<&str>, secret: bool) -> EnvVarInput {
        EnvVarInput {
            key: key.into(),
            value: value.map(str::to_string),
            secret,
        }
    }

    fn stored(key: &str, value: &str, secret: bool) -> StoredVar {
        StoredVar {
            key: key.into(),
            value: value.into(),
            secret,
        }
    }

    #[test]
    fn keeps_secret_values_the_form_never_saw() {
        let current = vec![stored("TOKEN", "s3cret", true), stored("A", "1", false)];
        let env = resolve_env(
            vec![var("TOKEN", None, true), var(" B ", Some("2"), false)],
            &current,
            &[],
        )
        .unwrap();
        assert_eq!(
            env,
            vec![stored("TOKEN", "s3cret", true), stored("B", "2", false)]
        );
    }

    #[test]
    fn refuses_bad_lists() {
        let current = vec![stored("TOKEN", "s3cret", true)];
        assert!(resolve_env(vec![var("NEW", None, false)], &current, &[]).is_err());
        assert!(resolve_env(vec![var("TOKEN", None, false)], &current, &[]).is_err());
        assert!(
            resolve_env(
                vec![var("A", Some("1"), false), var("A", Some("2"), false)],
                &[],
                &[]
            )
            .is_err()
        );
        assert!(resolve_env(vec![var("HOME", Some("/"), false)], &[], &[]).is_err());
        assert!(resolve_env(vec![var("GIT_DIR", Some("/"), false)], &[], &[]).is_err());
        assert!(resolve_env(vec![var("A", Some("x\0"), false)], &[], &[]).is_err());
        assert!(resolve_env(vec![var("PORT", Some("1"), false)], &[], &APP_RESERVED).is_err());
        assert!(resolve_env(vec![var("PORT", Some("1"), false)], &[], &[]).is_ok());
        let many = (0..=MAX_ENV_VARS)
            .map(|i| var(&format!("V{i}"), Some(""), false))
            .collect();
        assert!(resolve_env(many, &[], &[]).is_err());
    }

    #[test]
    fn site_variables_win_over_shared_ones() {
        let shared = vec![
            stored("API_URL", "https://shared", false),
            stored("TOKEN", "shared-secret", true),
            stored("ONLY_SHARED", "x", false),
        ];
        let own = vec![stored("TOKEN", "own", false), stored("ONLY_OWN", "y", true)];
        let merged = merge_vars(shared, own);
        assert_eq!(
            merged,
            vec![
                stored("API_URL", "https://shared", false),
                stored("ONLY_SHARED", "x", false),
                stored("TOKEN", "own", false),
                stored("ONLY_OWN", "y", true),
            ]
        );
        let shared = serde_json::json!([
            {"key": "A", "value": "shared"},
            {"key": "B", "value": "shared"}
        ]);
        let own = BTreeMap::from([("B".to_string(), "app".to_string())]);
        let env = merge_app_env(&shared, own);
        assert_eq!(env.get("A").map(String::as_str), Some("shared"));
        assert_eq!(env.get("B").map(String::as_str), Some("app"));
        assert!(merge_app_env(&serde_json::json!("junk"), BTreeMap::new()).is_empty());
    }

    #[test]
    fn views_hide_secrets() {
        let env = vec![stored("TOKEN", "s3cret", true), stored("A", "1", false)];
        let v = views(&env);
        assert_eq!(v[0].value, None);
        assert_eq!(v[1].value.as_deref(), Some("1"));
        assert_eq!(
            stored_env(serde_json::json!([{"key": "A", "value": "1"}])),
            vec![stored("A", "1", false)]
        );
        assert!(stored_env(serde_json::json!("junk")).is_empty());
    }
}
