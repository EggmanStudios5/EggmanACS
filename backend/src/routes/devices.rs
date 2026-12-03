use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use chrono::Utc;
use serde_json::json;
use sqlx::Row;
use uuid::Uuid;

use crate::audit::record_audit;
use crate::auth::extractors::{AuthDevice, RequireAdmin, RequireOperatorOrAdmin};
use crate::crypto::{generate_device_token, hash_device_token};
use crate::error::AppError;
use crate::middleware::rate_limit::ClientIp;
use crate::models::device::{
    CreateDeviceRequest, DevicePublic, DeviceRow, DeviceSelfResponse, DeviceZoneSummary,
    ProvisionedDeviceResponse, UpdateDeviceRequest,
};
use crate::AppState;

fn validate_device_name(name: &str) -> Result<String, AppError> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > 80 {
        return Err(AppError::BadRequest(
            "Device name must be between 1 and 80 characters".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

async fn ensure_zone_exists(pool: &sqlx::SqlitePool, zone_id: &str) -> Result<(), AppError> {
    let exists = sqlx::query("SELECT id FROM zones WHERE id = ?1")
        .bind(zone_id)
        .fetch_optional(pool)
        .await?;
    if exists.is_none() {
        return Err(AppError::BadRequest(format!(
            "Referenced zone '{zone_id}' does not exist"
        )));
    }
    Ok(())
}

pub async fn list_devices(
    _auth: RequireOperatorOrAdmin,
    State(state): State<AppState>,
) -> Result<Json<Vec<DevicePublic>>, AppError> {
    let rows: Vec<DeviceRow> = sqlx::query_as(
        r#"
        SELECT id, name, zone_id, role, token_prefix, status, firmware_version, ip_address, last_seen_at, created_at, updated_at
        FROM devices
        ORDER BY created_at DESC
        "#,
    )
    .fetch_all(&state.pool)
    .await?;

    let devices = rows
        .into_iter()
        .map(DevicePublic::try_from)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Json(devices))
}

pub async fn provision_device(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Json(payload): Json<CreateDeviceRequest>,
) -> Result<(StatusCode, Json<ProvisionedDeviceResponse>), AppError> {
    let name = validate_device_name(&payload.name)?;
    if let Some(ref zid) = payload.zone_id {
        ensure_zone_exists(&state.pool, zid).await?;
    }

    let raw_token = generate_device_token();
    let token_hash = hash_device_token(&state.config.device_token_secret, &raw_token)?;
    let token_prefix = raw_token.chars().take(16).collect::<String>();
    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        INSERT INTO devices (id, name, zone_id, role, token_hash, token_prefix, status, created_at, updated_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'active', ?7, ?7)
        "#,
    )
    .bind(&id)
    .bind(&name)
    .bind(&payload.zone_id)
    .bind(payload.role.as_str())
    .bind(&token_hash)
    .bind(&token_prefix)
    .bind(&now)
    .execute(&state.pool)
    .await?;

    let row: DeviceRow = sqlx::query_as(
        r#"
        SELECT id, name, zone_id, role, token_prefix, status, firmware_version, ip_address, last_seen_at, created_at, updated_at
        FROM devices
        WHERE id = ?1
        "#,
    )
    .bind(&id)
    .fetch_one(&state.pool)
    .await?;

    record_audit(
        &state.pool,
        Some(&admin.user.id),
        &admin.user.username,
        "device.provisioned",
        "device",
        Some(&id),
        json!({ "name": name, "role": payload.role, "zone_id": payload.zone_id }),
        Some(&ip),
    )
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(ProvisionedDeviceResponse {
            device: DevicePublic::try_from(row)?,
            device_token: raw_token,
        }),
    ))
}

pub async fn update_device(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    Path(id): Path<String>,
    ClientIp(ip): ClientIp,
    Json(payload): Json<UpdateDeviceRequest>,
) -> Result<Json<DevicePublic>, AppError> {
    let existing: DeviceRow = sqlx::query_as(
        r#"
        SELECT id, name, zone_id, role, token_prefix, status, firmware_version, ip_address, last_seen_at, created_at, updated_at
        FROM devices
        WHERE id = ?1
        "#,
    )
    .bind(&id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Device '{id}' not found")))?;

    let new_name = match payload.name {
        Some(n) => validate_device_name(&n)?,
        None => existing.name,
    };

    let new_zone_id = match payload.zone_id {
        Some(Some(zid)) => {
            ensure_zone_exists(&state.pool, &zid).await?;
            Some(zid)
        }
        Some(None) => None,
        None => existing.zone_id,
    };

    let new_role = match payload.role {
        Some(r) => r.as_str().to_string(),
        None => existing.role,
    };

    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        UPDATE devices
        SET name = ?1, zone_id = ?2, role = ?3, updated_at = ?4
        WHERE id = ?5
        "#,
    )
    .bind(&new_name)
    .bind(&new_zone_id)
    .bind(&new_role)
    .bind(&now)
    .bind(&id)
    .execute(&state.pool)
    .await?;

    let updated: DeviceRow = sqlx::query_as(
        r#"
        SELECT id, name, zone_id, role, token_prefix, status, firmware_version, ip_address, last_seen_at, created_at, updated_at
        FROM devices
        WHERE id = ?1
        "#,
    )
    .bind(&id)
    .fetch_one(&state.pool)
    .await?;

    record_audit(
        &state.pool,
        Some(&admin.user.id),
        &admin.user.username,
        "device.updated",
        "device",
        Some(&id),
        json!({ "name": new_name, "zone_id": new_zone_id, "role": new_role }),
        Some(&ip),
    )
    .await?;

    Ok(Json(DevicePublic::try_from(updated)?))
}

