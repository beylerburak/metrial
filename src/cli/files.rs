//! `metrial files <verb> <subscription> ...`: the file manager on the shell.

use std::os::fd::{AsFd, OwnedFd};

use chrono::DateTime;
use serde::Serialize;
use serde_json::json;

use super::args::Args;
use super::output::{Table, fields, json};
use crate::core::{
    Actor, Core, CoreError, CoreResult,
    files::{self, Entry, EntryKind},
    subscriptions,
};

#[derive(Debug, PartialEq)]
pub enum FilesOp {
    Ls(String, String),
    Cat(String, String),
    Put {
        subscription: String,
        local: String,
        path: String,
    },
    Get {
        subscription: String,
        path: String,
        local: Option<String>,
    },
    Rm(String, Vec<String>),
    Mv(String, String, String),
    Cp(String, String, String),
    Mkdir(String, String),
    Chmod {
        subscription: String,
        mode: u32,
        path: String,
    },
    Zip {
        subscription: String,
        archive: String,
        paths: Vec<String>,
    },
    Unzip {
        subscription: String,
        archive: String,
        destination: Option<String>,
    },
    Du(String),
}

fn rest(a: &mut Args, what: &str) -> Result<Vec<String>, String> {
    let mut all = vec![a.required(what)?];
    while let Some(p) = a.next() {
        all.push(p);
    }
    Ok(all)
}

pub fn parse(verb: &str, a: &mut Args) -> Result<FilesOp, String> {
    let sub = a.required("subscription")?;
    Ok(match verb {
        "ls" => FilesOp::Ls(sub, a.next().unwrap_or_default()),
        "cat" => FilesOp::Cat(sub, a.required("path")?),
        "put" => FilesOp::Put {
            subscription: sub,
            local: a.required("local file")?,
            path: a.required("path")?,
        },
        "get" => FilesOp::Get {
            subscription: sub,
            path: a.required("path")?,
            local: a.next(),
        },
        "rm" => {
            let paths = rest(a, "path")?;
            if !a.switch("yes")? {
                return Err("files rm is destructive; add --yes to confirm".into());
            }
            FilesOp::Rm(sub, paths)
        }
        "mv" => FilesOp::Mv(sub, a.required("from")?, a.required("to")?),
        "cp" => FilesOp::Cp(sub, a.required("from")?, a.required("to")?),
        "mkdir" => FilesOp::Mkdir(sub, a.required("path")?),
        "chmod" => FilesOp::Chmod {
            subscription: sub,
            mode: files::parse_mode(&a.required("mode")?).map_err(|e| e.to_string())?,
            path: a.required("path")?,
        },
        "zip" => FilesOp::Zip {
            subscription: sub,
            archive: a.required("archive.zip")?,
            paths: rest(a, "path")?,
        },
        "unzip" => FilesOp::Unzip {
            subscription: sub,
            archive: a.required("archive")?,
            destination: a.next(),
        },
        "du" => FilesOp::Du(sub),
        _ => return Err(format!("unknown command 'files {verb}'")),
    })
}

fn show<T: Serialize>(as_json: bool, value: &T, human: impl FnOnce(&T) -> String) {
    print!("{}", if as_json { json(value) } else { human(value) });
}

