//! Root-only upgrades of the installed panel and helper.

use super::{args::Args, output::json, parse::Command};
use crate::core::server::upgrade::{self, Request};

pub(super) fn parse(raw: &[String]) -> Result<Command, String> {
    let mut args = Args::parse(raw)?;
    let as_json = args.switch("json")?;
    let request = if args.switch("rollback")? {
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
            _ => return Err("choose exactly one of --file, --url or --rollback".into()),
        }
    };
    args.finish()?;
    Ok(Command::Upgrade {
        request,
        json: as_json,
    })
}

pub async fn run(request: Request, as_json: bool) -> bool {
    match upgrade::run(request).await {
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
                json: false,
            })
        );
        assert!(command("upgrade --url https://example.test/metrial --sha256 abc").is_ok());
        assert_eq!(
            command("upgrade --rollback"),
            Ok(Command::Upgrade {
                request: Request::Rollback,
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
        ] {
            assert!(command(invalid).is_err(), "{invalid}");
        }
    }
}
