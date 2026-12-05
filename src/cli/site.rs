//! `metrial site ...`: hosting operations without the database, same code path as the core.

use super::parse::Command;
use crate::hosting::{self, HostingConfig, SiteSpec, git};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SiteAction {
    Provision,
    Suspend,
    Resume,
    Remove,
}

/// `words` are the arguments after `site`.
pub fn parse(words: &[&str]) -> Option<Command> {
    match words {
        [
            "deploy",
            domain,
            "--user",
            user,
            "--repo",
            repo,
            "--branch",
            branch,
        ] => Some(Command::Deploy {
            domain: domain.trim().to_lowercase(),
            user: user.to_string(),
            repo: repo.to_string(),
            branch: branch.to_string(),
        }),
        [action, domain, "--user", user, rest @ ..] => {
            let action = match *action {
                "provision" => SiteAction::Provision,
                "suspend" => SiteAction::Suspend,
                "resume" => SiteAction::Resume,
                "remove" => SiteAction::Remove,
                _ => return None,
            };
            let takes_php = matches!(action, SiteAction::Provision | SiteAction::Resume);
            let php = match rest {
                [] => None,
                ["--no-php"] if takes_php => None,
                ["--php", version] if takes_php => Some(version.to_string()),
                _ => return None,
            };
            Some(Command::Site {
                action,
                domain: domain.trim().to_lowercase(),
                user: user.to_string(),
                php,
            })
        }
        _ => None,
    }
}

/// Runs one site action with the same hosting code the core uses.
pub fn site(
    action: SiteAction,
    domain: String,
    user: String,
    php: Option<String>,
) -> Result<(), String> {
    let cfg = HostingConfig::from_env();
    let spec = SiteSpec {
        domain,
        sys_user: user,
        php_version: php,
    };
    let (result, done) = match action {
        SiteAction::Provision => (hosting::provision(&cfg, &spec), "provisioned"),
        SiteAction::Suspend => (hosting::suspend(&cfg, &spec), "suspended"),
        SiteAction::Resume => (hosting::resume(&cfg, &spec), "resumed"),
        SiteAction::Remove => (
            hosting::remove(&cfg, &spec.domain, &spec.sys_user),
            "removed",
        ),
    };
    result.map_err(|e| e.to_string())?;
    println!("site {done}: {}", spec.domain);
    Ok(())
}

/// Deploys a repository into a site's `httpdocs` (as a new release named by the current unix
/// time, keeping 5) and prints the log. Returns whether the deployment succeeded.
pub fn deploy(domain: String, user: String, repo: String, branch: String) -> bool {
    let cfg = HostingConfig::from_env();
    let release = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_secs() as i64);
    let spec = git::GitSpec {
        site: domain.clone(),
        domain,
        sys_user: user,
        docroot: "httpdocs".into(),
        key: git::LEGACY_KEY.into(),
        url: repo,
        branch,
        subdir: String::new(),
        build: git::BuildSpec::default(),
        shared_paths: Vec::new(),
        release,
        keep: 5,
        limits: None,
    };
    let report = git::deploy(&cfg, &spec);
    print!("{}", report.log);
    if let Some(commit) = &report.commit {
        println!("commit {} {}", commit.sha, commit.subject);
    }
    report.success
}
