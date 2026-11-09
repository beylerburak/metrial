//! `GET /api/doctor`: the production readiness report.

use axum::{Json, extract::State};

use crate::core::{Core, doctor};

pub async fn report(State(core): State<Core>) -> Json<doctor::Report> {
    Json(doctor::run(&core).await)
}
