//! Per-key edits to the variables owned by an app, process or Git build.

use std::collections::HashSet;

use serde::Deserialize;

use super::{
    EnvVar, container, host, install, manage, mask, processes, seal_env, settings, site, spec,
};
use crate::core::{Actor, Core, CoreError, CoreResult, access, actions::Entry, git, slice::Owner};
use crate::privsep::ops::units::AppSpecWire;

#[derive(Clone, Copy)]
pub enum EnvTarget<'a> {
    App,
    Process(&'a str),
    Build,
}

impl<'a> EnvTarget<'a> {
    pub fn select(process: Option<&'a str>, build: bool) -> CoreResult<Self> {
        match (process, build) {
            (Some(_), true) => Err(CoreError::invalid("choose either a process or a build")),
            (Some(name), false) if host::valid_process(name) => Ok(Self::Process(name)),
            (Some(_), false) => Err(CoreError::invalid("invalid process name")),
            (None, true) => Ok(Self::Build),
            (None, false) => Ok(Self::App),
        }
    }
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnvValue {
    pub key: String,
    pub value: String,
    /// Omitted: keep the key's current classification (plain for a new variable).
    pub secret: Option<bool>,
}

pub(crate) enum EnvEdit {
    Set(Vec<EnvValue>),
    Unset(Vec<String>),
}

impl EnvEdit {
    fn keys(&self) -> CoreResult<Vec<&str>> {
        let keys: Vec<_> = match self {
            Self::Set(values) => values.iter().map(|v| v.key.trim()).collect(),
            Self::Unset(keys) => keys.iter().map(|k| k.trim()).collect(),
        };
        if keys.is_empty() {
            return Err(CoreError::invalid("give at least one variable"));
        }
        let mut seen = HashSet::new();
        for key in &keys {
            if !host::valid_env_key(key) {
                return Err(CoreError::invalid(
                    "variable names must use letters, digits and _, start with a letter or _, and fit in 128 bytes",
                ));
            }
            if !seen.insert(*key) {
                return Err(CoreError::invalid(format!("variable {key} is given twice")));
            }
        }
        Ok(keys)
    }

