use axum::{extract::State, Json};
use serde::Serialize;
use sqlx::Row;

use crate::error::AppError;
use crate::AppState;

#[derive(Serialize)]
pub struct HealthResponse {
    pub status: &'static str,
    pub version: &'static str,
    pub setup_required: bool,
}

pub async fn health_check(State(state): State<AppState>) -> Result<Json<HealthResponse>, AppError> {
    let row = sqlx::query("SELECT COUNT(*) AS cnt FROM users")
        .fetch_one(&state.pool)
        .await?;
    let user_count: i64 = row.try_get("cnt")?;

    Ok(Json(HealthResponse {
        status: "ok",
        version: env!("CARGO_PKG_VERSION"),
        setup_required: user_count == 0,
    }))
}
