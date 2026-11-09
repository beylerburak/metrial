//! Push webhook from GitHub, GitLab or Gitea. The unguessable token is the credential.

use serde::Serialize;
use serde_json::Value;

use super::{
    Deployment, deploy,
    paths::{Graph, decide},
    site::WEBHOOK_TOKEN_BYTES,
};
use crate::core::{Actor, Core, CoreError, CoreResult, secret};

/// A site the push concerned that was not deployed.
#[derive(Debug, Serialize)]
pub struct Skipped {
    pub domain: String,
    pub reason: String,
}

#[derive(Debug)]
pub enum WebhookOutcome {
    /// Not a push (ping, tag, branch deletion).
    Ignored,
    /// A push: the deployments it started and the sites it concerned but could not deploy.
    /// Both empty when no site follows the branch or none of their folders changed.
    Pushed {
        queued: Vec<Deployment>,
        skipped: Vec<Skipped>,
    },
}

/// A push event as far as deployments care.
#[derive(Debug, PartialEq)]
pub struct Push {
    pub branch: String,
    /// Repository paths the push changed; `None` when the payload does not say (force push,
    /// truncated commit list): every site of the branch deploys then.
    pub changed: Option<Vec<String>>,
}

/// Checks the token (one per subscription and repository) and deploys the sites of that
/// repository whose branch was pushed, whose auto-deploy is on and whose subdirectory or
/// watch paths contain a changed file. Unknown or malformed tokens are `NotFound`.
pub async fn webhook(core: &Core, token: &str, body: &[u8]) -> CoreResult<WebhookOutcome> {
    if !secret::is_hex(token, WEBHOOK_TOKEN_BYTES) {
        return Err(CoreError::not_found("webhook"));
    }
    let found: Option<(i64, String)> =
        sqlx::query_as("SELECT id, webhook_token FROM git_sources WHERE webhook_token = $1")
            .bind(token)
            .fetch_optional(&core.db)
            .await?;
    // The lookup is by token; the comparison below is the actual (constant-time) check.
    let (source_id, stored) = found.ok_or_else(|| CoreError::not_found("webhook"))?;
    if !secret::eq(token, &stored) {
        return Err(CoreError::not_found("webhook"));
    }
    let Some(push) = parse_push(body) else {
        return Ok(WebhookOutcome::Ignored);
    };
    let sites = sqlx::query_as::<_, PushSite>(
        "SELECT g.domain_id, d.name, g.subdir, g.watch_paths, g.workspace_deps,
                g.workspace_packages
         FROM site_git g JOIN domains d ON d.id = g.domain_id
         WHERE g.source_id = $1 AND g.branch = $2 AND g.auto_deploy ORDER BY d.id",
    )
    .bind(source_id)
    .bind(&push.branch)
    .fetch_all(&core.db)
    .await?;
    let (mut queued, mut skipped) = (Vec::new(), Vec::new());
    for site in sites {
        let graph = site
            .workspace_deps
            .as_deref()
            .zip(site.workspace_packages.as_deref())
            .map(|(deps, packages)| Graph { deps, packages });
        let decision = decide(
            push.changed.as_deref(),
            &site.subdir,
            &site.watch_paths,
            graph,
        );
        if !decision.deploy {
            remember(core, site.domain_id, false, &decision.reason).await;
            continue;
        }
        match deploy(core, &Actor::Webhook, site.domain_id).await {
            Ok(d) => {
                remember(core, site.domain_id, true, &decision.reason).await;
                let _ = sqlx::query("UPDATE deployments SET trigger_reason = $2 WHERE id = $1")
                    .bind(d.id)
                    .bind(&decision.reason)
                    .execute(&core.db)
                    .await;
                queued.push(Deployment {
                    trigger_reason: Some(decision.reason),
                    ..d
                });
            }
            Err(e) => match pending(core, site.domain_id).await {
                // A queued deployment fetches the branch when its build slot comes: it will
                // build this push too. A running one has fetched already: deploy again after.
                Some(status) => {
                    let reason = if status == "queued" {
                        format!("{}; a queued deployment will build it", decision.reason)
                    } else {
                        format!(
                            "{}; deploys again when the running deployment ends",
                            decision.reason
                        )
                    };
                    remember(core, site.domain_id, true, &reason).await;
                }
                None => {
                    remember(core, site.domain_id, false, &e.to_string()).await;
                    skipped.push(Skipped {
                        domain: site.name,
                        reason: e.to_string(),
                    });
                }
            },
        }
    }
    Ok(WebhookOutcome::Pushed { queued, skipped })
}

