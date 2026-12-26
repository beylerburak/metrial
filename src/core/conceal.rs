//! What staff do not get to see in a status view of a `trusted` subscription (see
//! [`super::access`]): compose files, variable values, commands and their output, webhook URLs
//! and build logs. Adapters pass the views they return to staff through [`view`].

use std::collections::HashSet;

use serde_json::{Value, json};

use super::{
    Actor, Core, CoreResult, access,
    actions::ActionEntry,
    apps::{AppView, EnvVar},
    backups::Backup,
    cron::CronJobView,
    git::{DeploymentDetail, SiteGitView},
    stacks::StackView,
};

pub trait Conceal {
    /// The subscription the value belongs to.
    fn owner(&self) -> i64;

    /// Removes what is secret.
    fn conceal(&mut self);

    fn is_hidden(&self, hidden: &HashSet<i64>) -> bool {
        hidden.contains(&self.owner())
    }
}

/// One view or a collection of them.
pub trait Concealable {
    fn apply(&mut self, hidden: &HashSet<i64>);
}

impl<T: Conceal> Concealable for T {
    fn apply(&mut self, hidden: &HashSet<i64>) {
        if self.is_hidden(hidden) {
            self.conceal();
        }
    }
}

impl<T: Concealable> Concealable for Vec<T> {
    fn apply(&mut self, hidden: &HashSet<i64>) {
        self.iter_mut().for_each(|v| v.apply(hidden));
    }
}

impl<T: Concealable> Concealable for Option<T> {
    fn apply(&mut self, hidden: &HashSet<i64>) {
        if let Some(v) = self {
            v.apply(hidden);
        }
    }
}

/// `value` as `actor` may see it.
pub async fn view<T: Concealable>(core: &Core, actor: &Actor, mut value: T) -> CoreResult<T> {
    // Only staff: customers own no trusted subscription, admins see everything.
    if actor.is_staff() {
        value.apply(&access::hidden_subscriptions(core, actor).await?);
    }
    Ok(value)
}

fn values(env: &mut [EnvVar]) {
    env.iter_mut().for_each(|v| v.value = None);
}

impl Conceal for StackView {
    fn owner(&self) -> i64 {
        self.subscription_id
    }

    fn conceal(&mut self) {
        self.yaml = None;
        values(&mut self.env);
        // Both quote the compose file.
        self.warnings.clear();
        self.error = None;
    }
}

impl Conceal for AppView {
    fn owner(&self) -> i64 {
        self.subscription_id
    }

    fn conceal(&mut self) {
        self.command.clear();
        values(&mut self.env);
        self.headers.clear();
        for p in &mut self.processes {
            p.command.clear();
            values(&mut p.env);
        }
    }
}

impl Conceal for SiteGitView {
    fn owner(&self) -> i64 {
        self.subscription_id
    }

    fn conceal(&mut self) {
        // The URL holds the webhook's secret token; the public key is public.
        self.webhook_path.clear();
        self.webhook_url = None;
        self.build.command = None;
        self.build.env.iter_mut().for_each(|v| v.value = None);
    }
}

impl Conceal for CronJobView {
    fn owner(&self) -> i64 {
        self.job.subscription_id
    }

    fn conceal(&mut self) {
        self.job.command.clear();
        if let Some(run) = &mut self.last_run {
            run.output.clear();
        }
    }
}

impl Conceal for DeploymentDetail {
    fn owner(&self) -> i64 {
        self.deployment.subscription_id
    }

    fn conceal(&mut self) {
        self.log.clear();
    }
}

impl Conceal for ActionEntry {
    fn owner(&self) -> i64 {
        // No subscription has this id.
        self.subscription_id.unwrap_or(-1)
    }

    fn conceal(&mut self) {
        // `git.build` records the build command as `command`, `git.deploy` as `build`.
        if let Value::Object(detail) = &mut self.detail {
            detail.remove("command");
            detail.remove("build");
        }
        // Errors quote compose files and the tail of build logs.
        self.error = None;
    }
}

/// The manifest keys that carry no commands or variables.
const MANIFEST_KEPT: &[&str] = &[
    "format_version",
    "created_at",
    "subscription",
    "domains",
    "databases",
    "certificates",
    "mailboxes",
];

impl Conceal for Backup {
    fn owner(&self) -> i64 {
        self.subscription_id
    }

    fn conceal(&mut self) {
        if let Value::Object(m) = &mut self.manifest {
            m.retain(|k, _| MANIFEST_KEPT.contains(&k.as_str()));
        } else {
            self.manifest = json!({});
        }
    }

    /// Also a backup made while its subscription was trusted.
    fn is_hidden(&self, hidden: &HashSet<i64>) -> bool {
        hidden.contains(&self.subscription_id)
            || self.manifest["subscription"]["container_tier"] == "trusted"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(subscription_id: i64) -> ActionEntry {
        ActionEntry {
            id: 1,
            at: Default::default(),
            actor_kind: "cli".into(),
            actor_label: "cli".into(),
            action: "git.deploy".into(),
            target_type: None,
            target_id: None,
            target_label: None,
            subscription_id: Some(subscription_id),
            result: "error".into(),
            error: Some("build log: SECRET=1".into()),
            detail: json!({"command": "a", "build": "b", "branch": "main"}),
            ip: None,
        }
    }

    #[test]
    fn hidden_entries_lose_commands_and_errors() {
        let mut entries = vec![entry(7), entry(8)];
        entries.apply(&HashSet::from([7]));
        assert_eq!(entries[0].detail, json!({"branch": "main"}));
        assert_eq!(entries[0].error, None);
        assert_eq!(entries[1].detail["build"], "b");
        assert_eq!(entries[1].detail["command"], "a");
        assert!(entries[1].error.is_some());
    }
}