pub async fn revoke_device(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    Path(id): Path<String>,
    ClientIp(ip): ClientIp,
) -> Result<Json<DevicePublic>, AppError> {
    let now = Utc::now().to_rfc3339();
    let result = sqlx::query(
        r#"
        UPDATE devices
        SET status = 'revoked', updated_at = ?1
        WHERE id = ?2
        "#,
    )
    .bind(&now)
    .bind(&id)
    .execute(&state.pool)
    .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("Device '{id}' not found")));
    }

    let updated: DeviceRow = sqlx::query_as(
        r#"
        SELECT id, name, zone_id, role, token_prefix, status, firmware_version, ip_address, last_seen_at, created_at, updated_at
        FROM devices
        WHERE id = ?1
        "#,
    )
    .bind(&id)
    .fetch_one(&state.pool)
    .await?;

    record_audit(
        &state.pool,
        Some(&admin.user.id),
        &admin.user.username,
        "device.revoked",
        "device",
        Some(&id),
        json!({ "name": updated.name }),
        Some(&ip),
    )
    .await?;

    Ok(Json(DevicePublic::try_from(updated)?))
}

pub async fn rotate_device_token(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    Path(id): Path<String>,
    ClientIp(ip): ClientIp,
) -> Result<Json<ProvisionedDeviceResponse>, AppError> {
    let raw_token = generate_device_token();
    let token_hash = hash_device_token(&state.config.device_token_secret, &raw_token)?;
    let token_prefix = raw_token.chars().take(16).collect::<String>();
    let now = Utc::now().to_rfc3339();

    let result = sqlx::query(
        r#"
        UPDATE devices
        SET token_hash = ?1, token_prefix = ?2, status = 'active', updated_at = ?3
        WHERE id = ?4
        "#,
    )
    .bind(&token_hash)
    .bind(&token_prefix)
    .bind(&now)
    .bind(&id)
    .execute(&state.pool)
    .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("Device '{id}' not found")));
    }

    let updated: DeviceRow = sqlx::query_as(
        r#"
        SELECT id, name, zone_id, role, token_prefix, status, firmware_version, ip_address, last_seen_at, created_at, updated_at
        FROM devices
        WHERE id = ?1
        "#,
    )
    .bind(&id)
    .fetch_one(&state.pool)
    .await?;

    record_audit(
        &state.pool,
        Some(&admin.user.id),
        &admin.user.username,
        "device.token_rotated",
        "device",
        Some(&id),
        json!({ "name": updated.name }),
        Some(&ip),
    )
    .await?;

    Ok(Json(ProvisionedDeviceResponse {
        device: DevicePublic::try_from(updated)?,
        device_token: raw_token,
    }))
}

pub async fn device_me(
    AuthDevice { mut device }: AuthDevice,
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
) -> Result<Json<DeviceSelfResponse>, AppError> {
    let fw_version = headers
        .get("x-firmware-version")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 64)
        .map(ToString::to_string);

    let ip_opt = if ip == "unknown" {
        device.ip_address.clone()
    } else {
        Some(ip)
    };
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        UPDATE devices
        SET last_seen_at = ?1,
            firmware_version = COALESCE(?2, firmware_version),
            ip_address = COALESCE(?3, ip_address),
            offline_notified = 0,
            updated_at = ?1
        WHERE id = ?4
        "#,
    )
    .bind(&now)
    .bind(&fw_version)
    .bind(&ip_opt)
    .bind(&device.id)
    .execute(&state.pool)
    .await?;

    device.last_seen_at = Some(now.clone());
    if let Some(fw) = fw_version {
        device.firmware_version = Some(fw);
    }
    device.ip_address = ip_opt;
    device.updated_at = now;

    let zone = if let Some(ref zone_id) = device.zone_id {
        let row = sqlx::query("SELECT id, name, mode, is_active FROM zones WHERE id = ?1")
            .bind(zone_id)
            .fetch_optional(&state.pool)
            .await?;
        if let Some(r) = row {
            Some(DeviceZoneSummary {
                id: r.try_get("id")?,
                name: r.try_get("name")?,
                mode: r.try_get("mode")?,
                is_active: r.try_get::<i64, _>("is_active")? == 1,
            })
        } else {
            None
        }
    } else {
        None
    };

    let settings_row = sqlx::query("SELECT default_debounce_secs FROM app_settings WHERE id = 1")
        .fetch_one(&state.pool)
        .await?;
    let debounce_secs: i64 = settings_row.try_get("default_debounce_secs")?;

    Ok(Json(DeviceSelfResponse {
        device,
        zone,
        debounce_secs,
    }))
}
