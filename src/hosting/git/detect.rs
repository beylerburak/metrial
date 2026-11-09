//! Suggests a build command and publish directory from what the repository contains
//! (`package.json` scripts and dependencies, framework configs, `composer.json`).
//!
//! Files are read with `git show HEAD:<file>` as the site user, from the working copy when the
//! site was deployed before, otherwise from a shallow, checkout-free clone that is removed
//! again. Nothing is executed from the repository.

use std::{borrow::Cow, io, time::Duration};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    GitSpec,
    paths::{Paths, remove_tree, sandbox},
    process::{Sandbox, run},
};
use crate::hosting::HostingConfig;

const TIMEOUT: Duration = Duration::from_secs(90);
/// Largest file read for detection.
const MAX_FILE: usize = 256 * 1024;

/// What was found and what the build form should be prefilled with.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Suggestion {
    /// `vite`, `next`, `astro`, `nuxt`, `gatsby`, `cra`, `sveltekit`, `eleventy`, `hugo`,
    /// `laravel`, `composer`, `node`, `static`.
    pub framework: String,
    /// Human name, e.g. `Vite`.
    pub label: String,
    pub build_command: Option<String>,
    pub publish_dir: String,
    /// Things to know (needs the node runtime, docroot hints, ...).
    pub notes: Vec<Note>,
}

/// A hint with a stable `code` (the UI translates it) and its English text.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Note {
    pub code: Cow<'static, str>,
    pub text: Cow<'static, str>,
}

fn note(code: &'static str) -> Note {
    let text = match code {
        "next_server" => {
            "Only a static export (output: 'export' in next.config) can be published as files; a Next.js server needs the node runtime."
        }
        "nuxt_server" => {
            "Static hosting needs `nuxt generate`; a Nuxt server needs the node runtime."
        }
        "sveltekit_adapter" => "Files can only be published with @sveltejs/adapter-static.",
        "node_publish_dir" => {
            "Check the publish directory: it is where the build script writes its output."
        }
        "missing_build_script" => "package.json has no \"build\" script yet.",
        "missing_generate_script" => "package.json has no \"generate\" script yet.",
        "docroot_public" => "Point the domain's document root at httpdocs/public.",
        "needs_composer" => "Needs composer on the server.",
        "needs_hugo" => "Needs hugo on the server.",
        _ => "",
    };
    Note {
        code: Cow::Borrowed(code),
        text: Cow::Borrowed(text),
    }
}

/// The parts of a repository detection looks at.
#[derive(Debug, Default)]
pub struct Probe {
    /// Top-level entry names.
    pub names: Vec<String>,
    pub package_json: Option<String>,
    pub composer_json: Option<String>,
    /// Content of `next.config.{js,mjs,ts}`, if any.
    pub next_config: Option<String>,
}

impl Probe {
    fn has(&self, name: &str) -> bool {
        self.names.iter().any(|n| n == name)
    }

    fn has_prefix(&self, prefix: &str) -> bool {
        self.names.iter().any(|n| n.starts_with(prefix))
    }
}

/// `install && build` for the lockfile's package manager.
fn node_command(p: &Probe, script: &str) -> String {
    if p.has("pnpm-lock.yaml") {
        format!("pnpm install --frozen-lockfile && pnpm run {script}")
    } else if p.has("yarn.lock") {
        format!("yarn install --frozen-lockfile && yarn run {script}")
    } else if p.has("bun.lockb") || p.has("bun.lock") {
        format!("bun install --frozen-lockfile && bun run {script}")
    } else if p.has("package-lock.json") || p.has("npm-shrinkwrap.json") {
        format!("npm ci && npm run {script}")
    } else {
        format!("npm install && npm run {script}")
    }
}

fn suggestion(framework: &str, label: &str, command: Option<String>, dir: &str) -> Suggestion {
    Suggestion {
        framework: framework.into(),
        label: label.into(),
        build_command: command,
        publish_dir: dir.into(),
        notes: Vec::new(),
    }
}

