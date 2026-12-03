use chrono::Utc;
use serde_json::Value;
use sqlx::SqlitePool;
use uuid::Uuid;

use crate::error::AppError;

#[allow(clippy::too_many_arguments)]
pub async fn record_audit(
    pool: &SqlitePool,
    actor_user_id: Option<&str>,
    actor_username: &str,
    action: &str,
    target_type: &str,
    target_id: Option<&str>,
    details: Value,
    ip_address: Option<&str>,
) -> Result<(), AppError> {
    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();
    let details_json = serde_json::to_string(&details).unwrap_or_else(|_| "{}".to_string());

    sqlx::query(
        r#"
        INSERT INTO audit_logs (id, actor_user_id, actor_username, action, target_type, target_id, details_json, ip_address, created_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
        "#,
    )
    .bind(&id)
    .bind(actor_user_id)
    .bind(actor_username)
    .bind(action)
    .bind(target_type)
    .bind(target_id)
    .bind(&details_json)
    .bind(ip_address)
    .bind(&now)
    .execute(pool)
    .await?;

    Ok(())
}
