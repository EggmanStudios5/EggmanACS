use chrono::Utc;
use serde_json::{json, Value};
use sqlx::SqlitePool;

use crate::crypto::sign_webhook_payload;
use crate::error::AppError;
use crate::models::domain::WebhookRow;

pub const VALID_WEBHOOK_EVENTS: &[&str] = &[
    "scan.granted",
    "scan.denied",
    "zone.capacity_reached",
    "device.offline",
    "webhook.test",
];

#[derive(Debug, Clone, serde::Serialize)]
pub struct WebhookDeliveryResult {
    pub webhook_id: String,
    pub status_code: Option<i64>,
    pub error: Option<String>,
}

pub fn validate_webhook_events(events: &[String]) -> Result<Vec<String>, AppError> {
    if events.is_empty() {
        return Err(AppError::BadRequest(
            "Webhook must subscribe to at least one event".to_string(),
        ));
    }

    let mut clean = Vec::new();
    for ev in events {
        let trimmed = ev.trim();
        if !VALID_WEBHOOK_EVENTS.contains(&trimmed) {
            return Err(AppError::BadRequest(format!(
                "Unsupported webhook event '{trimmed}'; valid events: {}",
                VALID_WEBHOOK_EVENTS.join(", ")
            )));
        }
        if !clean.iter().any(|e| e == trimmed) {
            clean.push(trimmed.to_string());
        }
    }
    Ok(clean)
}

pub async fn deliver_single_webhook(
    pool: &SqlitePool,
    client: &reqwest::Client,
    webhook: &WebhookRow,
    event_type: &str,
    payload: &Value,
) -> WebhookDeliveryResult {
    let now = Utc::now();
    let timestamp_secs = now.timestamp();
    let envelope = json!({
        "event": event_type,
        "timestamp": now.to_rfc3339(),
        "data": payload
    });

    let body_bytes = match serde_json::to_vec(&envelope) {
        Ok(b) => b,
        Err(e) => {
            let err_msg = format!("Failed to serialize webhook body: {e}");
            let _ = update_webhook_status(pool, &webhook.id, None, Some(&err_msg)).await;
            return WebhookDeliveryResult {
                webhook_id: webhook.id.clone(),
                status_code: None,
                error: Some(err_msg),
            };
        }
    };

    let signature = match sign_webhook_payload(&webhook.secret, timestamp_secs, &body_bytes) {
        Ok(sig) => sig,
        Err(e) => {
            let err_msg = format!("Failed to sign webhook body: {e}");
            let _ = update_webhook_status(pool, &webhook.id, None, Some(&err_msg)).await;
            return WebhookDeliveryResult {
                webhook_id: webhook.id.clone(),
                status_code: None,
                error: Some(err_msg),
            };
        }
    };

    let response = client
        .post(&webhook.url)
        .header("Content-Type", "application/json")
        .header("X-Eggman-Event", event_type)
        .header("X-Eggman-Timestamp", timestamp_secs.to_string())
        .header("X-Eggman-Signature", format!("sha256={signature}"))
        .body(body_bytes)
        .send()
        .await;

    match response {
        Ok(resp) => {
            let status = i64::from(resp.status().as_u16());
            let err_msg = if resp.status().is_success() {
                None
            } else {
                Some(format!("Remote server returned HTTP {status}"))
            };
            let _ = update_webhook_status(pool, &webhook.id, Some(status), err_msg.as_deref()).await;
            WebhookDeliveryResult {
                webhook_id: webhook.id.clone(),
                status_code: Some(status),
                error: err_msg,
            }
        }
        Err(err) => {
            let err_msg = format!("HTTP delivery error: {err}");
            let _ = update_webhook_status(pool, &webhook.id, None, Some(&err_msg)).await;
            WebhookDeliveryResult {
                webhook_id: webhook.id.clone(),
                status_code: None,
                error: Some(err_msg),
            }
        }
    }
}

async fn update_webhook_status(
    pool: &SqlitePool,
    webhook_id: &str,
    status_code: Option<i64>,
    last_error: Option<&str>,
) -> Result<(), AppError> {
    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        UPDATE webhooks
        SET last_status_code = ?1,
            last_triggered_at = ?2,
            last_error = ?3,
            updated_at = ?2
        WHERE id = ?4
        "#,
    )
    .bind(status_code)
    .bind(&now)
    .bind(last_error)
    .bind(webhook_id)
    .execute(pool)
    .await?;
    Ok(())
}

pub fn dispatch_event(
    pool: SqlitePool,
    client: reqwest::Client,
    event_type: String,
    payload: Value,
) {
    tokio::spawn(async move {
        let rows: Result<Vec<WebhookRow>, sqlx::Error> = sqlx::query_as(
            r#"
            SELECT id, name, url, secret, events_json, is_active, last_status_code, last_triggered_at, last_error, created_at, updated_at
            FROM webhooks
            WHERE is_active = 1
            "#,
        )
        .fetch_all(&pool)
        .await;

        let Ok(webhooks) = rows else {
            tracing::warn!("Failed to query active webhooks");
            return;
        };

        for wh in webhooks {
            let subscribed: Vec<String> =
                serde_json::from_str(&wh.events_json).unwrap_or_default();
            if subscribed.iter().any(|e| e == &event_type) {
                let pool_clone = pool.clone();
                let client_clone = client.clone();
                let event_clone = event_type.clone();
                let payload_clone = payload.clone();
                tokio::spawn(async move {
                    deliver_single_webhook(
                        &pool_clone,
                        &client_clone,
                        &wh,
                        &event_clone,
                        &payload_clone,
                    )
                    .await;
                });
            }
        }
    });
}