    pub(crate) fn apply(&self, stored: &[EnvVar]) -> Vec<EnvVar> {
        let mut next = stored.to_vec();
        match self {
            Self::Unset(keys) => next.retain(|v| !keys.iter().any(|k| k.trim() == v.key)),
            Self::Set(values) => {
                for input in values {
                    let key = input.key.trim();
                    let previous = next.iter_mut().find(|v| v.key == key);
                    let var = EnvVar {
                        key: key.into(),
                        value: Some(input.value.clone()),
                        secret: input
                            .secret
                            .unwrap_or_else(|| previous.as_ref().is_some_and(|v| v.secret)),
                    };
                    if let Some(previous) = previous {
                        *previous = var;
                    } else {
                        next.push(var);
                    }
                }
            }
        }
        next
    }
}

/// Variables owned by the selected scope, with secret values masked.
pub async fn env_list(
    core: &Core,
    actor: &Actor,
    domain_id: i64,
    target: EnvTarget<'_>,
) -> CoreResult<Vec<EnvVar>> {
    access::domain(core, actor, domain_id).await?;
    let mut conn = core.db.acquire().await?;
    let d = site(&mut conn, domain_id).await?;
    if d.kind == "redirect" {
        return Err(CoreError::invalid("a redirect has no runtime"));
    }
    Ok(match target {
        EnvTarget::App => mask(&settings(&mut conn, &d).await?.0.env),
        EnvTarget::Process(name) => {
            let procs = processes::load(&mut conn, d.id).await?;
            mask(&processes::find(&procs, name)?.env)
        }
        EnvTarget::Build => git::build_env(&mut conn, d.id).await?,
    })
}

pub async fn env_set(
    core: &Core,
    actor: &Actor,
    domain_id: i64,
    target: EnvTarget<'_>,
    env: Vec<EnvValue>,
) -> CoreResult<Vec<EnvVar>> {
    change_env(core, actor, domain_id, target, EnvEdit::Set(env)).await
}

pub async fn env_unset(
    core: &Core,
    actor: &Actor,
    domain_id: i64,
    target: EnvTarget<'_>,
    keys: Vec<String>,
) -> CoreResult<Vec<EnvVar>> {
    change_env(core, actor, domain_id, target, EnvEdit::Unset(keys)).await
}

async fn change_env(
    core: &Core,
    actor: &Actor,
    domain_id: i64,
    target: EnvTarget<'_>,
    edit: EnvEdit,
) -> CoreResult<Vec<EnvVar>> {
    access::domain(core, actor, domain_id).await?;
    let action = match (target, &edit) {
        (EnvTarget::Build, EnvEdit::Set(_)) => "git.build_env_set",
        (EnvTarget::Build, EnvEdit::Unset(_)) => "git.build_env_unset",
        (_, EnvEdit::Set(_)) => "app.env_set",
        (_, EnvEdit::Unset(_)) => "app.env_unset",
    };
    let mut log = Entry::new(action);
    log.set_target("domain", domain_id);
    let result = save(core, &mut log, domain_id, target, edit).await;
    log.finish(core, actor, result).await
}

async fn save(
    core: &Core,
    log: &mut Entry,
    domain_id: i64,
    target: EnvTarget<'_>,
    edit: EnvEdit,
) -> CoreResult<Vec<EnvVar>> {
    let mut tx = core.db.begin().await?;
    // Whole-env writes and runtime/lifecycle changes take this same subscription lock.
    let (owner, d, mut app, _) = manage::lock(&mut tx, domain_id).await?;
    log.label(&d.name);
    log.set_subscription(owner.id);
    let keys = edit.keys()?;
    log.detail("keys", &keys);
    let env = match target {
        EnvTarget::App => {
            if !app.is_app() {
                return Err(CoreError::conflict("the domain does not run an app"));
            }
            let next = edit.apply(&app.env);
            if next != app.env {
                let previous = app.clone();
                app.env = next;
                sqlx::query(
                    "UPDATE site_runtimes SET env = $2, updated_at = now() WHERE domain_id = $1",
                )
                .bind(d.id)
                .bind(seal_env(&app.env)?)
                .execute(&mut *tx)
                .await?;
                if app.is_node() {
                    let procs = processes::load(&mut tx, d.id).await?;
                    let mut units = vec![UnitChange {
                        next: spec(&owner, &d.key, &app)?,
                        previous: spec(&owner, &d.key, &previous).ok(),
                        run: owner.active() && app.running,
                    }];
                    for p in &procs {
                        units.push(UnitChange {
                            next: processes::spec(&owner, &d.key, &app, p)?,
                            previous: processes::spec(&owner, &d.key, &previous, p).ok(),
                            run: processes::should_run(&owner, &app, p),
                        });
                    }
                    install_units(core, &owner, units).await?;
                } else {
                    let c = container::load(&mut tx, d.id).await?.unwrap_or_default();
                    let wire = container::spec(&owner, &d.key, &d.docroot_dir(), &app, &c)?;
                    let run = owner.active() && app.running;
                    if let Err(error) = container::install(core, &owner, wire, false, run).await {
                        if matches!(error, CoreError::Conflict(_)) {
                            return Err(error);
                        }
                        let restored = match container::spec(
                            &owner,
                            &d.key,
                            &d.docroot_dir(),
                            &previous,
                            &c,
                        ) {
                            Ok(wire) => container::install(core, &owner, wire, false, run)
                                .await
                                .is_ok(),
                            Err(_) => false,
                        };
                        return Err(install_error(restored));
                    }
                }
            }
            mask(&app.env)
        }
        EnvTarget::Process(name) => {
            if !app.is_node() {
                return Err(CoreError::conflict(
                    "processes need the node runtime on this domain",
                ));
            }
            let procs = processes::load(&mut tx, d.id).await?;
            let mut p = processes::find(&procs, name)?.clone();
            log.detail("process", &p.name);
            let next = edit.apply(&p.env);
            if next != p.env {
                let previous = processes::spec(&owner, &d.key, &app, &p).ok();
                p.env = next;
                let unit = processes::spec(&owner, &d.key, &app, &p)?;
                sqlx::query("UPDATE site_processes SET env = $2, updated_at = now() WHERE id = $1")
                    .bind(p.id)
                    .bind(seal_env(&p.env)?)
                    .execute(&mut *tx)
                    .await?;
                let run = processes::should_run(&owner, &app, &p);
                install_units(
                    core,
                    &owner,
                    vec![UnitChange {
                        next: unit,
                        previous,
                        run,
                    }],
                )
                .await?;
            }
            mask(&p.env)
        }
        EnvTarget::Build => git::edit_build_env(&mut tx, d.id, &edit).await?,
    };
    tx.commit().await?;
    Ok(env)
}

struct UnitChange {
    next: AppSpecWire,
    previous: Option<AppSpecWire>,
    run: bool,
}

/// All specs are validated first. If a unit update fails, restore the units already attempted
/// while the subscription lock is held and let the database transaction roll back.
async fn install_units(core: &Core, owner: &Owner, units: Vec<UnitChange>) -> CoreResult<()> {
    let mut attempted = Vec::new();
    for unit in units {
        attempted.push((unit.previous, unit.run));
        if install(core, owner, unit.next, unit.run).await.is_err() {
            let mut restored = true;
            for (previous, run) in attempted {
                restored &= match previous {
                    Some(spec) => install(core, owner, spec, run).await.is_ok(),
                    None => false,
                };
            }
            return Err(install_error(restored));
        }
    }
    Ok(())
}

fn install_error(restored: bool) -> CoreError {
    // Hosting errors can include command output; keep it out of the action log.
    CoreError::conflict(if restored {
        "could not apply the environment. Previous units were restored"
    } else {
        "could not apply the environment or restore all previous units"
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(key: &str, value: &str, secret: Option<bool>) -> EnvValue {
        EnvValue {
            key: key.into(),
            value: value.into(),
            secret,
        }
    }

    #[test]
    fn patch_replaces_only_named_keys_and_preserves_secret_classification() {
        let stored = EnvEdit::Set(vec![
            input("TOKEN", "old", Some(true)),
            input("UNCHANGED", "kept", Some(true)),
            input("PORT_HINT", "3000", None),
        ])
        .apply(&[]);
        let edit = EnvEdit::Set(vec![
            input(" TOKEN ", "rotated", None),
            input("EMPTY", "", None),
        ]);
        assert_eq!(edit.keys().unwrap(), ["TOKEN", "EMPTY"]);
        let next = edit.apply(&stored);
        assert_eq!(next[0].value.as_deref(), Some("rotated"));
        assert_eq!(next[1..3], stored[1..3]);
        assert_eq!(next[3].value.as_deref(), Some(""));
        let views = mask(&next);
        assert!(views[0].secret && views[0].value.is_none());
        assert!(views[1].secret && views[1].value.is_none());
        assert_eq!(views[2].value.as_deref(), Some("3000"));

        let remove = EnvEdit::Unset(vec![" TOKEN ".into(), "MISSING".into()]);
        let remaining = remove.apply(&next);
        assert_eq!(remaining, next[1..]);
        assert_eq!(remove.apply(&remaining), remaining);
    }

    #[test]
    fn rejects_invalid_batches() {
        assert!(EnvEdit::Set(vec![]).keys().is_err());
        assert!(EnvEdit::Unset(vec![]).keys().is_err());
        for key in ["", "1COUNT", "KEY=value", "A\nB", "É"] {
            assert!(
                EnvEdit::Set(vec![input(key, "value", None)])
                    .keys()
                    .is_err()
            );
        }
        assert!(
            EnvEdit::Unset(vec!["TOKEN".into(), " TOKEN ".into()])
                .keys()
                .is_err()
        );
        assert!(EnvTarget::select(Some("worker"), true).is_err());
        assert!(EnvTarget::select(Some("bad/name"), false).is_err());
    }
}
