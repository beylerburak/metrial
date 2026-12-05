use std::path::Path;
use std::process::Command;

fn main() {
    let _ = std::fs::create_dir_all("web/dist");
    println!("cargo:rerun-if-changed=web/dist");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=METRIAL_BUILD_COMMIT");

    let commit = git_commit()
        .or_else(|| std::env::var("METRIAL_BUILD_COMMIT").ok())
        .filter(|s| !s.trim().is_empty() && !s.contains(['\n', '\r']))
        .unwrap_or_else(|| "unknown".into());
    let date = output("date", &["-u", "+%F"]).unwrap_or_else(|| "unknown".into());
    println!("cargo:rustc-env=METRIAL_BUILD_COMMIT={commit}");
    println!("cargo:rustc-env=METRIAL_BUILD_DATE={date}");
}

fn git_commit() -> Option<String> {
    // A tarball built inside an unrelated Git checkout must not inherit its commit.
    if !Path::new(".git").exists() {
        return None;
    }
    if Path::new(".git").is_file() {
        println!("cargo:rerun-if-changed=.git");
    }
    for name in ["HEAD", "index", "packed-refs"] {
        if let Some(path) = output("git", &["rev-parse", "--git-path", name])
            && (name == "HEAD" || Path::new(&path).exists())
        {
            println!("cargo:rerun-if-changed={path}");
        }
    }
    if let Some(reference) = output("git", &["symbolic-ref", "-q", "HEAD"])
        && let Some(path) = output("git", &["rev-parse", "--git-path", &reference])
    {
        println!("cargo:rerun-if-changed={path}");
    }
    if let Some(paths) = output(
        "git",
        &[
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ],
    ) {
        for path in paths.split_terminator('\0') {
            if !path.contains(['\n', '\r']) {
                println!("cargo:rerun-if-changed={path}");
            }
        }
    }
    let mut sha = output("git", &["rev-parse", "--short", "HEAD"])?;
    if output("git", &["--no-optional-locks", "status", "--porcelain"])
        .is_some_and(|s| !s.is_empty())
    {
        sha.push_str("-dirty");
    }
    Some(sha)
}

fn output(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    out.status.success().then(|| {
        String::from_utf8_lossy(&out.stdout)
            .trim_end_matches(['\n', '\r'])
            .to_string()
    })
}