pub async fn run(core: &Core, op: FilesOp, as_json: bool) -> CoreResult<bool> {
    let actor = &Actor::Cli;
    let id = |key: &str| {
        let key = key.to_string();
        async move { subscriptions::resolve(core, &key).await }
    };
    match op {
        FilesOp::Ls(sub, path) => {
            let listing = files::list(core, id(&sub).await?, &path).await?;
            show(as_json, &listing, |l| entry_table(&l.entries));
        }
        FilesOp::Cat(sub, path) => {
            let file = files::read_text(core, id(&sub).await?, &path).await?;
            show(as_json, &file, |f| f.text.clone());
        }
        FilesOp::Put {
            subscription,
            local,
            path,
        } => {
            let sid = id(&subscription).await?;
            let source: OwnedFd = if local == "-" {
                std::io::stdin()
                    .as_fd()
                    .try_clone_to_owned()
                    .map_err(|e| CoreError::invalid(format!("stdin: {e}")))?
            } else {
                std::fs::File::open(&local)
                    .map_err(|e| CoreError::invalid(format!("{local}: {e}")))?
                    .into()
            };
            let entry = files::upload_stream(core, actor, sid, &path, source).await?;
            show(as_json, &entry, |e| {
                format!("uploaded {path} ({})\n", size(e.size))
            });
        }
        FilesOp::Get {
            subscription,
            path,
            local,
        } => {
            let sid = id(&subscription).await?;
            let entry = files::stat(core, sid, &path).await?;
            let folder = matches!(entry.kind, EntryKind::Directory);
            let local = local.unwrap_or_else(|| {
                let name = entry.name.clone();
                if folder { format!("{name}.zip") } else { name }
            });
            let out: OwnedFd = if local == "-" {
                std::io::stdout()
                    .as_fd()
                    .try_clone_to_owned()
                    .map_err(|e| CoreError::Internal(e.to_string()))?
            } else {
                std::fs::File::create(&local)
                    .map_err(|e| CoreError::invalid(format!("{local}: {e}")))?
                    .into()
            };
            if folder {
                files::zip_to(core, sid, vec![path.clone()], out).await?;
            } else {
                let d = files::open_download(core, sid, &path).await?;
                let mut out = std::fs::File::from(out);
                let mut file = d.file;
                tokio::task::spawn_blocking(move || std::io::copy(&mut file, &mut out))
                    .await
                    .map_err(|e| CoreError::Internal(e.to_string()))?
                    .map_err(|e| CoreError::Internal(format!("download failed: {e}")))?;
            }
            if local != "-" {
                show(as_json, &json!({ "path": path, "saved": local }), |_| {
                    format!("saved {local}\n")
                });
            }
        }
        FilesOp::Rm(sub, paths) => {
            let done = files::delete(core, actor, id(&sub).await?, &paths).await?;
            show(as_json, &done, |d| {
                d.deleted.iter().map(|p| format!("deleted {p}\n")).collect()
            });
        }
        FilesOp::Mv(sub, from, to) => {
            let entry = files::rename(core, actor, id(&sub).await?, &from, &to).await?;
            show(as_json, &entry, |_| format!("moved {from} -> {to}\n"));
        }
        FilesOp::Cp(sub, from, to) => {
            let u = files::copy(core, actor, id(&sub).await?, &from, &to).await?;
            show(as_json, &u, |u| {
                format!(
                    "copied {from} -> {to} ({}, {} entries)\n",
                    size(u.bytes),
                    u.entries
                )
            });
        }
        FilesOp::Mkdir(sub, path) => {
            let entry = files::create_dir(core, actor, id(&sub).await?, &path).await?;
            show(as_json, &entry, |_| format!("created {path}/\n"));
        }
        FilesOp::Chmod {
            subscription,
            mode,
            path,
        } => {
            let entry = files::chmod(core, actor, id(&subscription).await?, &path, mode).await?;
            show(as_json, &entry, |e| format!("{} {path}\n", mode_string(e)));
        }
        FilesOp::Zip {
            subscription,
            archive,
            paths,
        } => {
            let u = files::zip(core, actor, id(&subscription).await?, &paths, &archive).await?;
            show(as_json, &u, |u| {
                format!(
                    "created {archive} ({} packed, {} entries)\n",
                    size(u.bytes),
                    u.entries
                )
            });
        }
        FilesOp::Unzip {
            subscription,
            archive,
            destination,
        } => {
            let sid = id(&subscription).await?;
            let done = files::extract(core, actor, sid, &archive, destination.as_deref()).await?;
            show(as_json, &done, |d| {
                format!(
                    "extracted into {} ({}, {} entries)\n",
                    d.destination,
                    size(d.bytes),
                    d.entries
                )
            });
        }
        FilesOp::Du(sub) => {
            let u = files::usage(core, id(&sub).await?).await?;
            show(as_json, &u, |u| {
                fields(&[
                    ("used", size(u.bytes)),
                    ("entries", u.entries.to_string()),
                    (
                        "quota",
                        u.quota_bytes
                            .map(size)
                            .unwrap_or_else(|| "unlimited".into()),
                    ),
                    ("upload limit", size(u.upload_limit_bytes)),
                ])
            });
        }
    }
    Ok(true)
}

fn entry_table(entries: &[Entry]) -> String {
    let mut t = Table::new(&["MODE", "SIZE", "MODIFIED", "NAME"]);
    for e in entries {
        let name = match (&e.kind, &e.symlink_target) {
            (EntryKind::Directory, _) => format!("{}/", e.name),
            (EntryKind::Symlink, Some(target)) => format!("{} -> {target}", e.name),
            _ => e.name.clone(),
        };
        let modified = e
            .modified_unix
            .and_then(|s| DateTime::from_timestamp(s as i64, 0))
            .map(|t| t.format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_else(|| "-".into());
        let size = match e.kind {
            EntryKind::Directory => "-".into(),
            _ => size(e.size),
        };
        t.row(vec![mode_string(e), size, modified, name]);
    }
    t.render()
}

/// `drwxr-xr-x`
fn mode_string(e: &Entry) -> String {
    let kind = match e.kind {
        EntryKind::Directory => 'd',
        EntryKind::Symlink => 'l',
        EntryKind::File => '-',
        EntryKind::Other => '?',
    };
    let bits: String = (0..9)
        .map(|i| {
            if e.mode & (0o400 >> i) == 0 {
                '-'
            } else {
                ['r', 'w', 'x'][i % 3]
            }
        })
        .collect();
    format!("{kind}{bits}")
}

/// `1.5 MB` (binary multiples, one decimal).
pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(kind: EntryKind, mode: u32) -> Entry {
        Entry {
            name: "x".into(),
            kind,
            size: 0,
            modified_unix: None,
            mode,
            symlink_target: None,
        }
    }

    #[test]
    fn formats_modes_and_sizes() {
        assert_eq!(
            mode_string(&entry(EntryKind::Directory, 0o755)),
            "drwxr-xr-x"
        );
        assert_eq!(mode_string(&entry(EntryKind::File, 0o640)), "-rw-r-----");
        assert_eq!(size(512), "512 B");
        assert_eq!(size(1536), "1.5 KB");
        assert_eq!(size(5 * 1024 * 1024), "5.0 MB");
    }
}
