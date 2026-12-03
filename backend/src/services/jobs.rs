use chrono::{Duration, Utc};
use serde::Serialize;
use serde_json::json;
use sqlx::{Row, SqlitePool};
use tokio::sync::broadcast;

use crate::error::AppError;
use crate::services::realtime::{publish_ws, DeviceStatusPayload, WsEvent};
use crate::services::webhooks::dispatch_event;

#[derive(Debug, Clone, Serialize)]
pub struct RetentionCleanupResult {
    pub retention_days: i64,
    pub deleted_scan_logs: u64,
    pub deleted_attendance_sessions: u64,
    pub expired_commands: u64,
}

pub async fn run_retention_cleanup(pool: &SqlitePool) -> Result<RetentionCleanupResult, AppError> {
    let settings_row = sqlx::query("SELECT retention_days FROM app_settings WHERE id = 1")
        .fetch_one(pool)
        .await?;
    let retention_days: i64 = settings_row.try_get("retention_days")?;

    let now = Utc::now();
    let now_str = now.to_rfc3339();

    let expired_res = sqlx::query(
        r#"
        UPDATE device_commands
        SET status = 'expired'
        WHERE status = 'pending' AND expires_at IS NOT NULL AND expires_at < ?1
        "#,
    )
    .bind(&now_str)
    .execute(pool)
    .await?;

    let cmd_prune_cutoff = (now - Duration::days(7)).to_rfc3339();
    sqlx::query(
        r#"
        DELETE FROM device_commands
        WHERE status IN ('delivered', 'expired') AND created_at < ?1
        "#,
    )
    .bind(&cmd_prune_cutoff)
    .execute(pool)
    .await?;

    let mut deleted_scan_logs = 0;
    let mut deleted_attendance_sessions = 0;

    if retention_days > 0 {
        let cutoff = (now - Duration::days(retention_days)).to_rfc3339();
        let scan_res = sqlx::query("DELETE FROM scan_logs WHERE scanned_at < ?1")
            .bind(&cutoff)
            .execute(pool)
            .await?;
        deleted_scan_logs = scan_res.rows_affected();

        let att_res = sqlx::query(
            "DELETE FROM attendance_sessions WHERE clock_out_at IS NOT NULL AND clock_out_at < ?1",
        )
        .bind(&cutoff)
        .execute(pool)
        .await?;
        deleted_attendance_sessions = att_res.rows_affected();
    }

    Ok(RetentionCleanupResult {
        retention_days,
        deleted_scan_logs,
        deleted_attendance_sessions,
        expired_commands: expired_res.rows_affected(),
    })
}

pub async fn check_offline_devices(
    pool: &SqlitePool,
    http_client: &reqwest::Client,
    ws_tx: &broadcast::Sender<WsEvent>,
    offline_after_secs: i64,
) -> Result<usize, AppError> {
    let cutoff = (Utc::now() - Duration::seconds(offline_after_secs.max(10))).to_rfc3339();

    let rows = sqlx::query(
        r#"
        SELECT id, name, zone_id, last_seen_at
        FROM devices
        WHERE status = 'active'
          AND offline_notified = 0
          AND last_seen_at IS NOT NULL
          AND last_seen_at < ?1
        "#,
    )
    .bind(&cutoff)
    .fetch_all(pool)
    .await?;

    let mut count = 0usize;
    for row in rows {
        let device_id: String = row.try_get("id")?;
        let device_name: String = row.try_get("name")?;
        let zone_id: Option<String> = row.try_get("zone_id")?;
        let last_seen_at: Option<String> = row.try_get("last_seen_at")?;

        sqlx::query("UPDATE devices SET offline_notified = 1 WHERE id = ?1")
            .bind(&device_id)
            .execute(pool)
            .await?;

        publish_ws(
            ws_tx,
            WsEvent::DeviceStatusChanged(DeviceStatusPayload {
                device_id: device_id.clone(),
                device_name: device_name.clone(),
                online: false,
                last_seen_at: last_seen_at.clone(),
            }),
        );

        dispatch_event(
            pool.clone(),
            http_client.clone(),
            "device.offline".to_string(),
            json!({
                "device_id": device_id,
                "device_name": device_name,
                "zone_id": zone_id,
                "last_seen_at": last_seen_at
            }),
        );

        count += 1;
    }

    Ok(count)
}
