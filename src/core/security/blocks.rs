//! Block-path rules of a domain (`protect block-*`): a path answers 403 or 404 before PHP,
//! `try_files` or an app route sees it. Rendering: `hosting::security::block`.
use super::*;
use crate::{
    core::{Actor, access, actions::Entry},
    hosting::security::block::{BlockMatch, BlockRule, validate_all},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize)]
pub struct BlockRuleView {
    pub id: i64,
    pub path: String,
    #[serde(rename = "match")]
    pub kind: BlockMatch,
    pub extension: Option<String>,
    pub status: u16,
    /// Where the rule came from (`.htaccess` file and line of an import); empty when made here.
    pub note: String,
    pub created_at: DateTime<Utc>,
}

impl BlockRuleView {
    pub fn rule(&self) -> BlockRule {
        BlockRule {
            path: self.path.clone(),
            kind: self.kind,
            extension: self.extension.clone(),
            status: self.status,
        }
    }
}

/// A new rule as the API, CLI and MCP send it (`{"path","match","extension"?,"status"}`).
pub type NewBlockRule = BlockRule;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoveBlockRule {
    pub id: i64,
}

type Row = (i64, String, String, String, i16, String, DateTime<Utc>);

fn view(r: Row) -> CoreResult<BlockRuleView> {
    Ok(BlockRuleView {
        id: r.0,
        path: r.1,
        kind: BlockMatch::parse(&r.2)
            .ok_or_else(|| CoreError::Internal("stored block match".into()))?,
        extension: (!r.3.is_empty()).then_some(r.3),
        status: u16::try_from(r.4).map_err(|e| CoreError::Internal(e.to_string()))?,
        note: r.5,
        created_at: r.6,
    })
}

const SELECT: &str = "SELECT id, path, match_kind, extension, status, note, created_at
     FROM domain_block_rules WHERE domain_id = $1 ORDER BY id";

async fn rows(conn: &mut sqlx::PgConnection, domain_id: i64) -> CoreResult<Vec<BlockRuleView>> {
    sqlx::query_as::<_, Row>(SELECT)
        .bind(domain_id)
        .fetch_all(&mut *conn)
        .await?
        .into_iter()
        .map(view)
        .collect()
}

/// The rules of the domain called `name`, for the vhost renderer.
pub(crate) async fn rules_for(
    conn: &mut sqlx::PgConnection,
    name: &str,
) -> CoreResult<Vec<BlockRule>> {
    let id: Option<i64> = sqlx::query_scalar("SELECT id FROM domains WHERE name = $1")
        .bind(name)
        .fetch_optional(&mut *conn)
        .await?;
    match id {
        Some(id) => Ok(rows(conn, id)
            .await?
            .iter()
            .map(BlockRuleView::rule)
            .collect()),
        None => Ok(vec![]),
    }
}

pub async fn protect_block_list(
    core: &Core,
    actor: &Actor,
    domain_id: i64,
) -> CoreResult<Vec<BlockRuleView>> {
    access::view_domain(core, actor, domain_id).await?;
    super::super::domains::get(core, domain_id).await?;
    let mut conn = core.db.acquire().await?;
    rows(&mut conn, domain_id).await
}

pub async fn protect_block_add(
    core: &Core,
    actor: &Actor,
    domain_id: i64,
    input: NewBlockRule,
) -> CoreResult<BlockRuleView> {
    let mut log = Entry::new("protect.block_add");
    log.detail("rule", input.describe());
    let result = async {
        access::domain(core, actor, domain_id).await?;
        input.validate().map_err(invalid)?;
        let added = insert(
            core,
            &mut log,
            domain_id,
            vec![(input.clone(), String::new())],
        )
        .await?;
        let view = added
            .into_iter()
            .next()
            .ok_or_else(|| CoreError::conflict("this block rule exists already"))?;
        Ok(view)
    }
    .await;
    log.finish(core, actor, result).await
}

