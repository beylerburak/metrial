//! Customer databases: list, create, password, delete, export (download) and import (upload).

use axum::{
    Extension, Json,
    body::Body,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;

use super::stream::{BodyReader, dump_body};
use crate::core::{
    Actor, Core, CoreError,
    databases::{
        self, Database, DatabaseCredentials, DatabaseExtension, EngineStatus, ImportDatabase,
        MAX_IMPORT_BYTES, NewDatabase, RemoveDatabase, UpdateDatabase,
        adminer::{self, AdminerLink},
    },
};
use crate::error::{ApiError, ApiResult};
use crate::hosting::database::Engine;

/// Header carrying the database user's password for an import (never in the URL).
const PASSWORD_HEADER: &str = "x-database-password";

pub async fn engines(State(core): State<Core>) -> ApiResult<Json<Vec<EngineStatus>>> {
    Ok(Json(databases::engines(&core).await?))
}

/// All databases across subscriptions (admin overview).
pub async fn list_all(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Vec<Database>>> {
    Ok(Json(crate::core::scoped::databases(&core, &actor).await?))
}

pub async fn list(State(core): State<Core>, Path(id): Path<i64>) -> ApiResult<Json<Vec<Database>>> {
    Ok(Json(databases::list(&core, Some(id)).await?))
}

#[derive(Deserialize)]
pub struct Create {
    engine: Engine,
    name: String,
}

pub async fn create(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(body): Json<Create>,
) -> ApiResult<(StatusCode, Json<DatabaseCredentials>)> {
    let input = NewDatabase {
        subscription_id: id,
        engine: body.engine,
        name: body.name,
    };
    let created = databases::create(&core, &actor, input).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

pub async fn change_password(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<DatabaseCredentials>> {
    Ok(Json(databases::change_password(&core, &actor, id).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateRequest {
    /// Simultaneous connections of the database account (1-500). Admins and staff only.
    connection_limit: Option<i64>,
}

/// `PATCH /databases/:id`: changes the connection limit (admin and staff).
pub async fn update(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(body): Json<UpdateRequest>,
) -> ApiResult<Json<Database>> {
    let input = UpdateDatabase {
        id,
        connection_limit: body.connection_limit,
    };
    Ok(Json(databases::update(&core, &actor, input).await?))
}

#[derive(Deserialize)]
pub struct DeleteRequest {
    /// Must equal the database name.
    confirm: String,
}

pub async fn remove(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(req): Json<DeleteRequest>,
) -> ApiResult<StatusCode> {
    let input = RemoveDatabase {
        id,
        confirm: req.confirm,
    };
    databases::remove(&core, &actor, input).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /databases/:id/export`: the SQL dump as a streamed download.
pub async fn export(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Response> {
    let (database, dump) = databases::export(&core, &actor, id).await?;
    let disposition = format!("attachment; filename=\"{}.sql\"", database.name);
    Ok((
        [
            (
                header::CONTENT_TYPE,
                "application/sql; charset=utf-8".to_string(),
            ),
            (header::CONTENT_DISPOSITION, disposition),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        dump_body(dump),
    )
        .into_response())
}

/// `POST /databases/:id/import`: the raw SQL file as body, the database user's password in
/// `X-Database-Password`.
pub async fn import(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    headers: HeaderMap,
    body: Body,
) -> ApiResult<Json<Database>> {
    let password = headers
        .get(PASSWORD_HEADER)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_string();
    let too_large = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok()?.parse::<u64>().ok())
        .is_some_and(|len| len > MAX_IMPORT_BYTES);
    if too_large {
        return Err(ApiError::BadRequest(format!(
            "the file is larger than {} MB",
            MAX_IMPORT_BYTES / (1024 * 1024)
        )));
    }
    let input = ImportDatabase { id, password };
    let reader = BodyReader::new(body, MAX_IMPORT_BYTES);
    Ok(Json(databases::import(&core, &actor, input, reader).await?))
}

/// `GET /adminer`: whether the shared database web UIs (phpMyAdmin, Adminer) are set up and
/// running on this server.
pub async fn adminer_status() -> Json<adminer::Status> {
    Json(adminer::status())
}

/// Optional body of `POST /databases/:id/adminer`.
#[derive(Default, Deserialize)]
pub struct OpenUi {
    /// The panel user's language (`en`, `tr`); phpMyAdmin opens in it.
    lang: Option<String>,
}

/// `POST /databases/:id/adminer`: a one-time link that logs into the database's web UI
/// (phpMyAdmin for MariaDB/MySQL, Adminer for PostgreSQL) with a temporary account limited to
/// this database. The body (`{"lang": "tr"}`) is optional.
pub async fn adminer_open(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    body: axum::body::Bytes,
) -> ApiResult<Json<AdminerLink>> {
    let input: OpenUi = if body.iter().all(u8::is_ascii_whitespace) {
        OpenUi::default()
    } else {
        serde_json::from_slice(&body)
            .map_err(|e| CoreError::invalid(format!("invalid body: {e}")))?
    };
    let lang = match input.lang.as_deref() {
        Some(l) => l.parse()?,
        None => adminer::Lang::default(),
    };
    Ok(Json(adminer::open(&core, &actor, id, lang).await?))
}

// --- PostgreSQL extensions -------------------------------------------------------------------

/// `GET /databases/:id/extensions`: the allowlisted extensions and their state.
pub async fn extensions(
    State(core): State<Core>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Vec<DatabaseExtension>>> {
    Ok(Json(databases::extensions(&core, id).await?))
}

#[derive(Deserialize)]
pub struct EnableExtension {
    name: String,
}

/// `POST /databases/:id/extensions` `{"name": "vector"}`.
pub async fn extension_enable(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(body): Json<EnableExtension>,
) -> ApiResult<Json<DatabaseExtension>> {
    Ok(Json(
        databases::extension_enable(&core, &actor, id, &body.name).await?,
    ))
}

#[derive(Deserialize)]
pub struct ConfirmFlag {
    #[serde(default)]
    confirm: bool,
}

/// `DELETE /databases/:id/extensions/:name` `{"confirm": true}`.
pub async fn extension_disable(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path((id, name)): Path<(i64, String)>,
    Json(body): Json<ConfirmFlag>,
) -> ApiResult<Json<DatabaseExtension>> {
    if !body.confirm {
        return Err(CoreError::invalid("confirmation required").into());
    }
    Ok(Json(
        databases::extension_disable(&core, &actor, id, &name).await?,
    ))
}
