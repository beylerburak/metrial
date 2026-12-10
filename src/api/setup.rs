//! The first-run setup wizard (admin only: enforced in core and by the route policy).

use axum::{Extension, Json, extract::State};
use serde::Deserialize;

use crate::core::{
    Actor, Core,
    plans::Plan,
    setup::{
        self, Bootstrap, BootstrapReport, DbUiHostChange, DbUiHostResult, PanelHostChange,
        PanelHostResult, PublicIp, SetupStatus,
        probe::{Echo, SmtpProbe},
    },
};
use crate::error::ApiResult;

/// `GET /api/setup/checklist`: what is still open on a running server (read-only).
pub async fn checklist(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<setup::Checklist>> {
    Ok(Json(setup::checklist(&core, &actor).await?))
}

pub async fn status(State(core): State<Core>) -> ApiResult<Json<SetupStatus>> {
    Ok(Json(setup::status(&core).await?))
}

/// `{"ipv4": "5.6.7.8", "ipv6": ""}`: absent keeps, empty removes.
pub async fn public_ip(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(body): Json<PublicIp>,
) -> ApiResult<Json<SetupStatus>> {
    Ok(Json(setup::set_public_ip(&core, &actor, body).await?))
}

pub async fn detect_ip(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Echo>> {
    Ok(Json(setup::detect_public_ip(&core, &actor).await?))
}

/// `{"host": "panel.example.com", "tls": true}`.
pub async fn panel_host(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(body): Json<PanelHostChange>,
) -> ApiResult<Json<PanelHostResult>> {
    Ok(Json(setup::set_panel_host(&core, &actor, body).await?))
}

/// `{"host": "db.example.com", "tls": true}`; no host (or null) puts phpMyAdmin and pgweb back on
/// the panel's origin.
pub async fn db_ui_host(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(body): Json<DbUiHostChange>,
) -> ApiResult<Json<DbUiHostResult>> {
    Ok(Json(setup::set_db_ui_host(&core, &actor, body).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Name {
    name: String,
}

pub async fn mail_host(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(body): Json<Name>,
) -> ApiResult<Json<SetupStatus>> {
    Ok(Json(setup::set_mail_host(&core, &actor, &body.name).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Email {
    email: String,
}

pub async fn acme_email(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(body): Json<Email>,
) -> ApiResult<Json<SetupStatus>> {
    Ok(Json(
        setup::set_acme_email(&core, &actor, &body.email).await?,
    ))
}

pub async fn smtp_check(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<SmtpProbe>> {
    Ok(Json(setup::smtp_check(&core, &actor).await?))
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct PlanName {
    #[serde(default)]
    name: Option<String>,
}

pub async fn default_plan(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    body: Option<Json<PlanName>>,
) -> ApiResult<Json<Plan>> {
    let name = body.and_then(|b| b.0.name);
    Ok(Json(setup::create_default_plan(&core, &actor, name).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StepBody {
    step: String,
    #[serde(default = "yes")]
    skipped: bool,
}

fn yes() -> bool {
    true
}

/// `{"step": "customer", "skipped": true}`.
pub async fn skip(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(body): Json<StepBody>,
) -> ApiResult<Json<SetupStatus>> {
    Ok(Json(if body.skipped {
        setup::skip(&core, &actor, &body.step).await?
    } else {
        setup::unskip(&core, &actor, &body.step).await?
    }))
}

pub async fn dismiss(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<SetupStatus>> {
    Ok(Json(setup::dismiss(&core, &actor).await?))
}

pub async fn complete(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<SetupStatus>> {
    Ok(Json(setup::complete(&core, &actor).await?))
}

pub async fn reopen(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<SetupStatus>> {
    Ok(Json(setup::reopen(&core, &actor).await?))
}

pub async fn bootstrap(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(body): Json<Bootstrap>,
) -> ApiResult<Json<BootstrapReport>> {
    Ok(Json(setup::bootstrap(&core, &actor, body).await?))
}