#[derive(sqlx::FromRow)]
struct PushSite {
    domain_id: i64,
    name: String,
    subdir: String,
    watch_paths: Vec<String>,
    workspace_deps: Option<Vec<String>>,
    workspace_packages: Option<Vec<String>>,
}

/// Stores why the last push deployed the site or not (`git show`).
async fn remember(core: &Core, domain_id: i64, deployed: bool, reason: &str) {
    let _ = sqlx::query(
        "UPDATE site_git SET last_push_at = now(), last_push_deployed = $2, last_push_reason = $3
         WHERE domain_id = $1",
    )
    .bind(domain_id)
    .bind(deployed)
    .bind(reason)
    .execute(&core.db)
    .await;
}

/// The status of the site's active deployment; a running one is marked to deploy again.
async fn pending(core: &Core, domain_id: i64) -> Option<String> {
    let status: String = sqlx::query_scalar(
        "SELECT status FROM deployments WHERE domain_id = $1 AND status IN ('queued', 'running')
         ORDER BY id DESC LIMIT 1",
    )
    .bind(domain_id)
    .fetch_optional(&core.db)
    .await
    .ok()
    .flatten()?;
    if status == "running" {
        sqlx::query("UPDATE site_git SET redeploy_pending = true WHERE domain_id = $1")
            .bind(domain_id)
            .execute(&core.db)
            .await
            .ok()?;
        // It may have ended before the mark landed: then nobody would see it.
        if super::deployments::take_redeploy(core, domain_id).await {
            let _ = deploy(core, &Actor::Webhook, domain_id).await;
        }
    }
    Some(status)
}

/// GitHub can post `payload=<urlencoded json>`; GitLab and Gitea post JSON directly.
fn payload_json(body: &[u8]) -> Option<Value> {
    match body.strip_prefix(b"payload=") {
        Some(encoded) => serde_json::from_slice(&percent_decode(encoded)).ok(),
        None => serde_json::from_slice(body).ok(),
    }
}

fn percent_decode(input: &[u8]) -> Vec<u8> {
    let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        match input[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < input.len()
                && hex(input[i + 1]).is_some()
                && hex(input[i + 2]).is_some() =>
            {
                out.push(hex(input[i + 1]).unwrap_or(0) * 16 + hex(input[i + 2]).unwrap_or(0));
                i += 2;
            }
            b => out.push(b),
        }
        i += 1;
    }
    out
}

/// The branch and changed files of a push to a branch; `None` for anything else (ping, tag,
/// garbage) and for a branch deletion (GitHub/Gitea send `"deleted": true`, GitLab an all-zero
/// `after`).
pub fn parse_push(body: &[u8]) -> Option<Push> {
    let payload = payload_json(body)?;
    let branch = payload["ref"].as_str()?.strip_prefix("refs/heads/")?;
    if branch.is_empty() {
        return None;
    }
    let deleted = payload["deleted"].as_bool() == Some(true)
        || payload["after"]
            .as_str()
            .is_some_and(|a| !a.is_empty() && a.bytes().all(|b| b == b'0'));
    if deleted {
        return None;
    }
    Some(Push {
        branch: branch.to_string(),
        changed: changed_files(&payload),
    })
}

/// Files of `commits[].added/modified/removed` (GitHub, GitLab, Gitea). `None` when the list
/// cannot be trusted to be complete: a force push, no commits, a commit without the lists, or
/// GitLab's cut-off list (`total_commits_count` above the commits sent).
fn changed_files(payload: &Value) -> Option<Vec<String>> {
    if payload["forced"].as_bool() == Some(true) {
        return None;
    }
    let commits = payload["commits"].as_array().filter(|c| !c.is_empty())?;
    if payload["total_commits_count"]
        .as_u64()
        .is_some_and(|total| total > commits.len() as u64)
    {
        return None;
    }
    let mut files: Vec<String> = Vec::new();
    for commit in commits {
        for list in ["added", "modified", "removed"] {
            for f in commit[list].as_array()? {
                let f = f.as_str()?.to_string();
                if !files.contains(&f) {
                    files.push(f);
                }
            }
        }
    }
    Some(files)
}

