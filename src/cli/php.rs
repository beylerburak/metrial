//! `metrial php show|set <subscription>`: per-subscription PHP over the core, and
//! `metrial php versions`: the PHP versions installed on the server.

use super::args::Args;
use super::output::fields;
use super::run::show;
use crate::core::{
    Actor, Core, CoreError, CoreResult,
    php::{self, PhpChange, PhpVersions, PhpView},
    subscriptions,
};

/// Settings flags of `php set`; `None` keeps the current value.
#[derive(Debug, Default, PartialEq)]
pub struct SettingFlags {
    pub memory_limit: Option<String>,
    pub upload_max_filesize: Option<String>,
    pub post_max_size: Option<String>,
    pub max_execution_time: Option<u32>,
    pub max_input_vars: Option<u32>,
    pub display_errors: Option<bool>,
    pub opcache: Option<bool>,
    pub timezone: Option<String>,
    /// `--mail-from <address|auto>`: envelope sender of PHP mail(); `auto` = the panel's choice.
    pub mail_from: Option<String>,
}

impl SettingFlags {
    fn any(&self) -> bool {
        *self != Self::default()
    }
}

#[derive(Debug, PartialEq)]
pub enum PhpOp {
    Versions,
    Show(String),
    Set {
        subscription: String,
        enabled: Option<bool>,
        version: Option<String>,
        settings: SettingFlags,
        /// File with `key = value` lines (`-` for stdin); replaces the additional directives.
        directives_file: Option<String>,
    },
}

fn on_off(a: &mut Args, name: &str) -> Result<Option<bool>, String> {
    a.value(name)?
        .map(|v| match v.as_str() {
            "on" => Ok(true),
            "off" => Ok(false),
            _ => Err(format!("--{name} must be on or off")),
        })
        .transpose()
}

pub fn parse(verb: &str, a: &mut Args) -> Result<PhpOp, String> {
    Ok(match verb {
        "versions" => PhpOp::Versions,
        "show" => PhpOp::Show(a.required("subscription")?),
        "set" => PhpOp::Set {
            subscription: a.required("subscription")?,
            enabled: on_off(a, "php")?,
            version: a.value("version")?,
            settings: SettingFlags {
                memory_limit: a.value("memory-limit")?,
                upload_max_filesize: a.value("upload-max-filesize")?,
                post_max_size: a.value("post-max-size")?,
                max_execution_time: a.number("max-execution-time")?,
                max_input_vars: a.number("max-input-vars")?,
                display_errors: on_off(a, "display-errors")?,
                opcache: on_off(a, "opcache")?,
                timezone: a.value("timezone")?,
                mail_from: a.value("mail-from")?,
            },
            directives_file: a.value("directives-file")?,
        },
        _ => return Err(format!("unknown command 'php {verb}'")),
    })
}

pub async fn run(core: &Core, op: PhpOp, as_json: bool) -> CoreResult<()> {
    match op {
        PhpOp::Versions => show(as_json, &php::versions(core), versions_view),
        PhpOp::Show(key) => {
            let id = subscriptions::resolve(core, &key).await?;
            show(as_json, &php::show(core, id).await?, view);
        }
        PhpOp::Set {
            subscription,
            enabled,
            version,
            settings: flags,
            directives_file,
        } => {
            let id = subscriptions::resolve(core, &subscription).await?;
            let settings = if flags.any() {
                let mut s = php::show(core, id).await?.settings;
                let f = flags;
                s.memory_limit = f.memory_limit.unwrap_or(s.memory_limit);
                s.upload_max_filesize = f.upload_max_filesize.unwrap_or(s.upload_max_filesize);
                s.post_max_size = f.post_max_size.unwrap_or(s.post_max_size);
                s.max_execution_time = f.max_execution_time.unwrap_or(s.max_execution_time);
                s.max_input_vars = f.max_input_vars.unwrap_or(s.max_input_vars);
                s.display_errors = f.display_errors.unwrap_or(s.display_errors);
                s.opcache = f.opcache.unwrap_or(s.opcache);
                s.timezone = f.timezone.unwrap_or(s.timezone);
                if let Some(from) = f.mail_from {
                    s.mail_from = (from != "auto" && !from.is_empty()).then_some(from);
                }
                Some(s)
            } else {
                None
            };
            let directives = match directives_file.as_deref() {
                None => None,
                Some("-") => Some(
                    std::io::read_to_string(std::io::stdin())
                        .map_err(|e| CoreError::Internal(e.to_string()))?,
                ),
                Some(path) => Some(
                    std::fs::read_to_string(path)
                        .map_err(|e| CoreError::invalid(format!("{path}: {e}")))?,
                ),
            };
            let change = PhpChange {
                subscription_id: id,
                enabled,
                version,
                settings,
                directives,
            };
            show(
                as_json,
                &php::update(core, &Actor::Cli, change).await?,
                view,
            );
        }
    }
    Ok(())
}

fn versions_view(v: &PhpVersions) -> String {
    match &v.default {
        None => "no PHP-FPM versions detected (set METRIAL_PHP_VERSIONS in development)\n".into(),
        Some(newest) => {
            let mut out = String::new();
            for version in &v.installed {
                let mark = if version == newest { "  (default)" } else { "" };
                out.push_str(&format!("{version}{mark}\n"));
            }
            out
        }
    }
}

fn view(v: &PhpView) -> String {
    let s = &v.settings;
    let on = |b: bool| if b { "on" } else { "off" }.to_string();
    let installed = if v.installed.is_empty() {
        "(not detected)".to_string()
    } else {
        v.installed.join(", ")
    };
    let mut out = fields(&[
        ("php", on(v.enabled)),
        ("version", v.version.clone()),
        ("plan version", v.plan_version.clone()),
        ("installed", installed),
        ("memory_limit", s.memory_limit.clone()),
        ("upload_max_filesize", s.upload_max_filesize.clone()),
        ("post_max_size", s.post_max_size.clone()),
        ("max_execution_time", format!("{}s", s.max_execution_time)),
        ("max_input_vars", s.max_input_vars.to_string()),
        ("display_errors", on(s.display_errors)),
        ("opcache", on(s.opcache)),
        ("timezone", s.timezone.clone()),
        (
            "mail sender",
            match &s.mail_from {
                Some(from) => from.clone(),
                None => format!("{} (auto)", v.mail_sender),
            },
        ),
    ]);
    if !v.directives.is_empty() {
        out.push_str("additional directives:\n");
        for line in v.directives.lines() {
            out.push_str(&format!("  {line}\n"));
        }
    }
    out
}
