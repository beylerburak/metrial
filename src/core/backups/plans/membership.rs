//! Edit just one project's membership without replacing a plan's content overrides.
use sqlx::PgConnection;

use super::*;

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Membership {
    pub id: i64,
    pub name: String,
    pub enabled: bool,
    /// Selected by the plan's all/except/only/none rule.
    pub included: bool,
    /// The selected content is the intersection of the plan and project settings.
    pub has_content: bool,
    pub panel_only: bool,
    pub last_project: bool,
}

async fn memberships(
    conn: &mut PgConnection,
    project: i64,
    plan: Option<i64>,
) -> CoreResult<Vec<Membership>> {
    Ok(sqlx::query_as(
        "SELECT p.id, p.name, p.enabled,
                CASE p.subscriptions
                  WHEN 'all' THEN true WHEN 'except' THEN NOT coalesce(s.listed, false)
                  WHEN 'only' THEN coalesce(s.listed, false) ELSE false
                END AS included,
                ((p.include_files AND coalesce(s.include_files, true)) OR
                 (p.include_databases AND coalesce(s.include_databases, true)) OR
                 (p.include_mail AND coalesce(s.include_mail, true))) AS has_content,
                p.subscriptions = 'none' AS panel_only,
                p.subscriptions = 'only' AND coalesce(s.listed, false) AND NOT EXISTS (
                    SELECT 1 FROM backup_plan_subscriptions other
                    WHERE other.plan_id = p.id AND other.subscription_id <> $1 AND other.listed
                ) AS last_project
         FROM backup_plans p LEFT JOIN backup_plan_subscriptions s
           ON s.plan_id = p.id AND s.subscription_id = $1
         WHERE ($2::bigint IS NULL OR p.id = $2)
         ORDER BY lower(p.name), p.id",
    )
    .bind(project)
    .bind(plan)
    .fetch_all(conn)
    .await?)
}

pub async fn project_plans(
    core: &Core,
    actor: &Actor,
    project: i64,
) -> CoreResult<Vec<Membership>> {
    access::require_admin(actor)?;
    crate::core::projects::find(core, project).await?;
    memberships(&mut *core.db.acquire().await?, project, None).await
}

pub async fn set_project(
    core: &Core,
    actor: &Actor,
    project: i64,
    plan: i64,
    included: bool,
) -> CoreResult<Membership> {
    access::require_admin(actor)?;
    let mut log = Entry::new("backup_plan.project").admin_only();
    log.set_subscription(project);
    log.set_target("backup_plan", plan);
    log.detail("included", included);
    let result = async {
        let mut tx = core.db.begin().await?;
        sqlx::query_scalar::<_, i64>("SELECT id FROM subscriptions WHERE id = $1 FOR KEY SHARE")
            .bind(project)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| CoreError::not_found("subscription"))?;
        let mode: String =
            sqlx::query_scalar("SELECT subscriptions FROM backup_plans WHERE id = $1 FOR UPDATE")
                .bind(plan)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or_else(|| CoreError::not_found("backup plan"))?;
        let before = memberships(&mut tx, project, Some(plan)).await?.remove(0);
        log.label(&before.name);
        if before.panel_only {
            return Err(CoreError::invalid(
                "this backup plan backs up only the panel",
            ));
        }
        if before.included == included {
            tx.commit().await?;
            return Ok(before);
        }
        if before.last_project {
            return Err(CoreError::conflict(
                "this is the last project in the backup plan",
            ));
        }
        if mode == "all" {
            // An all plan can have dormant list flags. Activating them would exclude other
            // projects as well, so clear the flags and keep all content overrides.
            sqlx::query(
                "UPDATE backup_plan_subscriptions SET listed = false WHERE plan_id = $1 AND listed",
            )
            .bind(plan)
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query(
            "INSERT INTO backup_plan_subscriptions (plan_id, subscription_id, listed)
             VALUES ($1, $2, $3)
             ON CONFLICT (plan_id, subscription_id) DO UPDATE SET listed = excluded.listed",
        )
        .bind(plan)
        .bind(project)
        .bind(if mode == "only" { included } else { !included })
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "DELETE FROM backup_plan_subscriptions WHERE plan_id = $1 AND subscription_id = $2
             AND NOT listed AND include_files AND include_databases AND include_mail",
        )
        .bind(plan)
        .bind(project)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE backup_plans SET updated_at = now(),
             subscriptions = CASE WHEN subscriptions = 'all' THEN 'except' ELSE subscriptions END
             WHERE id = $1",
        )
        .bind(plan)
        .execute(&mut *tx)
        .await?;
        let after = memberships(&mut tx, project, Some(plan)).await?.remove(0);
        tx.commit().await?;
        Ok(after)
    }
    .await;
    log.finish(core, actor, result).await
}
