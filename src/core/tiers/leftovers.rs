//! What is already in place on a subscription when it becomes `trusted`. Staff lose their write
//! access at that moment, but what they (or anyone) set up before stays and keeps working as
//! the subscription's user, which a rootful stack can turn into root. Nothing is revoked: files,
//! code and repositories cannot be cleaned by the panel, so a partial revoke would only look
//! safe. The admin is shown the list and confirms.

use serde::Serialize;

use crate::core::{Core, CoreResult};

/// One kind of access or code that stays, with its instances.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Leftover {
    /// `ssh_keys`, `ssh_password`, `git`, `cron`, `apps`, `stacks`, `databases`, `mailboxes`
    /// or `deployments`.
    pub kind: &'static str,
    pub items: Vec<String>,
}

/// Instances named per kind; the rest is counted.
const MAX_ITEMS: usize = 10;
const MAX_ITEM_CHARS: usize = 100;

const QUERIES: &[(&str, &str)] = &[
    // Type and comment, not the key itself.
    (
        "ssh_keys",
        "SELECT concat_ws(' ', split_part(public_key, ' ', 1), NULLIF(split_part(public_key, ' ', 3), ''))
         FROM subscription_ssh_keys WHERE subscription_id = $1 ORDER BY id",
    ),
    // The panel does not store the password: the last change in the action log tells.
    (
        "ssh_password",
        "SELECT concat('set or changed ', to_char(at AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI'),
                       ' UTC by ', actor_label)
         FROM action_log
         WHERE subscription_id = $1 AND action = 'access.password' AND result = 'ok'
         ORDER BY id DESC LIMIT 1",
    ),
    // Whoever can push to the repository or knows the webhook URL deploys from it.
    (
        "git",
        "SELECT concat(d.name, ': ', s.url, ' (', g.branch, ')',
                       CASE WHEN g.auto_deploy THEN ', deploys on push' ELSE '' END)
         FROM site_git g JOIN git_sources s ON s.id = g.source_id JOIN domains d ON d.id = g.domain_id
         WHERE d.subscription_id = $1 ORDER BY d.name",
    ),
    (
        "cron",
        "SELECT concat(schedule, ' ', command, CASE WHEN enabled THEN '' ELSE ' (disabled)' END)
         FROM cron_jobs WHERE subscription_id = $1 ORDER BY id",
    ),
    (
        "apps",
        "SELECT concat(d.name, ': ', CASE r.runtime WHEN 'node' THEN r.command ELSE 'container' END)
         FROM site_runtimes r JOIN domains d ON d.id = r.domain_id
         WHERE d.subscription_id = $1 AND r.runtime IN ('node', 'container')
         UNION ALL
         SELECT concat(d.name, ' ', p.name, ': ', p.command)
         FROM site_processes p JOIN domains d ON d.id = p.domain_id
         WHERE d.subscription_id = $1
         ORDER BY 1",
    ),
    (
        "stacks",
        "SELECT concat(c.name, CASE WHEN c.source = 'git' THEN concat(' (', c.file, ' of ', d.name, ')')
                                    ELSE ' (pasted compose file)' END)
         FROM compose_stacks c LEFT JOIN domains d ON d.id = c.domain_id
         WHERE c.subscription_id = $1 ORDER BY c.name",
    ),
    (
        "databases",
        "SELECT concat(engine, ':', name) FROM databases WHERE subscription_id = $1 ORDER BY name",
    ),
    (
        "mailboxes",
        "SELECT concat(m.local_part, '@', d.name) FROM mailboxes m JOIN domains d ON d.id = m.domain_id
         WHERE d.subscription_id = $1 ORDER BY 1",
    ),
    (
        "deployments",
        "SELECT concat(d.name, ': ', x.status) FROM deployments x JOIN domains d ON d.id = x.domain_id
         WHERE x.subscription_id = $1 AND x.status IN ('queued', 'running') ORDER BY x.id",
    ),
];

fn shorten(mut items: Vec<String>) -> Vec<String> {
    let more = items.len().saturating_sub(MAX_ITEMS);
    items.truncate(MAX_ITEMS);
    for item in &mut items {
        if item.chars().count() > MAX_ITEM_CHARS {
            *item = item.chars().take(MAX_ITEM_CHARS).chain(['…']).collect();
        }
    }
    if more > 0 {
        items.push(format!("+{more}"));
    }
    items
}

pub(super) async fn of(core: &Core, subscription_id: i64) -> CoreResult<Vec<Leftover>> {
    let mut out = Vec::new();
    for &(kind, query) in QUERIES {
        let items: Vec<String> = sqlx::query_scalar(query)
            .bind(subscription_id)
            .fetch_all(&core.db)
            .await?;
        if !items.is_empty() {
            out.push(Leftover {
                kind,
                items: shorten(items),
            });
        }
    }
    Ok(out)
}

/// The refusal of an unconfirmed `trusted`, naming what stays.
pub(super) fn confirm_message(domain: &str, leftovers: &[Leftover]) -> String {
    let listed = listed(leftovers);
    format!(
        "confirm is needed to make {domain} trusted: whoever can run something on it may then get root. \
         Staff lose write access; what is there stays and keeps working, so check it first ({listed}). \
         Files, running processes and secrets read earlier stay too."
    )
}

/// The leftovers as one line of a confirmation.
pub(super) fn listed(leftovers: &[Leftover]) -> String {
    let listed: Vec<String> = leftovers
        .iter()
        .map(|l| format!("{}: {}", l.kind.replace('_', " "), l.items.join(", ")))
        .collect();
    if listed.is_empty() {
        "no keys, jobs, repositories or apps".to_string()
    } else {
        listed.join("; ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_lists_and_items_are_shortened() {
        let items = (0..13).map(|i| format!("{i}{}", "x".repeat(200))).collect();
        let out = shorten(items);
        assert_eq!(out.len(), MAX_ITEMS + 1);
        assert_eq!(out[MAX_ITEMS], "+3");
        assert_eq!(out[0].chars().count(), MAX_ITEM_CHARS + 1);
    }

    #[test]
    fn the_refusal_names_what_stays() {
        let m = confirm_message(
            "a.test",
            &[Leftover {
                kind: "ssh_keys",
                items: vec!["ssh-ed25519 eve".into()],
            }],
        );
        assert!(m.contains("ssh keys: ssh-ed25519 eve"), "{m}");
        assert!(confirm_message("a.test", &[]).contains("no keys"));
    }
}
