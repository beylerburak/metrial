//! Names of the platform owner's own projects. A project opened with a name needs no domain:
//! its private name (`bungoo.metrial.internal`) stands in until one is added.

use sqlx::PgConnection;

use super::Project;
use crate::core::{CoreError, CoreResult};
use crate::hosting::private_name;

const MAX_NAME: usize = 60;

/// A name as stored: trimmed, single spaces, at least one letter (a bare number is an id).
pub(super) fn normalize(name: &str) -> CoreResult<String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.chars().count() > MAX_NAME {
        return Err(CoreError::invalid(format!(
            "a project name has at most {MAX_NAME} characters"
        )));
    }
    if !name.chars().any(char::is_alphabetic)
        || name.chars().any(|c| c.is_control() || "<>\"\\".contains(c))
        || private_name::is_private(&name.to_lowercase())
    {
        return Err(CoreError::invalid(
            "a project name needs a letter and has no < > \" or \\",
        ));
    }
    Ok(name)
}

/// Refuses a name another project already answers to (`id`: the project itself).
pub(super) async fn check_free(conn: &mut PgConnection, name: &str, id: i64) -> CoreResult<()> {
    let taken: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM subscriptions
                        WHERE id <> $2 AND (lower(name) = lower($1) OR domain = lower($1)))
             OR EXISTS (SELECT 1 FROM domains WHERE subscription_id <> $2 AND name = lower($1))",
    )
    .bind(name)
    .bind(id)
    .fetch_one(conn)
    .await?;
    if taken {
        return Err(CoreError::conflict("another project has this name"));
    }
    Ok(())
}

/// A free private name for a project called `name`.
pub(super) async fn private(conn: &mut PgConnection, name: &str) -> CoreResult<String> {
    let slug = private_name::slug(name);
    for n in 1..10_000 {
        let candidate = private_name::candidate(&slug, n);
        let taken: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM subscriptions WHERE domain = $1)
                 OR EXISTS (SELECT 1 FROM domains WHERE name = $1 OR site_key = $1)",
        )
        .bind(&candidate)
        .fetch_one(&mut *conn)
        .await?;
        if !taken {
            return Ok(candidate);
        }
    }
    Err(CoreError::conflict("another project has this name"))
}

impl Project {
    /// What people call it: its name, else its domain.
    pub fn label(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.domain)
    }

    /// Whether `text` (typed to confirm) names this project.
    pub fn is_called(&self, text: &str) -> bool {
        let text = text.trim();
        text == self.domain
            || self.name.as_deref() == Some(text)
            || self.address.as_deref() == Some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(normalize("  Bungoo   API ").unwrap(), "Bungoo API");
        assert_eq!(normalize("Işık 2").unwrap(), "Işık 2");
        for bad in ["", "  ", "42", "a<b", "a\"b", "x.metrial.internal"] {
            assert!(normalize(bad).is_err(), "{bad:?}");
        }
        assert!(normalize(&"a".repeat(61)).is_err());
    }
}