/// True for a push to exactly `refs/heads/<branch>` that does not delete it.
#[cfg(test)]
fn is_push_to(body: &[u8], branch: &str) -> bool {
    parse_push(body).is_some_and(|p| p.branch == branch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn push(r: &str) -> Vec<u8> {
        json!({ "ref": r, "after": "abc123", "repository": { "name": "x" } })
            .to_string()
            .into_bytes()
    }

    #[test]
    fn deploys_only_the_connected_branch() {
        assert!(is_push_to(&push("refs/heads/main"), "main"));
        assert!(is_push_to(&push("refs/heads/release/1.2"), "release/1.2"));
        assert!(!is_push_to(&push("refs/heads/dev"), "main"));
        assert!(!is_push_to(&push("refs/heads/main2"), "main"));
        assert!(!is_push_to(&push("refs/heads/feature/main"), "main"));
        assert!(!is_push_to(&push("refs/tags/main"), "main"));
        assert!(!is_push_to(&push("main"), "main"));
    }

    #[test]
    fn ignores_non_push_and_garbage() {
        assert!(!is_push_to(
            br#"{"zen":"Keep it logically awesome."}"#,
            "main"
        ));
        assert!(!is_push_to(b"not json", "main"));
        assert!(!is_push_to(b"", "main"));
        assert!(!is_push_to(br#"{"ref": 5}"#, "main"));
    }

    #[test]
    fn ignores_branch_deletions() {
        let github = json!({ "ref": "refs/heads/main", "deleted": true }).to_string();
        assert!(!is_push_to(github.as_bytes(), "main"));
        let gitlab = json!({ "ref": "refs/heads/main", "after": "0".repeat(40) }).to_string();
        assert!(!is_push_to(gitlab.as_bytes(), "main"));
    }

    #[test]
    fn accepts_github_form_encoded_payloads() {
        let json = r#"{"ref":"refs/heads/main","after":"abc"}"#;
        let encoded: String = json
            .bytes()
            .map(|b| match b {
                b'a'..=b'z' | b'0'..=b'9' => (b as char).to_string(),
                b' ' => "+".into(),
                _ => format!("%{b:02X}"),
            })
            .collect();
        assert!(is_push_to(format!("payload={encoded}").as_bytes(), "main"));
        assert!(!is_push_to(format!("payload={encoded}").as_bytes(), "dev"));
        assert_eq!(percent_decode(b"a%2Fb+c%zz%4"), b"a/b c%zz%4");
    }

    #[test]
    fn changed_files_from_the_commits() {
        let body = json!({
            "ref": "refs/heads/main",
            "after": "abc",
            "commits": [
                {"added": ["sites/a/new.txt"], "modified": ["sites/a/index.html"], "removed": []},
                {"added": [], "modified": ["sites/a/index.html", "README.md"], "removed": ["old"]}
            ]
        })
        .to_string();
        let push = parse_push(body.as_bytes()).unwrap();
        assert_eq!(push.branch, "main");
        assert_eq!(
            push.changed.unwrap(),
            vec!["sites/a/new.txt", "sites/a/index.html", "README.md", "old"]
        );
    }

    #[test]
    fn unknown_changes_mean_deploy_everything() {
        let cases = [
            json!({"ref": "refs/heads/main", "after": "a", "forced": true,
                   "commits": [{"added": [], "modified": ["x"], "removed": []}]}),
            json!({"ref": "refs/heads/main", "after": "a", "commits": []}),
            json!({"ref": "refs/heads/main", "after": "a"}),
            json!({"ref": "refs/heads/main", "after": "a", "commits": [{"id": "a"}]}),
            json!({"ref": "refs/heads/main", "after": "a", "total_commits_count": 30,
                   "commits": [{"added": [], "modified": ["x"], "removed": []}]}),
        ];
        for c in cases {
            let push = parse_push(c.to_string().as_bytes()).unwrap();
            assert_eq!(push.changed, None, "{c}");
        }
    }
}