/// Pure detection over a [`Probe`].
pub fn suggest(p: &Probe) -> Suggestion {
    if let Some(pkg) = p.package_json.as_deref()
        && let Some(s) = suggest_node(p, pkg)
    {
        return s;
    }
    if let Some(composer) = p.composer_json.as_deref() {
        let laravel = p.has("artisan") || composer.contains("\"laravel/framework\"");
        let cmd = Some("composer install --no-dev --optimize-autoloader --no-interaction".into());
        let mut s = if laravel {
            suggestion("laravel", "Laravel", cmd, ".")
        } else {
            suggestion("composer", "PHP (Composer)", cmd, ".")
        };
        if laravel || p.has("public") {
            s.notes.push(note("docroot_public"));
        }
        s.notes.push(note("needs_composer"));
        return s;
    }
    if p.has("hugo.toml") || p.has("hugo.yaml") || (p.has("config.toml") && p.has("content")) {
        let mut s = suggestion("hugo", "Hugo", Some("hugo --minify".into()), "public");
        s.notes.push(note("needs_hugo"));
        return s;
    }
    suggestion("static", "Static files", None, ".")
}

fn suggest_node(p: &Probe, pkg: &str) -> Option<Suggestion> {
    let json: Value = serde_json::from_str(pkg).ok()?;
    let dep = |name: &str| {
        ["dependencies", "devDependencies"]
            .iter()
            .any(|section| json[section].get(name).is_some())
    };
    let script = |name: &str| json["scripts"][name].as_str().map(str::to_string);
    let build = script("build");
    let has_build = build.is_some();
    let cmd = |name: &str| Some(node_command(p, name));

    let mut s = if dep("next") {
        let exported = build.as_deref().is_some_and(|b| b.contains("next export"))
            || p.next_config.as_deref().is_some_and(next_static_export);
        let mut s = suggestion("next", "Next.js", cmd("build"), "out");
        if !exported {
            s.notes.push(note("next_server"));
        }
        s
    } else if dep("nuxt") {
        let generate = script("generate").is_some();
        let mut s = suggestion(
            "nuxt",
            "Nuxt",
            cmd(if generate { "generate" } else { "build" }),
            ".output/public",
        );
        if !generate {
            s.notes.push(note("nuxt_server"));
        }
        s
    } else if dep("astro") {
        suggestion("astro", "Astro", cmd("build"), "dist")
    } else if dep("@sveltejs/kit") {
        let mut s = suggestion("sveltekit", "SvelteKit", cmd("build"), "build");
        if !dep("@sveltejs/adapter-static") {
            s.notes.push(note("sveltekit_adapter"));
        }
        s
    } else if dep("gatsby") {
        suggestion("gatsby", "Gatsby", cmd("build"), "public")
    } else if dep("react-scripts") {
        suggestion("cra", "Create React App", cmd("build"), "build")
    } else if dep("@11ty/eleventy") {
        let command = if has_build {
            cmd("build")
        } else {
            Some(node_command(p, "build").replace(" run build", " exec eleventy"))
        };
        suggestion("eleventy", "Eleventy", command, "_site")
    } else if dep("vite") || p.has_prefix("vite.config.") {
        suggestion("vite", "Vite", cmd("build"), "dist")
    } else if has_build {
        let mut s = suggestion("node", "Node.js", cmd("build"), "dist");
        s.notes.push(note("node_publish_dir"));
        s
    } else {
        return None;
    };
    if s.build_command.is_some() && !has_build && s.framework != "eleventy" {
        let name = if s.framework == "nuxt" && script("generate").is_some() {
            "generate"
        } else {
            "build"
        };
        if script(name).is_none() {
            s.notes.push(note(if name == "generate" {
                "missing_generate_script"
            } else {
                "missing_build_script"
            }));
        }
    }
    Some(s)
}

/// `output: 'export'` (or `"export"`) in a Next.js config.
fn next_static_export(config: &str) -> bool {
    let compact: String = config.chars().filter(|c| !c.is_whitespace()).collect();
    compact.contains("output:'export'")
        || compact.contains("output:\"export\"")
        || compact.contains("output:`export`")
}

/// Where the files for detection came from.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// The working copy of the last deployment.
    WorkingCopy,
    /// A temporary shallow clone of the branch.
    Remote,
}

