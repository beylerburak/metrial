//! What does not exist for an actor: for staff, the `admin_only` projects (deleted ones too),
//! their records, the backups made while a project was admin only, and the names free text (the
//! action log, log lines, notifications) knows them by. Empty for everyone else.

use std::collections::HashSet;

use crate::core::{Actor, Core, CoreResult};

/// A backup made while its project was admin only (`m` is the manifest column).
pub(crate) const BACKUP_MADE_ADMIN_ONLY: &str = "manifest->'subscription'->>'admin_only' = 'true'";

/// The ids of the projects that do not exist for `actor`.
pub async fn projects(core: &Core, actor: &Actor) -> CoreResult<HashSet<i64>> {
    if !actor.is_staff() {
        return Ok(HashSet::new());
    }
    let ids: Vec<i64> = sqlx::query_scalar("SELECT subscription_id FROM hidden_from_staff")
        .fetch_all(&core.db)
        .await?;
    Ok(ids.into_iter().collect())
}

/// The records that do not exist for `actor`, with what free text calls them.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Absent {
    pub projects: Vec<i64>,
    /// `<target type>:<id>` as the action log names them.
    pub records: Vec<String>,
    /// Names, domains and system users, lower case.
    pub names: Vec<String>,
}

impl Absent {
    /// Whether `text` names one of them as a whole word (`m5` is not in `m51`; `a.test` is in
    /// `www.a.test`).
    pub fn mentions(&self, text: &str) -> bool {
        if self.names.is_empty() {
            return false;
        }
        let text = text.to_lowercase();
        self.names.iter().any(|name| has_word(&text, name))
    }

    /// The same rule as [`Self::mentions`] as a Postgres pattern for `~*`; `None` when there is
    /// nothing to mention.
    pub fn pattern(&self) -> Option<String> {
        if self.names.is_empty() {
            return None;
        }
        let words: Vec<String> = self.names.iter().map(|n| escape(n)).collect();
        Some(format!(
            "(^|[^[:alnum:]])({})($|[^[:alnum:]])",
            words.join("|")
        ))
    }
}

fn has_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
}

/// Every character that is not a letter or digit is escaped, so a name is matched literally.
fn escape(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars() {
        if !c.is_alphanumeric() && c != ' ' {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The names the projects `$1` go by. Former names and domains come from the labels of their own
/// action-log entries; one that another project uses now is that project's.
const NAMES: &str = "
    WITH own AS (
        SELECT name AS word FROM subscriptions WHERE id = ANY($1)
        UNION SELECT domain FROM subscriptions WHERE id = ANY($1)
        UNION SELECT sys_user FROM subscriptions WHERE id = ANY($1)
        UNION SELECT name FROM domains WHERE subscription_id = ANY($1)
        UNION SELECT unnest(hosts) FROM domains WHERE subscription_id = ANY($1)
        UNION SELECT unnest(names) FROM admin_only_removed WHERE subscription_id = ANY($1)
    ), former AS (
        SELECT target_label AS word FROM action_log
        WHERE subscription_id = ANY($1) AND target_type IN ('subscription', 'domain')
        EXCEPT
        (SELECT name FROM subscriptions WHERE NOT id = ANY($1)
         UNION ALL SELECT domain FROM subscriptions WHERE NOT id = ANY($1)
         UNION ALL SELECT name FROM domains WHERE NOT subscription_id = ANY($1))
    )
    SELECT DISTINCT lower(word) FROM (SELECT word FROM own UNION ALL SELECT word FROM former) w
    WHERE word IS NOT NULL AND word <> ''";

/// The records of the projects `$1`, and every backup made while its project was admin only.
const RECORDS: &str = "
    SELECT 'subscription:' || id FROM unnest($1::bigint[]) AS id
    UNION ALL SELECT 'domain:' || id FROM domains WHERE subscription_id = ANY($1)
    UNION ALL SELECT 'database:' || id FROM databases WHERE subscription_id = ANY($1)
    UNION ALL SELECT 'cron_job:' || id FROM cron_jobs WHERE subscription_id = ANY($1)
    UNION ALL SELECT 'deployment:' || id FROM deployments WHERE subscription_id = ANY($1)
    UNION ALL SELECT 'stack:' || id FROM compose_stacks WHERE subscription_id = ANY($1)
    UNION ALL SELECT 'monitor:' || id FROM monitors WHERE subscription_id = ANY($1)
    UNION ALL SELECT 'mailbox:' || t.id FROM mailboxes t JOIN domains d ON d.id = t.domain_id
        WHERE d.subscription_id = ANY($1)
    UNION ALL SELECT 'mail_alias:' || t.id FROM mail_aliases t JOIN domains d ON d.id = t.domain_id
        WHERE d.subscription_id = ANY($1)";

/// The names of one project, lower case (kept when an admin only project is deleted).
pub(crate) async fn names_of(core: &Core, subscription_id: i64) -> CoreResult<Vec<String>> {
    Ok(sqlx::query_scalar(NAMES)
        .bind(vec![subscription_id])
        .fetch_all(&core.db)
        .await?)
}

/// Everything that does not exist for `actor`.
pub async fn load(core: &Core, actor: &Actor) -> CoreResult<Absent> {
    if !actor.is_staff() {
        return Ok(Absent::default());
    }
    let projects: Vec<i64> = projects(core, actor).await?.into_iter().collect();
    let backups: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT 'backup:' || id FROM backups
         WHERE subscription_id = ANY($1) OR {BACKUP_MADE_ADMIN_ONLY}"
    )))
    .bind(&projects)
    .fetch_all(&core.db)
    .await?;
    let mut records = backups;
    let mut names = Vec::new();
    if !projects.is_empty() {
        records.extend(
            sqlx::query_scalar::<_, String>(RECORDS)
                .bind(&projects)
                .fetch_all(&core.db)
                .await?,
        );
        names = sqlx::query_scalar::<_, String>(NAMES)
            .bind(&projects)
            .fetch_all(&core.db)
            .await?;
        // A private name is shown without its suffix.
        let shown: Vec<String> = names
            .iter()
            .map(|n| crate::hosting::private_name::shown(n).to_string())
            .filter(|n| !names.contains(n))
            .collect();
        names.extend(shown);
    }
    Ok(Absent {
        projects,
        records,
        names,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn absent(names: &[&str]) -> Absent {
        Absent {
            names: names.iter().map(|n| n.to_string()).collect(),
            ..Absent::default()
        }
    }

    #[test]
    fn names_are_whole_words() {
        let a = absent(&["m5", "secret.test", "my app"]);
        for text in [
            "m5",
            "created m5_shop",
            "https://WWW.Secret.test/a",
            "Deploy of My App failed",
            "a@secret.test",
        ] {
            assert!(a.mentions(text), "{text}");
        }
        for text in ["m51", "xm5", "notsecret.test", "secretxtest", "my apps"] {
            assert!(!a.mentions(text), "{text}");
        }
        assert!(!absent(&[]).mentions("m5"));
        assert_eq!(absent(&[]).pattern(), None);
        assert_eq!(
            absent(&["a.test", "x (1)"]).pattern().unwrap(),
            r"(^|[^[:alnum:]])(a\.test|x \(1\))($|[^[:alnum:]])"
        );
    }
}
