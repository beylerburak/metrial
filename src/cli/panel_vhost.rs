//! `metrial __panel-vhost write ...`: database-free, run as root by `install.sh` to render the
//! panel's server blocks with the same code the helper uses (`hosting::panel`). It keeps the
//! panel's certificate while it still exists for the host and never reloads nginx (the installer
//! tests and reloads after writing everything).
//!
//! ```text
//! metrial __panel-vhost write --host NAME [--aliases "a b"] --port 8080 --http3 0|1 --ipv6 0|1
//!                             [--db-ui-host NAME] [--tls-dir /var/lib/metrial/tls] [--dry-run]
//! ```
//!
//! `--db-ui-host NAME` serves phpMyAdmin and pgweb on that host only (an empty value puts them
//! back on the panel's origin; without the flag the saved choice is kept).
//!
//! Prints `PANEL_HOST=<name>`, `PANEL_TLS=<none|certbot|store>` and, with a database UI host,
//! `DB_UI_HOST=<name>` and `DB_UI_TLS=<none|certbot|store>`.

use std::path::PathBuf;

use super::args::Args;
use crate::hosting::panel::{self, DbUiHost, PanelHost, PanelPaths};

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
    let db_ui_host = a.value("db-ui-host")?.map(|h| h.trim().to_lowercase());
    let dry_run = a.switch("dry-run")?;
    a.finish()?;
    let paths = PanelPaths::system(&tls_dir);
    let current = panel::load(&paths).map_err(|e| e.to_string())?;
    let db_ui = match db_ui_host {
        None => current.as_ref().and_then(|c| c.db_ui.clone()),
        Some(h) if h.is_empty() => None,
        Some(h) => Some(DbUiHost {
            tls: panel::installer_db_ui_tls(&paths, &h, current.as_ref()),
            host: h,
        }),
    };
    let next = PanelHost {
        tls: panel::installer_tls(&paths, &host, current.as_ref()),
        host,
        aliases,
        http3,
        ipv6,
        port,
        db_ui,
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
    if let Some(d) = &next.db_ui {
        println!("DB_UI_HOST={}", d.host);
        println!("DB_UI_TLS={}", d.tls.kind());
    }
    Ok(())
}