/// Reads the repository and suggests build settings. Blocking.
pub fn detect(cfg: &HostingConfig, spec: &GitSpec) -> io::Result<(Source, Suggestion)> {
    spec.validate(cfg)?;
    let paths = Paths::of(cfg, &spec.domain, &spec.key)?;
    super::keys::ensure_key(cfg, &spec.domain, &spec.sys_user, &spec.key)?;
    let sb = sandbox(cfg, &spec.sys_user, &paths);
    let site = paths.site(&spec.site);
    if site.repo.join(".git").is_dir() {
        let repo = site.repo.to_string_lossy().into_owned();
        return Ok((
            Source::WorkingCopy,
            suggest(&probe(&sb, &repo, &spec.subdir)?),
        ));
    }
    let tmp = paths.base.join(".metrial-detect");
    let _ = remove_tree(&sb, &tmp);
    let dir = tmp.to_string_lossy().into_owned();
    let out = run(
        &sb,
        "git",
        &[
            "clone",
            "--quiet",
            "--depth",
            "1",
            "--no-checkout",
            "--single-branch",
            "--branch",
            &spec.branch,
            "--",
            &spec.url,
            &dir,
        ],
        TIMEOUT,
    );
    let result = if out.success {
        probe(&sb, &dir, &spec.subdir).map(|p| (Source::Remote, suggest(&p)))
    } else {
        // git's first `fatal:` line names the cause; the generic advice follows it.
        let text = out.text.trim();
        let reason = text
            .lines()
            .find(|l| l.starts_with("fatal:"))
            .or_else(|| text.lines().last())
            .unwrap_or("");
        let tail: String = reason
            .trim_start_matches("fatal: ")
            .chars()
            .take(300)
            .collect();
        Err(io::Error::other(format!(
            "cannot read the repository: {tail}"
        )))
    };
    let _ = remove_tree(&sb, &tmp);
    result
}

