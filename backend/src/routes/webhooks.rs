use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use chrono::Utc;
use serde_json::json;
use url::Url;
use uuid::Uuid;

use crate::audit::record_audit;
use crate::auth::extractors::RequireAdmin;
use crate::crypto::generate_random_hex;
use crate::error::AppError;
use crate::middleware::rate_limit::ClientIp;
use crate::models::domain::{
    CreateWebhookRequest, CreatedWebhookResponse, UpdateWebhookRequest, WebhookPublic, WebhookRow,
};
use crate::services::webhooks::{
    deliver_single_webhook, validate_webhook_events, WebhookDeliveryResult,
};
use crate::AppState;

fn validate_webhook_name(name: &str) -> Result<String, AppError> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > 80 {
        return Err(AppError::BadRequest(
            "Webhook name must be between 1 and 80 characters".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

fn validate_webhook_url(raw: &str) -> Result<String, AppError> {
    let trimmed = raw.trim();
    let parsed = Url::parse(trimmed)
        .map_err(|_| AppError::BadRequest("Webhook url must be a valid http(s) URL".to_string()))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(AppError::BadRequest(
            "Webhook url scheme must be http or https".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

pub async fn list_webhooks(
    _admin: RequireAdmin,
    State(state): State<AppState>,
) -> Result<Json<Vec<WebhookPublic>>, AppError> {
    let rows: Vec<WebhookRow> = sqlx::query_as(
        r#"
        SELECT id, name, url, secret, events_json, is_active, last_status_code, last_triggered_at, last_error, created_at, updated_at
        FROM webhooks
        ORDER BY created_at DESC
        "#,
    )
    .fetch_all(&state.pool)
    .await?;

    let out = rows
        .into_iter()
        .map(WebhookPublic::try_from)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Json(out))
}

pub async fn create_webhook(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Json(payload): Json<CreateWebhookRequest>,
) -> Result<(StatusCode, Json<CreatedWebhookResponse>), AppError> {
    let name = validate_webhook_name(&payload.name)?;
    let url = validate_webhook_url(&payload.url)?;
    let events = validate_webhook_events(&payload.events)?;
    let events_json = serde_json::to_string(&events)
        .map_err(|e| AppError::Internal(format!("Serialize events failed: {e}")))?;

    let secret = match payload.secret {
        Some(s) if !s.trim().is_empty() => {
            let trimmed = s.trim();
            if trimmed.len() < 16 {
                return Err(AppError::BadRequest(
                    "Webhook secret must be at least 16 characters".to_string(),
                ));
            }
            trimmed.to_string()
        }
        _ => format!("whsec_{}", generate_random_hex(24)),
    };

    let is_active = payload.is_active.unwrap_or(true);
    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        INSERT INTO webhooks (id, name, url, secret, events_json, is_active, created_at, updated_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)
        "#,
    )
    .bind(&id)
    .bind(&name)
    .bind(&url)
    .bind(&secret)
    .bind(&events_json)
    .bind(if is_active { 1 } else { 0 })
    .bind(&now)
    .execute(&state.pool)
    .await?;

    let row: WebhookRow = sqlx::query_as(
        "SELECT id, name, url, secret, events_json, is_active, last_status_code, last_triggered_at, last_error, created_at, updated_at FROM webhooks WHERE id = ?1",
    )
    .bind(&id)
    .fetch_one(&state.pool)
    .await?;

    record_audit(
        &state.pool,
        Some(&admin.user.id),
        &admin.user.username,
        "webhook.created",
        "webhook",
        Some(&id),
        json!({ "name": name, "events": events }),
        Some(&ip),
    )
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(CreatedWebhookResponse {
            webhook: WebhookPublic::try_from(row)?,
            secret,
        }),
    ))
}

pub async fn update_webhook(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    Path(id): Path<String>,
    ClientIp(ip): ClientIp,
    Json(payload): Json<UpdateWebhookRequest>,
) -> Result<Json<WebhookPublic>, AppError> {
    let existing: WebhookRow = sqlx::query_as(
        "SELECT id, name, url, secret, events_json, is_active, last_status_code, last_triggered_at, last_error, created_at, updated_at FROM webhooks WHERE id = ?1",
    )
    .bind(&id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Webhook '{id}' not found")))?;

    let new_name = match payload.name {
        Some(n) => validate_webhook_name(&n)?,
        None => existing.name,
    };
    let new_url = match payload.url {
        Some(u) => validate_webhook_url(&u)?,
        None => existing.url,
    };
    let new_events_json = match payload.events {
        Some(ev) => {
            let valid = validate_webhook_events(&ev)?;
            serde_json::to_string(&valid)
                .map_err(|e| AppError::Internal(format!("Serialize events failed: {e}")))?
        }
        None => existing.events_json,
    };
    let new_active = payload.is_active.unwrap_or(existing.is_active == 1);
    let new_secret = if payload.rotate_secret.unwrap_or(false) {
        format!("whsec_{}", generate_random_hex(24))
    } else {
        existing.secret
    };
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        UPDATE webhooks
        SET name = ?1, url = ?2, secret = ?3, events_json = ?4, is_active = ?5, updated_at = ?6
        WHERE id = ?7
        "#,
    )
    .bind(&new_name)
    .bind(&new_url)
    .bind(&new_secret)
    .bind(&new_events_json)
    .bind(if new_active { 1 } else { 0 })
    .bind(&now)
    .bind(&id)
    .execute(&state.pool)
    .await?;

    let updated: WebhookRow = sqlx::query_as(
        "SELECT id, name, url, secret, events_json, is_active, last_status_code, last_triggered_at, last_error, created_at, updated_at FROM webhooks WHERE id = ?1",
    )
    .bind(&id)
    .fetch_one(&state.pool)
    .await?;

    record_audit(
        &state.pool,
        Some(&admin.user.id),
        &admin.user.username,
        "webhook.updated",
        "webhook",
        Some(&id),
        json!({ "name": new_name, "is_active": new_active }),
        Some(&ip),
    )
    .await?;

    Ok(Json(WebhookPublic::try_from(updated)?))
}

pub async fn delete_webhook(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    Path(id): Path<String>,
    ClientIp(ip): ClientIp,
) -> Result<StatusCode, AppError> {
    let existing: WebhookRow = sqlx::query_as(
        "SELECT id, name, url, secret, events_json, is_active, last_status_code, last_triggered_at, last_error, created_at, updated_at FROM webhooks WHERE id = ?1",
    )
    .bind(&id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Webhook '{id}' not found")))?;

    sqlx::query("DELETE FROM webhooks WHERE id = ?1")
        .bind(&id)
        .execute(&state.pool)
        .await?;

    record_audit(
        &state.pool,
        Some(&admin.user.id),
        &admin.user.username,
        "webhook.deleted",
        "webhook",
        Some(&id),
        json!({ "name": existing.name }),
        Some(&ip),
    )
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn test_webhook(
    _admin: RequireAdmin,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<WebhookDeliveryResult>, AppError> {
    let row: WebhookRow = sqlx::query_as(
        "SELECT id, name, url, secret, events_json, is_active, last_status_code, last_triggered_at, last_error, created_at, updated_at FROM webhooks WHERE id = ?1",
    )
    .bind(&id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Webhook '{id}' not found")))?;

    let result = deliver_single_webhook(
        &state.pool,
        &state.http_client,
        &row,
        "webhook.test",
        &json!({ "message": "Eggman Access webhook test ping", "webhook_id": row.id }),
    )
    .await;

    Ok(Json(result))
}
