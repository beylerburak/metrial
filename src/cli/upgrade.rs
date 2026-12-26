//! Upgrades of the installed panel and helper (root), and `--check` for new releases.

use super::{
    args::Args,
    output::json,
    parse::{Command, Op},
};
use crate::core::{
    server::upgrade::{self, Request},
    updates::manifest::Version,
};

pub(super) fn parse(raw: &[String]) -> Result<Command, String> {
    let mut args = Args::parse(raw)?;
    let as_json = args.switch("json")?;
    if args.switch("check")? {
        args.finish()?;
        return Ok(Command::Run {
            op: Op::UpdateCheck,
            json: as_json,
        });
    }
    if let Some(value) = args.value("auto-check")? {
        args.finish()?;
        let enabled = match value.as_str() {
            "on" => true,
            "off" => false,
            _ => return Err("--auto-check is on or off".into()),
        };
        return Ok(Command::Run {
            op: Op::UpdateAutoCheck(enabled),
            json: as_json,
        });
    }
    let backup_database = !args.switch("no-db-backup")?;
    let request = if args.switch("latest")? {
        Request::Latest
    } else if args.switch("rollback")? {
        if !backup_database {
            return Err("--rollback takes no database backup".into());
        }
        Request::Rollback
    } else {
        let sha256 = args.value("sha256")?;
        match (args.value("file")?, args.value("url")?) {
            (Some(file), None) => Request::File {
                path: file.into(),
                sha256,
            },
            (None, Some(url)) => Request::Url {
                url,
                sha256: sha256.ok_or("--url requires --sha256")?,
            },
            _ => {
                return Err(
                    "choose exactly one of --check, --latest, --file, --url or --rollback".into(),
                );
            }
        }
    };
    args.finish()?;
    Ok(Command::Upgrade {
        request,
        backup_database,
        json: as_json,
    })
}

/// `metrial __update-apply <version>`: what the panel's transient update unit runs.
pub async fn apply(args: &[String]) -> bool {
    let version = match args {
        [version] => version.parse::<Version>().ok(),
        _ => None,
    };
    let Some(version) = version else {
        eprintln!("usage: metrial __update-apply <version> (started by the panel's helper)");
        return false;
    };
    match upgrade::unattended(version).await {
        Ok(change) => {
            println!("{} → {}", change.from, change.to);
            true
        }
        Err(e) => {
            eprintln!("update: {e}");
            false
        }
    }
}

pub async fn run(request: Request, backup_database: bool, as_json: bool) -> bool {
    match upgrade::run(request, backup_database).await {
        Ok(change) => {
            if as_json {
                print!("{}", json(&change));
            } else {
                println!("{} → {}", change.from, change.to);
            }
            true
        }
        Err(e) => {
            if as_json {
                print!(
                    "{}",
                    json(&serde_json::json!({ "error": e.to_string(), "code": e.code().code }))
                );
            } else {
                eprintln!("error: {e}");
            }
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::parse::parse;
    use super::*;

    fn command(line: &str) -> Result<Command, String> {
        parse(
            &line
                .split_whitespace()
                .map(String::from)
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn parses_each_source_and_requires_a_url_checksum() {
        assert_eq!(
            command("upgrade --file ./metrial"),
            Ok(Command::Upgrade {
                request: Request::File {
                    path: "./metrial".into(),
                    sha256: None
                },
                backup_database: true,
                json: false,
            })
        );
        assert!(command("upgrade --url https://example.test/metrial --sha256 abc").is_ok());
        assert_eq!(
            command("upgrade --rollback"),
            Ok(Command::Upgrade {
                request: Request::Rollback,
                backup_database: true,
                json: false
            })
        );
        assert_eq!(
            command("upgrade --latest --no-db-backup --json"),
            Ok(Command::Upgrade {
                request: Request::Latest,
                backup_database: false,
                json: true
            })
        );
        assert_eq!(
            command("upgrade --auto-check off"),
            Ok(Command::Run {
                op: Op::UpdateAutoCheck(false),
                json: false
            })
        );
        assert_eq!(
            command("upgrade --check"),
            Ok(Command::Run {
                op: Op::UpdateCheck,
                json: false
            })
        );
        for invalid in [
            "upgrade",
            "upgrade --url https://example.test/metrial",
            "upgrade --file ./metrial --url https://example.test/metrial --sha256 abc",
            "upgrade --rollback --file ./metrial",
            "upgrade --rollback --sha256 abc",
            "upgrade --file ./metrial --file ./other",
            "upgrade --check --latest",
            "upgrade --auto-check maybe",
            "upgrade --auto-check on --latest",
            "upgrade --latest --rollback",
            "upgrade --latest --file ./metrial",
            "upgrade --latest --sha256 abc",
            "upgrade --rollback --no-db-backup",
        ] {
            assert!(command(invalid).is_err(), "{invalid}");
        }
    }
}