/// Reads the files of `subdir` (validated; `""` = the root) at `HEAD`.
fn probe(sb: &Sandbox, repo: &str, subdir: &str) -> io::Result<Probe> {
    let (tree, prefix) = if subdir.is_empty() {
        ("HEAD".to_string(), String::new())
    } else {
        (format!("HEAD:{subdir}"), format!("{subdir}/"))
    };
    let ls = run(
        sb,
        "git",
        &["-C", repo, "ls-tree", "--name-only", &tree],
        TIMEOUT,
    );
    if !ls.success {
        return Err(io::Error::other(if subdir.is_empty() {
            "cannot list the repository".to_string()
        } else {
            format!("the repository has no folder {subdir}")
        }));
    }
    let names: Vec<String> = ls.text.lines().map(str::to_string).collect();
    let show = |name: &str| -> Option<String> {
        if !names.iter().any(|n| n == name) {
            return None;
        }
        let out = run(
            sb,
            "git",
            &["-C", repo, "show", &format!("HEAD:{prefix}{name}")],
            TIMEOUT,
        );
        (out.success && out.text.len() <= MAX_FILE).then_some(out.text)
    };
    let next_config = ["next.config.js", "next.config.mjs", "next.config.ts"]
        .iter()
        .find_map(|n| show(n));
    Ok(Probe {
        package_json: show("package.json"),
        composer_json: show("composer.json"),
        next_config,
        names,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probe(names: &[&str], pkg: Option<&str>) -> Probe {
        Probe {
            names: names.iter().map(|s| s.to_string()).collect(),
            package_json: pkg.map(str::to_string),
            ..Probe::default()
        }
    }

    #[test]
    fn vite_with_npm_lockfile() {
        let s = suggest(&probe(
            &["package.json", "package-lock.json", "vite.config.ts"],
            Some(r#"{"scripts":{"build":"vite build"},"devDependencies":{"vite":"^7"}}"#),
        ));
        assert_eq!(s.framework, "vite");
        assert_eq!(s.build_command.as_deref(), Some("npm ci && npm run build"));
        assert_eq!(s.publish_dir, "dist");
        assert!(s.notes.is_empty(), "{:?}", s.notes);
    }

    #[test]
    fn package_managers() {
        let pkg = Some(r#"{"scripts":{"build":"astro build"},"dependencies":{"astro":"5"}}"#);
        let s = suggest(&probe(&["pnpm-lock.yaml"], pkg));
        assert_eq!(
            s.build_command.as_deref(),
            Some("pnpm install --frozen-lockfile && pnpm run build")
        );
        assert_eq!(
            (s.framework.as_str(), s.publish_dir.as_str()),
            ("astro", "dist")
        );
        let s = suggest(&probe(&["yarn.lock"], pkg));
        assert!(s.build_command.unwrap().starts_with("yarn install"));
        let s = suggest(&probe(&[], pkg));
        assert!(s.build_command.unwrap().starts_with("npm install &&"));
    }

    #[test]
    fn next_static_export_or_not() {
        let pkg = Some(r#"{"scripts":{"build":"next build"},"dependencies":{"next":"15"}}"#);
        let mut p = probe(&["package-lock.json", "next.config.mjs"], pkg);
        p.next_config = Some("export default {\n  output: 'export',\n}".into());
        let s = suggest(&p);
        assert_eq!(
            (s.framework.as_str(), s.publish_dir.as_str()),
            ("next", "out")
        );
        assert!(s.notes.is_empty());
        p.next_config = Some("export default {}".into());
        assert!(!suggest(&p).notes.is_empty());
        let legacy = probe(
            &[],
            Some(
                r#"{"scripts":{"build":"next build && next export"},"dependencies":{"next":"13"}}"#,
            ),
        );
        assert!(suggest(&legacy).notes.is_empty());
    }

    #[test]
    fn other_frameworks() {
        let cases = [
            (
                r#"{"dependencies":{"react-scripts":"5"},"scripts":{"build":"x"}}"#,
                "cra",
                "build",
            ),
            (
                r#"{"dependencies":{"gatsby":"5"},"scripts":{"build":"x"}}"#,
                "gatsby",
                "public",
            ),
            (
                r#"{"dependencies":{"nuxt":"3"},"scripts":{"generate":"nuxt generate"}}"#,
                "nuxt",
                ".output/public",
            ),
            (
                r#"{"devDependencies":{"@sveltejs/kit":"2","@sveltejs/adapter-static":"3"},"scripts":{"build":"x"}}"#,
                "sveltekit",
                "build",
            ),
            (
                r#"{"devDependencies":{"@11ty/eleventy":"3"}}"#,
                "eleventy",
                "_site",
            ),
            (r#"{"scripts":{"build":"tsc"}}"#, "node", "dist"),
        ];
        for (pkg, framework, dir) in cases {
            let s = suggest(&probe(&[], Some(pkg)));
            assert_eq!(
                (s.framework.as_str(), s.publish_dir.as_str()),
                (framework, dir),
                "{pkg}"
            );
            assert!(s.build_command.is_some());
        }
        let nuxt = suggest(&probe(
            &[],
            Some(r#"{"dependencies":{"nuxt":"3"},"scripts":{"generate":"g"}}"#),
        ));
        assert!(nuxt.build_command.unwrap().ends_with("run generate"));
        let eleventy = suggest(&probe(
            &[],
            Some(r#"{"devDependencies":{"@11ty/eleventy":"3"}}"#),
        ));
        assert_eq!(
            eleventy.build_command.as_deref(),
            Some("npm install && npm exec eleventy")
        );
    }

    #[test]
    fn package_json_without_build_is_not_a_build() {
        let s = suggest(&probe(&["index.html"], Some(r#"{"name":"x"}"#)));
        assert_eq!(s.framework, "static");
        assert_eq!(s.build_command, None);
        assert_eq!(s.publish_dir, ".");
        let s = suggest(&probe(&["index.html"], Some("not json")));
        assert_eq!(s.framework, "static");
    }

    #[test]
    fn composer_and_laravel() {
        let mut p = probe(&["composer.json", "artisan", "public"], None);
        p.composer_json = Some(r#"{"require":{"laravel/framework":"^12"}}"#.into());
        let s = suggest(&p);
        assert_eq!(s.framework, "laravel");
        assert!(
            s.build_command
                .unwrap()
                .starts_with("composer install --no-dev")
        );
        assert_eq!(s.publish_dir, ".");
        assert!(s.notes.iter().any(|n| n.code == "docroot_public"));
        let mut p = probe(&["composer.json", "index.php"], None);
        p.composer_json = Some("{}".into());
        assert_eq!(suggest(&p).framework, "composer");
    }

    #[test]
    fn hugo_and_static() {
        let s = suggest(&probe(&["hugo.toml", "content"], None));
        assert_eq!(
            (s.framework.as_str(), s.publish_dir.as_str()),
            ("hugo", "public")
        );
        let s = suggest(&probe(&["index.html", "style.css"], None));
        assert_eq!(s, suggestion("static", "Static files", None, "."));
    }
}
