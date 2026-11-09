//! File manager tools (`files_<verb>`, like `metrial files <verb>`). Paths are relative to the
//! subscription home (`httpdocs/index.html`); `""` is the home itself.

use serde::Deserialize;
use serde_json::{Value, json};

use super::{Key, Kind, Tool, confirm, out, parse, string, sub, subscription};
use crate::core::{Actor, Core, CoreResult, files};

fn path() -> Value {
    string("Path relative to the subscription home, e.g. httpdocs/index.html.")
}

fn paths() -> Value {
    json!({ "type": "array", "items": { "type": "string" }, "description": "Paths relative to the subscription home." })
}

pub fn tools() -> Vec<Tool> {
    use Kind::*;
    vec![
        Tool::new("files_ls", Read, "List a folder of a subscription home (folders first): name, kind, size, modified, mode.")
            .param("subscription", subscription())
            .optional("path", string("Folder relative to the home; default the home itself.")),
        Tool::new("files_cat", Read, "Read a UTF-8 text file (max 2 MiB).")
            .param("subscription", subscription())
            .param("path", path()),
        Tool::new("files_put", Write, "Create or replace a text file with the given content (atomic).")
            .param("subscription", subscription())
            .param("path", path())
            .param("content", string("The full new file content (UTF-8, max 2 MiB).")),
        Tool::new("files_rm", Destructive, "Delete files or folders (folders recursively).")
            .param("subscription", subscription())
            .param("paths", paths()),
        Tool::new("files_mv", Write, "Rename or move a file or folder; never replaces an existing destination.")
            .param("subscription", subscription())
            .param("from", path())
            .param("to", path()),
        Tool::new("files_cp", Write, "Copy a file or folder (recursively) to a new destination.")
            .param("subscription", subscription())
            .param("from", path())
            .param("to", path()),
        Tool::new("files_mkdir", Write, "Create a folder.")
            .param("subscription", subscription())
            .param("path", path()),
        Tool::new("files_chmod", Write, "Set the permission bits of a file or folder.")
            .param("subscription", subscription())
            .param("path", path())
            .param("mode", string("Octal mode 000-777, e.g. 644 or 755.")),
        Tool::new("files_zip", Write, "Pack files and folders into a new .zip archive in the home (entries keep their path from the home).")
            .param("subscription", subscription())
            .param("archive", string("New archive path ending in .zip."))
            .param("paths", paths()),
        Tool::new("files_unzip", Write, "Extract a .zip, .tar.gz or .tgz into a new folder (default: next to the archive, named like it).")
            .param("subscription", subscription())
            .param("archive", path())
            .optional("destination", string("New folder to extract into.")),
        Tool::new("files_du", Read, "Disk usage of the subscription home against the plan quota.")
            .param("subscription", subscription()),
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LsArgs {
    subscription: Key,
    #[serde(default)]
    path: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PathArgs {
    subscription: Key,
    path: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PutArgs {
    subscription: Key,
    path: String,
    content: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RmArgs {
    subscription: Key,
    paths: Vec<String>,
    #[serde(default)]
    confirm: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FromToArgs {
    subscription: Key,
    from: String,
    to: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChmodArgs {
    subscription: Key,
    path: String,
    mode: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ZipArgs {
    subscription: Key,
    archive: String,
    paths: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UnzipArgs {
    subscription: Key,
    archive: String,
    destination: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SubOnly {
    subscription: Key,
}

/// `None` when `name` is not a files tool. Arguments are parsed before any DB access.
pub async fn dispatch(
    core: &Core,
    actor: &Actor,
    name: &str,
    args: Value,
) -> Option<CoreResult<Value>> {
    let run = async {
        match name {
            "files_ls" => {
                let a: LsArgs = parse(args)?;
                out(files::list(core, sub(core, &a.subscription).await?, &a.path).await?)
            }
            "files_cat" => {
                let a: PathArgs = parse(args)?;
                out(files::read_text(core, sub(core, &a.subscription).await?, &a.path).await?)
            }
            "files_put" => {
                let a: PutArgs = parse(args)?;
                let id = sub(core, &a.subscription).await?;
                out(files::write_text(core, actor, id, &a.path, a.content).await?)
            }
            "files_rm" => {
                let a: RmArgs = parse(args)?;
                confirm(a.confirm, name)?;
                let id = sub(core, &a.subscription).await?;
                out(files::delete(core, actor, id, &a.paths).await?)
            }
            "files_mv" => {
                let a: FromToArgs = parse(args)?;
                let id = sub(core, &a.subscription).await?;
                out(files::rename(core, actor, id, &a.from, &a.to).await?)
            }
            "files_cp" => {
                let a: FromToArgs = parse(args)?;
                let id = sub(core, &a.subscription).await?;
                out(files::copy(core, actor, id, &a.from, &a.to).await?)
            }
            "files_mkdir" => {
                let a: PathArgs = parse(args)?;
                let id = sub(core, &a.subscription).await?;
                out(files::create_dir(core, actor, id, &a.path).await?)
            }
            "files_chmod" => {
                let a: ChmodArgs = parse(args)?;
                let mode = files::parse_mode(&a.mode)?;
                let id = sub(core, &a.subscription).await?;
                out(files::chmod(core, actor, id, &a.path, mode).await?)
            }
            "files_zip" => {
                let a: ZipArgs = parse(args)?;
                let id = sub(core, &a.subscription).await?;
                out(files::zip(core, actor, id, &a.paths, &a.archive).await?)
            }
            "files_unzip" => {
                let a: UnzipArgs = parse(args)?;
                let id = sub(core, &a.subscription).await?;
                out(files::extract(core, actor, id, &a.archive, a.destination.as_deref()).await?)
            }
            "files_du" => {
                let a: SubOnly = parse(args)?;
                out(files::usage(core, sub(core, &a.subscription).await?).await?)
            }
            _ => unreachable!("checked by tools()"),
        }
    };
    if !tools().iter().any(|t| t.name == name) {
        return None;
    }
    Some(run.await)
}
