//! Rewrite rules of a domain (`protect rewrite-*`): internal rewrites and redirects, in order,
//! first match wins. Rendering: `hosting::security::rewrite`. `protect rewrite-import` reads the
//! site's current `.htaccess` files and translates them (dry run unless `apply`).
use super::*;
use crate::{
    core::{Actor, access, actions::Entry},
    hosting::security::{
        block::BlockRule,
        rewrite::{MAX_RULES, RewriteAction, RewriteMatch, RewriteRule, validate_all},
    },
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize)]
pub struct RewriteRuleView {
    pub id: i64,
    /// 1-based place in the order the rules are tried.
    pub position: usize,
    #[serde(rename = "match")]
    pub kind: RewriteMatch,
    pub pattern: String,
    pub action: RewriteAction,
    pub target: String,
    pub status: Option<u16>,
    pub keep_query: bool,
    /// Where the rule came from (`.htaccess` file and line of an import); empty when made here.
    pub note: String,
    pub created_at: DateTime<Utc>,
}

impl RewriteRuleView {
    pub fn rule(&self) -> RewriteRule {
        RewriteRule {
            kind: self.kind,
            pattern: self.pattern.clone(),
            action: self.action,
            target: self.target.clone(),
            status: self.status,
            keep_query: self.keep_query,
        }
    }
}

fn yes() -> bool {
    true
}

/// A new rule as the API, CLI and MCP send it; `position` (1-based) puts it before the rule
/// at that place, otherwise it goes last.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewRewriteRule {
    #[serde(rename = "match")]
    pub kind: RewriteMatch,
    pub pattern: String,
    pub action: RewriteAction,
    pub target: String,
    #[serde(default)]
    pub status: Option<u16>,
    #[serde(default = "yes")]
    pub keep_query: bool,
    #[serde(default)]
    pub position: Option<usize>,
}

