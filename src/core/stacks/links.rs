//! The environment of a subscription's stack services, decrypted, for the site map (which
//! databases and sibling services their values name). Values never leave core.

use std::collections::BTreeMap;

use super::{Core, CoreResult, origin, owner, routes_of, rows_of, translate_raw};

/// `(stack id, service name)` -> the service's `environment` after interpolation (stack and
/// shared variables resolved). A stack whose file cannot be read or translated right now (a
/// git source that is not deployed, a refused key) has no entries: the map then falls back to
/// `depends_on` alone.
pub(crate) async fn service_envs(
    core: &Core,
    subscription_id: i64,
) -> CoreResult<BTreeMap<(i64, String), BTreeMap<String, String>>> {
    let mut tx = core.db.begin().await?;
    let owner = owner(&mut tx, subscription_id).await?;
    let mut out = BTreeMap::new();
    for r in rows_of(&mut tx, subscription_id).await? {
        let Ok(o) = origin(&mut tx, &r).await else {
            continue;
        };
        let routes = routes_of(&mut tx, r.id).await?;
        let Ok(t) = translate_raw(core, &owner, r.id, &r.name, &o, &r.env(), &routes).await else {
            continue;
        };
        for s in t.t.wire.services {
            out.insert((r.id, s.name), s.env);
        }
    }
    tx.rollback().await?;
    Ok(out)
}
