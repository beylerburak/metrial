//! `metrial __panel-vhost write ...`: database-free, run as root by `install.sh` to render the
//! panel's server blocks with the same code the helper uses (`hosting::panel`). It keeps the
//! panel's certificate while it still exists for the host and never reloads nginx (the installer
//! tests and reloads after writing everything).
//!
//! ```text
//! metrial __panel-vhost write --host NAME [--aliases "a b"] --port 8080 --http3 0|1 --ipv6 0|1
//!                             [--tls-dir /var/lib/metrial/tls] [--dry-run]
//! ```
//!
//! Prints `PANEL_HOST=<name>` and `PANEL_TLS=<none|certbot|store>`.

use std::path::PathBuf;

use super::args::Args;
use crate::hosting::panel::{self, PanelHost, PanelPaths};

fn flag01(a: &mut Args, name: &str) -> Result<bool, String> {
    match a.required_value(name)?.as_str() {
        "1" => Ok(true),
        "0" => Ok(false),
        _ => Err(format!("--{name} must be 0 or 1")),
    }
}

pub fn run(raw: &[String]) -> Result<(), String> {
    let mut a = Args::parse(raw)?;
    let verb = a.required("write")?;
    if verb != "write" {
        return Err(format!("unknown verb {verb}"));
    }
    let host = a.required_value("host")?.to_lowercase();
    let aliases: Vec<String> = a
        .value("aliases")?
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_lowercase)
        .filter(|x| *x != host)
        .collect();
    let port: u16 = a.number("port")?.ok_or("missing --port")?;
    let http3 = flag01(&mut a, "http3")?;
    let ipv6 = flag01(&mut a, "ipv6")?;
    let tls_dir = PathBuf::from(
        a.value("tls-dir")?
            .unwrap_or_else(|| "/var/lib/metrial/tls".into()),
    );
    let dry_run = a.switch("dry-run")?;
    a.finish()?;
    let paths = PanelPaths::system(&tls_dir);
    let current = panel::load(&paths).map_err(|e| e.to_string())?;
    let next = PanelHost {
        tls: panel::installer_tls(&paths, &host, current.as_ref()),
        host,
        aliases,
        http3,
        ipv6,
        port,
    };
    next.validate().map_err(|e| e.to_string())?;
    if dry_run {
        println!(
            "# would write {} and {}",
            paths.vhost.display(),
            paths.state.display()
        );
    } else {
        panel::apply(&paths, &next).map_err(|e| e.to_string())?;
    }
    println!("PANEL_HOST={}", next.host);
    println!("PANEL_TLS={}", next.tls.kind());
    Ok(())
}