impl NewRewriteRule {
    pub fn rule(&self) -> RewriteRule {
        RewriteRule {
            kind: self.kind,
            pattern: self.pattern.trim().to_string(),
            action: self.action,
            target: self.target.trim().to_string(),
            status: self.status,
            keep_query: self.keep_query,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoveRewriteRule {
    pub id: i64,
}

/// `protect rewrite-import`: translate the site's `.htaccess` files; save only with `apply`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HtaccessImport {
    #[serde(default)]
    pub apply: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct TranslatedBlock {
    #[serde(flatten)]
    pub rule: BlockRule,
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TranslatedRewrite {
    #[serde(flatten)]
    pub rule: RewriteRule,
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct HtaccessPreview {
    pub domain: String,
    /// Which files were read (`<file>: n rule(s) translated, m line(s) for manual review`).
    pub files: Vec<String>,
    /// Block rules (403/404) found, in file order.
    pub blocks: Vec<TranslatedBlock>,
    /// Rewrite rules found, in file order.
    pub rewrites: Vec<TranslatedRewrite>,
    /// What was skipped on purpose (nginx does it already), one line each.
    pub skipped: Vec<String>,
    /// Lines that need a human (`<file>:<line>: <text>`).
    pub review: Vec<String>,
    pub applied: bool,
    /// With `apply`: how many were new (the others existed already).
    pub added_blocks: usize,
    pub added_rewrites: usize,
}

type Row = (
    i64,
    String,
    String,
    String,
    String,
    Option<i16>,
    bool,
    String,
    DateTime<Utc>,
);

fn view(position: usize, r: Row) -> CoreResult<RewriteRuleView> {
    let stored = |what: &str| CoreError::Internal(format!("stored rewrite {what}"));
    Ok(RewriteRuleView {
        id: r.0,
        position,
        kind: RewriteMatch::parse(&r.1).ok_or_else(|| stored("match"))?,
        pattern: r.2,
        action: RewriteAction::parse(&r.3).ok_or_else(|| stored("action"))?,
        target: r.4,
        status: r
            .5
            .map(u16::try_from)
            .transpose()
            .map_err(|e| CoreError::Internal(e.to_string()))?,
        keep_query: r.6,
        note: r.7,
        created_at: r.8,
    })
}

const SELECT: &str = "SELECT id, match_kind, pattern, action, target, status, keep_query, note,
     created_at FROM domain_rewrite_rules WHERE domain_id = $1 ORDER BY position, id";

async fn rows(conn: &mut sqlx::PgConnection, domain_id: i64) -> CoreResult<Vec<RewriteRuleView>> {
    sqlx::query_as::<_, Row>(SELECT)
        .bind(domain_id)
        .fetch_all(&mut *conn)
        .await?
        .into_iter()
        .enumerate()
        .map(|(i, r)| view(i + 1, r))
        .collect()
}

/// The rules of the domain called `name`, in order, for the vhost renderer.
pub(crate) async fn rules_for(
    conn: &mut sqlx::PgConnection,
    name: &str,
) -> CoreResult<Vec<RewriteRule>> {
    let id: Option<i64> = sqlx::query_scalar("SELECT id FROM domains WHERE name = $1")
        .bind(name)
        .fetch_optional(&mut *conn)
        .await?;
    match id {
        Some(id) => Ok(rows(conn, id)
            .await?
            .iter()
            .map(RewriteRuleView::rule)
            .collect()),
        None => Ok(vec![]),
    }
}

pub async fn protect_rewrite_list(
    core: &Core,
    actor: &Actor,
    domain_id: i64,
) -> CoreResult<Vec<RewriteRuleView>> {
    access::view_domain(core, actor, domain_id).await?;
    super::super::domains::get(core, domain_id).await?;
    let mut conn = core.db.acquire().await?;
    rows(&mut conn, domain_id).await
}

pub async fn protect_rewrite_add(
    core: &Core,
    actor: &Actor,
    domain_id: i64,
    input: NewRewriteRule,
) -> CoreResult<RewriteRuleView> {
    let rule = input.rule();
    let mut log = Entry::new("protect.rewrite_add");
    log.detail("rule", rule.describe());
    let result = async {
        access::domain(core, actor, domain_id).await?;
        rule.validate().map_err(invalid)?;
        let added = insert(
            core,
            &mut log,
            domain_id,
            vec![(rule, String::new())],
            input.position,
            true,
        )
        .await?;
        added
            .into_iter()
            .next()
            .ok_or_else(|| CoreError::conflict("a rewrite rule with this pattern exists already"))
    }
    .await;
    log.finish(core, actor, result).await
}

/// Rules found by an import (`.htaccess`), appended in file order; rules whose pattern exists
/// already are kept as they are (resumable). One action-log entry for the batch.
pub(crate) async fn protect_rewrite_import_rules(
    core: &Core,
    actor: &Actor,
    domain_id: i64,
    rules: Vec<(RewriteRule, String)>,
) -> CoreResult<Vec<RewriteRuleView>> {
    let mut log = Entry::new("protect.rewrite_add");
    log.detail(
        "rules",
        rules.iter().map(|(r, _)| r.describe()).collect::<Vec<_>>(),
    );
    log.detail("source", "import");
    let result = async {
        access::domain(core, actor, domain_id).await?;
        insert(core, &mut log, domain_id, rules, None, false).await
    }
    .await;
    log.finish(core, actor, result).await
}

/// Inserts the rules whose pattern is new (at `position`, 1-based, or last), re-renders the
/// vhosts and returns the inserted ones. `strict`: a known pattern is a conflict, not a skip.
async fn insert(
    core: &Core,
    log: &mut Entry,
    domain_id: i64,
    rules: Vec<(RewriteRule, String)>,
    position: Option<usize>,
    strict: bool,
) -> CoreResult<Vec<RewriteRuleView>> {
    for (r, _) in &rules {
        r.validate().map_err(invalid)?;
    }
    let view = super::super::domains::get(core, domain_id).await?;
    log.set_target("domain", domain_id);
    log.set_subscription(view.domain.subscription_id);
    log.label(&view.domain.name);
    if view.domain.kind == "redirect" {
        return Err(CoreError::invalid(
            "a redirect domain serves no site: rewrite rules need a domain that serves files",
        ));
    }
    let mut tx = core.db.begin().await?;
    let owner = super::super::domains::lock_owner(&mut tx, view.domain.subscription_id).await?;
    let existing = rows(&mut tx, domain_id).await?;
    let mut all: Vec<RewriteRule> = existing.iter().map(RewriteRuleView::rule).collect();
    // Where the new rules go: before the rule at `position`, or after the last one.
    let mut at = match position {
        Some(0) => return Err(CoreError::invalid("position starts at 1")),
        Some(p) if p <= existing.len() => p - 1,
        _ => existing.len(),
    };
    if at < existing.len() {
        // Make room: the stored positions become 0, 1, ... with a gap of `rules.len()` at `at`.
        let shift = i32::try_from(rules.len()).map_err(|e| CoreError::Internal(e.to_string()))?;
        for (i, r) in existing.iter().enumerate() {
            let pos = i32::try_from(i).map_err(|e| CoreError::Internal(e.to_string()))?;
            let pos = if i >= at { pos + shift } else { pos };
            sqlx::query("UPDATE domain_rewrite_rules SET position = $1 WHERE id = $2")
                .bind(pos)
                .bind(r.id)
                .execute(&mut *tx)
                .await?;
        }
    } else {
        // Appending: after the highest stored position (0 for the first rule).
        let max: Option<i32> = sqlx::query_scalar(
            "SELECT MAX(position) FROM domain_rewrite_rules WHERE domain_id = $1",
        )
        .bind(domain_id)
        .fetch_one(&mut *tx)
        .await?;
        at = max
            .map_or(Ok(0), |m| usize::try_from(m + 1))
            .map_err(|e| CoreError::Internal(e.to_string()))?;
    }
    let mut fresh = Vec::new();
    for (rule, note) in rules {
        let mut next = all.clone();
        next.push(rule.clone());
        if let Err(e) = validate_all(&next) {
            if next.len() > MAX_RULES {
                return Err(CoreError::invalid(format!(
                    "at most {MAX_RULES} rewrite rules per domain"
                )));
            }
            if strict {
                return Err(CoreError::conflict(e.to_string()));
            }
            continue;
        }
        all = next;
        let pos = i32::try_from(at).map_err(|e| CoreError::Internal(e.to_string()))?;
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO domain_rewrite_rules
                 (domain_id, position, match_kind, pattern, action, target, status, keep_query, note)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING id",
        )
        .bind(domain_id)
        .bind(pos)
        .bind(rule.kind.as_str())
        .bind(&rule.pattern)
        .bind(rule.action.as_str())
        .bind(&rule.target)
        .bind(rule.status.map(|s| s as i16))
        .bind(rule.keep_query)
        .bind(note.chars().take(500).collect::<String>())
        .fetch_one(&mut *tx)
        .await?;
        at += 1;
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

pub async fn protect_rewrite_remove(
    core: &Core,
    actor: &Actor,
    domain_id: i64,
    input: RemoveRewriteRule,
) -> CoreResult<Vec<RewriteRuleView>> {
    let mut log = Entry::new("protect.rewrite_remove");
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
            "DELETE FROM domain_rewrite_rules WHERE id = $1 AND domain_id = $2
             RETURNING id, match_kind, pattern, action, target, status, keep_query, note, created_at",
        )
        .bind(input.id)
        .bind(domain_id)
        .fetch_optional(&mut *tx)
        .await?;
        let removed = match removed {
            Some(r) => view_row(r)?,
            None => return Err(CoreError::not_found("rewrite rule")),
        };
        log.detail("rule", removed.describe());
        super::super::domains::sync(core, &mut tx, view.domain.subscription_id, &owner.status)
            .await?;
        let out = rows(&mut tx, domain_id).await?;
        tx.commit().await?;
        Ok(out)
    }
    .await;
    log.finish(core, actor, result).await
}

fn view_row(r: Row) -> CoreResult<RewriteRule> {
    view(0, r).map(|v| v.rule())
}

/// Translates the `.htaccess` files under the domain's document root (as the customer, from
/// the files on this server) into block and rewrite rules. A dry run reads only; `apply` adds
/// the rules that are new (one action-log entry, `protect.rewrite_import`).
pub async fn protect_rewrite_import(
    core: &Core,
    actor: &Actor,
    domain_id: i64,
    input: HtaccessImport,
) -> CoreResult<HtaccessPreview> {
    if !input.apply {
        access::domain(core, actor, domain_id).await?;
        return preview(core, domain_id).await;
    }
    let mut log = Entry::new("protect.rewrite_import");
    let result = async {
        access::domain(core, actor, domain_id).await?;
        let mut p = preview(core, domain_id).await?;
        log.detail("rewrites", p.rewrites.len());
        log.detail("blocks", p.blocks.len());
        log.detail("review", p.review.len());
        let blocks = p
            .blocks
            .iter()
            .map(|b| (b.rule.clone(), b.note.clone()))
            .collect();
        p.added_blocks = super::blocks::insert(core, &mut log, domain_id, blocks)
            .await?
            .len();
        let rewrites = p
            .rewrites
            .iter()
            .map(|r| (r.rule.clone(), r.note.clone()))
            .collect();
        p.added_rewrites = insert(core, &mut log, domain_id, rewrites, None, false)
            .await?
            .len();
        log.detail("added_rewrites", p.added_rewrites);
        log.detail("added_blocks", p.added_blocks);
        // Labels the entry even when nothing was found.
        log.set_target("domain", domain_id);
        p.applied = true;
        Ok(p)
    }
    .await;
    log.finish(core, actor, result).await
}

async fn preview(core: &Core, domain_id: i64) -> CoreResult<HtaccessPreview> {
    let view = super::super::domains::get(core, domain_id).await?;
    let Some(docroot) = view.domain.docroot.clone() else {
        return Err(CoreError::invalid(
            "a redirect domain serves no files: there is no .htaccess to read",
        ));
    };
    let found =
        crate::core::import::htaccess::scan_docroot(core, view.domain.subscription_id, &docroot)
            .await;
    Ok(HtaccessPreview {
        domain: view.domain.name.clone(),
        files: found.files,
        blocks: found
            .translation
            .rules
            .into_iter()
            .map(|(rule, note)| TranslatedBlock { rule, note })
            .collect(),
        rewrites: found
            .translation
            .rewrites
            .into_iter()
            .map(|(rule, note)| TranslatedRewrite { rule, note })
            .collect(),
        skipped: found.translation.skipped,
        review: found.translation.review,
        applied: false,
        added_blocks: 0,
        added_rewrites: 0,
    })
}
