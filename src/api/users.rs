//! Logins: customer logins (managed by admins and staff from the customer page) and the panel
//! team (admin and staff logins, admins only). Enforced in core and by the route policy.

use axum::{
    Extension, Json,
    extract::{Path, State},
};
use serde::Deserialize;

use crate::core::{
    Actor, Core,
    users::{self, CreatedUser, NewUser, PanelRole, PasswordReset, User},
};
use crate::error::ApiResult;

pub async fn list(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(customer): Path<i64>,
) -> ApiResult<Json<Vec<User>>> {
    Ok(Json(
        users::list_for_customer(&core, &actor, customer).await?,
    ))
}

#[derive(Deserialize)]
pub struct NewLogin {
    email: String,
    name: String,
    /// Absent: the answer carries an invite link instead.
    #[serde(default)]
    password: Option<String>,
}

pub async fn create(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(customer): Path<i64>,
    Json(body): Json<NewLogin>,
) -> ApiResult<Json<CreatedUser>> {
    let input = NewUser {
        email: body.email,
        name: body.name,
        password: body.password.filter(|p| !p.is_empty()),
        customer_id: Some(customer),
        role: None,
    };
    Ok(Json(users::add(&core, &actor, input).await?))
}

/// The panel team: logins with role admin or staff.
pub async fn team(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Vec<User>>> {
    Ok(Json(users::list_team(&core, &actor).await?))
}

#[derive(Deserialize)]
pub struct NewTeamMember {
    email: String,
    name: String,
    /// `admin` or `staff`.
    role: String,
    /// Absent: the answer carries an invite link instead.
    #[serde(default)]
    password: Option<String>,
}

pub async fn team_create(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(body): Json<NewTeamMember>,
) -> ApiResult<Json<CreatedUser>> {
    let input = NewUser {
        email: body.email,
        name: body.name,
        password: body.password.filter(|p| !p.is_empty()),
        customer_id: None,
        role: Some(PanelRole::parse(&body.role)?),
    };
    Ok(Json(users::add(&core, &actor, input).await?))
}

pub async fn disable(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<User>> {
    Ok(Json(users::set_disabled(&core, &actor, id, true).await?))
}

pub async fn enable(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<User>> {
    Ok(Json(users::set_disabled(&core, &actor, id, false).await?))
}

pub async fn remove(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<User>> {
    Ok(Json(users::remove(&core, &actor, &id.to_string()).await?))
}

#[derive(Deserialize, Default)]
pub struct Reset {
    #[serde(default)]
    password: Option<String>,
}

pub async fn reset_password(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    body: Option<Json<Reset>>,
) -> ApiResult<Json<PasswordReset>> {
    let password = body
        .and_then(|Json(b)| b.password)
        .filter(|p| !p.is_empty());
    Ok(Json(
        users::reset_password(&core, &actor, id, password).await?,
    ))
}

pub async fn totp_reset(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<User>> {
    Ok(Json(users::totp_reset(&core, &actor, id).await?))
}
