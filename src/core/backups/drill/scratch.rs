//! The throwaway databases of a restore test: one per dump, `mt_drill_<expiry>_<random>` on the
//! same server as the customer's, with an account that has rights on it alone (see
//! `hosting::database::drill`). Dropped when the test ends, also when it fails or is abandoned.
use super::super::{CoreError, CoreResult, files};
use super::Core;
use crate::core::databases::{self, Engine, db_error};
use crate::hosting::database::DatabaseService;
use crate::hosting::database::drill;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// Drops queued by abandoned guards that have not finished yet.
static PENDING_DROPS: AtomicUsize = AtomicUsize::new(0);

/// Waits (at most half a minute) for the drops of abandoned guards, so a process that ends
/// right after an abandoned test (the CLI) does not leave its scratch databases to the sweep.
pub(super) async fn settle() {
    for _ in 0..300 {
        if PENDING_DROPS.load(Ordering::SeqCst) == 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// A scratch database and its account. [`Scratch::release`] drops them; a guard dropped without
/// that (the test was abandoned) queues the drop on the runtime. What a crash leaves behind is
/// dropped by [`sweep`] once its expiry has passed.
pub(super) struct Scratch {
    svc: Option<DatabaseService>,
    engine: Engine,
    name: String,
}

impl Scratch {
    /// Creates the database; returns it with the account's password.
    pub(super) async fn create(svc: DatabaseService, engine: Engine) -> CoreResult<(Self, String)> {
        let created = svc.drill_create(engine).await.map_err(db_error)?;
        Ok((
            Self {
                svc: Some(svc),
                engine,
                name: created.name,
            },
            created.password,
        ))
    }

    pub(super) fn name(&self) -> &str {
        &self.name
    }

    /// Drops the database and its account now. A failure is returned as text (the sweep drops
    /// the leftover after its expiry); it never fails the test.
    pub(super) async fn release(mut self) -> Option<String> {
        let svc = self.svc.take()?;
        svc.drill_drop(self.engine, &self.name)
            .await
            .err()
            .map(|e| e.to_string())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Some(svc) = self.svc.take()
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            let (engine, name) = (self.engine, self.name.clone());
            PENDING_DROPS.fetch_add(1, Ordering::SeqCst);
            runtime.spawn(async move {
                if let Err(e) = svc.drill_drop(engine, &name).await {
                    eprintln!("restore test: cannot drop {name}: {e}");
                }
                PENDING_DROPS.fetch_sub(1, Ordering::SeqCst);
            });
        }
    }
}

/// A database dump listed in the backup's manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Dump {
    pub id: i64,
    pub name: String,
    pub engine: Engine,
}

/// What a restored database holds.
pub(super) struct Counted {
    pub tables: u64,
    pub rows: u64,
}

/// Restores one staged dump into a scratch database, counts its tables and drops it again.
/// Returns the number of tables and rows.
pub(super) async fn restore(
    core: &Core,
    site: &files::Site,
    dump: &Dump,
    stage: &Path,
) -> CoreResult<(Counted, Option<String>)> {
    let missing = || {
        CoreError::conflict(format!(
            "the dump of {} is missing from the backup",
            dump.name
        ))
    };
    let mut path = stage.join(format!("db-{}.sql", dump.id));
    if !path.is_file() {
        return Err(missing());
    }
    if dump.engine == Engine::Mysql {
        // Views, triggers and routines name their owner; see `sql.rs`.
        let copy = stage.join(format!("db-{}.import.sql", dump.id));
        let (from, to) = (path, copy.clone());
        crate::core::blocking("prepare dump", move || {
            super::super::low_priority(move || super::sql::strip_definers_file(&from, &to))
        })
        .await?;
        path = copy;
    }
    let file = tokio::fs::File::open(&path).await.map_err(|_| missing())?;
    let (guard, password) = Scratch::create(databases::service(core).await?, dump.engine).await?;
    let result = async {
        databases::import_drill(
            core,
            &site.sys_user,
            dump.engine,
            guard.name(),
            password,
            file,
        )
        .await?;
        let svc = databases::service(core).await?;
        let tables = svc
            .drill_tables(dump.engine, guard.name())
            .await
            .map_err(db_error)?;
        let rows = svc
            .drill_rows(dump.engine, guard.name())
            .await
            .map_err(db_error)?;
        Ok(Counted { tables, rows })
    }
    .await;
    let leftover = guard.release().await;
    result.map(|counted| (counted, leftover))
}

/// Drops the scratch databases whose expiry has passed (left by a crashed process), on every
/// enabled engine. Never touches anything that is not an exact scratch name. Returns how many.
pub async fn sweep(core: &Core) -> usize {
    let Ok(svc) = databases::service(core).await else {
        return 0;
    };
    let now = chrono::Utc::now().timestamp();
    let mut dropped = 0;
    for engine in svc.enabled() {
        let names = match svc.drill_list(engine).await {
            Ok(n) => n,
            Err(e) => {
                eprintln!("restore test: cannot list scratch databases: {e}");
                continue;
            }
        };
        for name in names.into_iter().filter(|n| drill::is_expired(n, now)) {
            match svc.drill_drop(engine, &name).await {
                Ok(()) => dropped += 1,
                Err(e) => eprintln!("restore test: cannot drop {name}: {e}"),
            }
        }
    }
    dropped
}