/// Rules found by an import (`.htaccess`); existing ones are kept (resumable). One action-log
/// entry for the batch.
pub(crate) async fn protect_block_import(
    core: &Core,
    actor: &Actor,
    domain_id: i64,
    rules: Vec<(BlockRule, String)>,
) -> CoreResult<Vec<BlockRuleView>> {
    let mut log = Entry::new("protect.block_add");
    log.detail(
        "rules",
        rules.iter().map(|(r, _)| r.describe()).collect::<Vec<_>>(),
    );
    log.detail("source", "import");
    let result = async {
        access::domain(core, actor, domain_id).await?;
        for (r, _) in &rules {
            r.validate().map_err(invalid)?;
        }
        insert(core, &mut log, domain_id, rules).await
    }
    .await;
    log.finish(core, actor, result).await
}

/// Inserts the rules that are new (same rule = same match pattern), re-renders the vhosts and
/// returns the inserted ones.
pub(super) async fn insert(
    core: &Core,
    log: &mut Entry,
    domain_id: i64,
    rules: Vec<(BlockRule, String)>,
) -> CoreResult<Vec<BlockRuleView>> {
    let view = super::super::domains::get(core, domain_id).await?;
    log.set_target("domain", domain_id);
    log.set_subscription(view.domain.subscription_id);
    log.label(&view.domain.name);
    let mut tx = core.db.begin().await?;
    let owner = super::super::domains::lock_owner(&mut tx, view.domain.subscription_id).await?;
    let mut all: Vec<BlockRule> = rows(&mut tx, domain_id)
        .await?
        .iter()
        .map(BlockRuleView::rule)
        .collect();
    let mut fresh = Vec::new();
    for (rule, note) in rules {
        let mut next = all.clone();
        next.push(rule.clone());
        if validate_all(&next).is_err() {
            // A duplicate (or the limit): checked below for the limit.
            if next.len() > crate::hosting::security::block::MAX_RULES {
                return Err(CoreError::invalid(format!(
                    "at most {} block rules per domain",
                    crate::hosting::security::block::MAX_RULES
                )));
            }
            continue;
        }
        all = next;
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO domain_block_rules (domain_id, path, match_kind, extension, status, note)
             VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
        )
        .bind(domain_id)
        .bind(&rule.path)
        .bind(rule.kind.as_str())
        .bind(rule.extension.clone().unwrap_or_default())
        .bind(rule.status as i16)
        .bind(note.chars().take(500).collect::<String>())
        .fetch_one(&mut *tx)
        .await?;
        fresh.push(id);
    }
    if !fresh.is_empty() {
        super::super::domains::sync(core, &mut tx, view.domain.subscription_id, &owner.status)
            .await?;
    }
    let out = rows(&mut tx, domain_id)
        .await?
        .into_iter()
        .filter(|r| fresh.contains(&r.id))
        .collect();
    tx.commit().await?;
    Ok(out)
}

pub async fn protect_block_remove(
    core: &Core,
    actor: &Actor,
    domain_id: i64,
    input: RemoveBlockRule,
) -> CoreResult<Vec<BlockRuleView>> {
    let mut log = Entry::new("protect.block_remove");
    log.detail("rule_id", input.id);
    let result = async {
        access::domain(core, actor, domain_id).await?;
        let view = super::super::domains::get(core, domain_id).await?;
        log.set_target("domain", domain_id);
        log.set_subscription(view.domain.subscription_id);
        log.label(&view.domain.name);
        let mut tx = core.db.begin().await?;
        let owner = super::super::domains::lock_owner(&mut tx, view.domain.subscription_id).await?;
        let removed: Option<Row> = sqlx::query_as(
            "DELETE FROM domain_block_rules WHERE id = $1 AND domain_id = $2
             RETURNING id, path, match_kind, extension, status, note, created_at",
        )
        .bind(input.id)
        .bind(domain_id)
        .fetch_optional(&mut *tx)
        .await?;
        let removed = view_or_missing(removed)?;
        log.detail("rule", removed.rule().describe());
        super::super::domains::sync(core, &mut tx, view.domain.subscription_id, &owner.status)
            .await?;
        let out = rows(&mut tx, domain_id).await?;
        tx.commit().await?;
        Ok(out)
    }
    .await;
    log.finish(core, actor, result).await
}

fn view_or_missing(row: Option<Row>) -> CoreResult<BlockRuleView> {
    row.map(view)
        .unwrap_or_else(|| Err(CoreError::not_found("block rule")))
}
