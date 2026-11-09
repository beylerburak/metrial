//! `metrial git build|detect <domain>`: the build step of a site's git deployments.
//!
//! Variables come from files (`KEY=VALUE` lines, `-` for stdin), never from the command line,
//! so secret values stay out of shell history and `ps`.

use super::args::Args;
use super::output::fields;
use super::run::show;
use crate::core::{
    Actor, Core, CoreError, CoreResult, domains,
    git::{self, BuildView, EnvVarInput, EnvVarView, SetBuild},
};

#[derive(Debug, PartialEq)]
pub enum BuildOp {
    /// Changes the build settings; `None` keeps the current value.
    Set {
        domain: String,
        /// `Some("")` removes the build step.
        command: Option<String>,
        publish_dir: Option<String>,
        /// Replaces the plain variables.
        env_file: Option<String>,
        /// Replaces the secret variables.
        secret_env_file: Option<String>,
    },
    Detect(String),
}

pub fn parse(verb: &str, a: &mut Args) -> Result<BuildOp, String> {
    Ok(match verb {
        "build" => {
            let op = BuildOp::Set {
                domain: a.required("domain")?,
                command: a.value("command")?,
                publish_dir: a.value("publish")?,
                env_file: a.value("env-file")?,
                secret_env_file: a.value("secret-env-file")?,
            };
            if let BuildOp::Set {
                command: None,
                publish_dir: None,
                env_file: None,
                secret_env_file: None,
                ..
            } = &op
            {
                return Err(
                    "nothing to change (see `metrial git show` for the current build)".into(),
                );
            }
            if let BuildOp::Set {
                env_file: Some(a),
                secret_env_file: Some(b),
                ..
            } = &op
                && a == "-"
                && b == "-"
            {
                return Err("only one of --env-file and --secret-env-file can read stdin".into());
            }
            op
        }
        "detect" => BuildOp::Detect(a.required("domain")?),
        _ => return Err(format!("unknown command 'git {verb}'")),
    })
}

/// `KEY=VALUE` lines; blank lines and `#` comments are skipped, `export ` is allowed, one pair
/// of surrounding quotes is removed.
pub fn parse_env(text: &str) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line);
        let (key, value) = line
            .split_once('=')
            .ok_or(format!("line {}: expected KEY=VALUE", n + 1))?;
        let value = value.trim();
        let unquoted = ['"', '\'']
            .iter()
            .find_map(|q| value.strip_prefix(*q).and_then(|v| v.strip_suffix(*q)))
            .unwrap_or(value);
        out.push((key.trim().to_string(), unquoted.to_string()));
    }
    Ok(out)
}

fn read_env(path: &str) -> CoreResult<Vec<(String, String)>> {
    let text = if path == "-" {
        std::io::read_to_string(std::io::stdin())
    } else {
        std::fs::read_to_string(path)
    }
    .map_err(|e| CoreError::invalid(format!("cannot read {path}: {e}")))?;
    parse_env(&text).map_err(|e| CoreError::invalid(format!("{path}: {e}")))
}

/// Variables of one kind: from the file when given, else the stored ones (values kept).
pub fn env_inputs(
    current: &[EnvVarView],
    secret: bool,
    file: Option<&str>,
) -> CoreResult<Vec<EnvVarInput>> {
    Ok(match file {
        Some(path) => read_env(path)?
            .into_iter()
            .map(|(key, value)| EnvVarInput {
                key,
                value: Some(value),
                secret,
            })
            .collect(),
        None => current
            .iter()
            .filter(|v| v.secret == secret)
            .map(|v| EnvVarInput {
                key: v.key.clone(),
                value: None,
                secret,
            })
            .collect(),
    })
}

pub async fn run(core: &Core, op: BuildOp, as_json: bool) -> CoreResult<()> {
    match op {
        BuildOp::Set {
            domain,
            command,
            publish_dir,
            env_file,
            secret_env_file,
        } => {
            let id = domains::resolve(core, &domain).await?;
            let current = git::show(core, id)
                .await?
                .ok_or_else(|| CoreError::not_found("git repository"))?
                .build;
            let mut env = env_inputs(&current.env, false, env_file.as_deref())?;
            env.extend(env_inputs(&current.env, true, secret_env_file.as_deref())?);
            let input = SetBuild {
                domain_id: id,
                command: command.or(current.command),
                publish_dir: publish_dir.unwrap_or(current.publish_dir),
                env,
            };
            let build = git::set_build(core, &Actor::Cli, input).await?;
            show(as_json, &build, build_fields);
        }
        BuildOp::Detect(key) => {
            let id = domains::resolve(core, &key).await?;
            show(as_json, &git::detect(core, id).await?, |d| {
                let s = &d.suggestion;
                let mut out = fields(&[
                    ("framework", s.label.clone()),
                    (
                        "command",
                        s.build_command.clone().unwrap_or_else(|| "-".into()),
                    ),
                    ("publish", s.publish_dir.clone()),
                ]);
                for note in &s.notes {
                    out.push_str(&format!("note: {}\n", note.text));
                }
                out
            });
        }
    }
    Ok(())
}

/// `build`, `publish` and `env` lines for `git show` and `git build`.
pub fn build_fields(b: &BuildView) -> String {
    let env = b
        .env
        .iter()
        .map(|v| match &v.value {
            Some(value) => format!("{}={value}", v.key),
            None => format!("{}=(secret)", v.key),
        })
        .collect::<Vec<_>>()
        .join(" ");
    fields(&[
        ("build", b.command.clone().unwrap_or_else(|| "-".into())),
        ("publish", b.publish_dir.clone()),
        ("env", if env.is_empty() { "-".into() } else { env }),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_files() {
        let text = "# comment\n\nA=1\nexport B = \"two words\"\nC='x=y'\nD=\n";
        assert_eq!(
            parse_env(text).unwrap(),
            vec![
                ("A".into(), "1".into()),
                ("B".into(), "two words".into()),
                ("C".into(), "x=y".into()),
                ("D".into(), String::new()),
            ]
        );
        assert!(parse_env("JUSTAKEY").is_err());
    }
}
