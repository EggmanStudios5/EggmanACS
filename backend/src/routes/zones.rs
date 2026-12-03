use axum::{
    extract::{Path, Query, State},
    http::{Request, StatusCode},
    Json,
};
use chrono::Utc;
use serde::Deserialize;
use serde_json::json;
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

use crate::audit::record_audit;
use crate::auth::extractors::{AuthUser, RequireAdmin, RequireOperatorOrAdmin};
use crate::crypto::generate_random_hex;
use crate::error::AppError;
use crate::middleware::rate_limit::ClientIp;
use crate::models::domain::{
    CreateZoneRequest, CreateZoneRuleRequest, KioskZoneView, OccupancyOverrideRequest,
    UpdateZoneRequest, ZoneAccessRulePublic, ZoneDetailResponse, ZoneMode, ZonePresentMember,
    ZonePublic, ZoneRow,
};
use crate::models::settings::TerminologyConfig;
use crate::services::occupancy::{compute_occupancy, compute_traffic_light};
use crate::services::realtime::{publish_ws, WsEvent, ZoneOccupancyPayload};
use crate::services::schedule::{normalize_days_of_week, validate_hhmm, validate_timezone};
use crate::AppState;

fn validate_zone_name(name: &str) -> Result<String, AppError> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > 80 {
        return Err(AppError::BadRequest(
            "Zone name must be between 1 and 80 characters".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

fn validate_thresholds(warn: i64, full: i64) -> Result<(), AppError> {
    if !(0..=100).contains(&warn) || !(0..=100).contains(&full) {
        return Err(AppError::BadRequest(
            "Threshold percentages must be between 0 and 100".to_string(),
        ));
    }
    if warn > full {
        return Err(AppError::BadRequest(
            "warn_threshold_pct must be <= full_threshold_pct".to_string(),
        ));
    }
    Ok(())
}

pub async fn build_zone_public(pool: &SqlitePool, row: ZoneRow) -> Result<ZonePublic, AppError> {
    let mode = ZoneMode::parse(&row.mode)?;

    let presence_row = sqlx::query("SELECT COUNT(*) AS cnt FROM zone_presence WHERE zone_id = ?1")
        .bind(&row.id)
        .fetch_one(pool)
        .await?;
    let presence_count: i64 = presence_row.try_get("cnt")?;

    let dev_row = sqlx::query("SELECT COUNT(*) AS cnt FROM devices WHERE zone_id = ?1")
        .bind(&row.id)
        .fetch_one(pool)
        .await?;
    let device_count: i64 = dev_row.try_get("cnt")?;

    let current_occupancy = compute_occupancy(presence_count, row.manual_offset);
    let traffic_light = compute_traffic_light(
        current_occupancy,
        row.max_capacity,
        row.warn_threshold_pct,
        row.full_threshold_pct,
    );

    Ok(ZonePublic {
        id: row.id,
        name: row.name,
        description: row.description,
        mode,
        max_capacity: row.max_capacity,
        warn_threshold_pct: row.warn_threshold_pct,
        full_threshold_pct: row.full_threshold_pct,
        manual_offset: row.manual_offset,
        current_occupancy,
        traffic_light,
        device_count,
        kiosk_token: row.kiosk_token,
        is_active: row.is_active == 1,
        created_at: row.created_at,
        updated_at: row.updated_at,
    })
}

pub async fn list_zones(
    _auth: RequireOperatorOrAdmin,
    State(state): State<AppState>,
) -> Result<Json<Vec<ZonePublic>>, AppError> {
    let rows: Vec<ZoneRow> = sqlx::query_as(
        r#"
        SELECT id, name, description, mode, max_capacity, warn_threshold_pct, full_threshold_pct,
               manual_offset, kiosk_token, is_active, created_at, updated_at
        FROM zones
        ORDER BY name ASC
        "#,
    )
    .fetch_all(&state.pool)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        out.push(build_zone_public(&state.pool, row).await?);
    }
    Ok(Json(out))
}

pub async fn create_zone(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Json(payload): Json<CreateZoneRequest>,
) -> Result<(StatusCode, Json<ZonePublic>), AppError> {
    let name = validate_zone_name(&payload.name)?;
    let description = payload
        .description
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    if let Some(cap) = payload.max_capacity {
        if cap < 0 {
            return Err(AppError::BadRequest(
                "max_capacity must be >= 0".to_string(),
            ));
        }
    }

    let warn = payload.warn_threshold_pct.unwrap_or(75);
    let full = payload.full_threshold_pct.unwrap_or(95);
    validate_thresholds(warn, full)?;
    let is_active = payload.is_active.unwrap_or(true);

    let id = Uuid::new_v4().to_string();
    let kiosk_token = generate_random_hex(24);
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        INSERT INTO zones (id, name, description, mode, max_capacity, warn_threshold_pct, full_threshold_pct, manual_offset, kiosk_token, is_active, created_at, updated_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8, ?9, ?10, ?10)
        "#,
    )
    .bind(&id)
    .bind(&name)
    .bind(&description)
    .bind(payload.mode.as_str())
    .bind(payload.max_capacity)
    .bind(warn)
    .bind(full)
    .bind(&kiosk_token)
    .bind(if is_active { 1 } else { 0 })
    .bind(&now)
    .execute(&state.pool)
    .await?;

    record_audit(
        &state.pool,
        Some(&admin.user.id),
        &admin.user.username,
        "zone.created",
        "zone",
        Some(&id),
        json!({ "name": name, "mode": payload.mode }),
        Some(&ip),
    )
    .await?;

    let row: ZoneRow = sqlx::query_as(
        "SELECT id, name, description, mode, max_capacity, warn_threshold_pct, full_threshold_pct, manual_offset, kiosk_token, is_active, created_at, updated_at FROM zones WHERE id = ?1",
    )
    .bind(&id)
    .fetch_one(&state.pool)
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(build_zone_public(&state.pool, row).await?),
    ))
}

async fn fetch_zone_rules(pool: &SqlitePool, zone_id: &str) -> Result<Vec<ZoneAccessRulePublic>, AppError> {
    let rows = sqlx::query(
        r#"
        SELECT r.id, r.zone_id, r.group_id, g.name AS group_name, r.days_of_week,
               r.start_time, r.end_time, r.timezone, r.is_active, r.created_at
        FROM zone_access_rules r
        JOIN groups g ON g.id = r.group_id
        WHERE r.zone_id = ?1
        ORDER BY g.name ASC, r.start_time ASC
        "#,
    )
    .bind(zone_id)
    .fetch_all(pool)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        out.push(ZoneAccessRulePublic {
            id: r.try_get("id")?,
            zone_id: r.try_get("zone_id")?,
            group_id: r.try_get("group_id")?,
            group_name: r.try_get("group_name")?,
            days_of_week: r.try_get("days_of_week")?,
            start_time: r.try_get("start_time")?,
            end_time: r.try_get("end_time")?,
            timezone: r.try_get("timezone")?,
            is_active: r.try_get::<i64, _>("is_active")? == 1,
            created_at: r.try_get("created_at")?,
        });
    }
    Ok(out)
}

pub async fn get_zone_detail(
    _auth: RequireOperatorOrAdmin,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<ZoneDetailResponse>, AppError> {
    let row: ZoneRow = sqlx::query_as(
        "SELECT id, name, description, mode, max_capacity, warn_threshold_pct, full_threshold_pct, manual_offset, kiosk_token, is_active, created_at, updated_at FROM zones WHERE id = ?1",
    )
    .bind(&id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Zone '{id}' not found")))?;

    let settings_row = sqlx::query("SELECT anonymous_capacity_mode FROM app_settings WHERE id = 1")
        .fetch_one(&state.pool)
        .await?;
    let anonymous_mode = settings_row.try_get::<i64, _>("anonymous_capacity_mode")? == 1;

    let present_members = if anonymous_mode {
        Vec::new()
    } else {
        let pres_rows = sqlx::query(
            r#"
            SELECT zp.member_id, m.full_name, zp.entered_at, zp.device_id
            FROM zone_presence zp
            LEFT JOIN members m ON m.id = zp.member_id
            WHERE zp.zone_id = ?1
            ORDER BY zp.entered_at DESC
            "#,
        )
        .bind(&id)
        .fetch_all(&state.pool)
        .await?;

        let mut list = Vec::with_capacity(pres_rows.len());
        for pr in pres_rows {
            list.push(ZonePresentMember {
                member_id: pr.try_get("member_id")?,
                full_name: pr.try_get("full_name")?,
                entered_at: pr.try_get("entered_at")?,
                device_id: pr.try_get("device_id")?,
            });
        }
        list
    };

    let zone = build_zone_public(&state.pool, row).await?;
    let rules = fetch_zone_rules(&state.pool, &id).await?;

    Ok(Json(ZoneDetailResponse {
        zone,
        present_members,
        rules,
        anonymous_mode,
    }))
}

pub async fn update_zone(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    Path(id): Path<String>,
    ClientIp(ip): ClientIp,
    Json(payload): Json<UpdateZoneRequest>,
) -> Result<Json<ZonePublic>, AppError> {
    let existing: ZoneRow = sqlx::query_as(
        "SELECT id, name, description, mode, max_capacity, warn_threshold_pct, full_threshold_pct, manual_offset, kiosk_token, is_active, created_at, updated_at FROM zones WHERE id = ?1",
    )
    .bind(&id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Zone '{id}' not found")))?;

    let new_name = match payload.name {
        Some(n) => validate_zone_name(&n)?,
        None => existing.name,
    };
    let new_desc = match payload.description {
        Some(Some(d)) => {
            let trimmed = d.trim().to_string();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            }
        }
        Some(None) => None,
        None => existing.description,
    };
    let new_mode = match payload.mode {
        Some(m) => m.as_str().to_string(),
        None => existing.mode,
    };
    let new_cap = match payload.max_capacity {
        Some(Some(c)) => {
            if c < 0 {
                return Err(AppError::BadRequest(
                    "max_capacity must be >= 0".to_string(),
                ));
            }
            Some(c)
        }
        Some(None) => None,
        None => existing.max_capacity,
    };
    let new_warn = payload.warn_threshold_pct.unwrap_or(existing.warn_threshold_pct);
    let new_full = payload.full_threshold_pct.unwrap_or(existing.full_threshold_pct);
    validate_thresholds(new_warn, new_full)?;
    let new_active = payload.is_active.unwrap_or(existing.is_active == 1);
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        UPDATE zones
        SET name = ?1, description = ?2, mode = ?3, max_capacity = ?4,
            warn_threshold_pct = ?5, full_threshold_pct = ?6, is_active = ?7, updated_at = ?8
        WHERE id = ?9
        "#,
    )
    .bind(&new_name)
    .bind(&new_desc)
    .bind(&new_mode)
    .bind(new_cap)
    .bind(new_warn)
    .bind(new_full)
    .bind(if new_active { 1 } else { 0 })
    .bind(&now)
    .bind(&id)
    .execute(&state.pool)
    .await?;

    record_audit(
        &state.pool,
        Some(&admin.user.id),
        &admin.user.username,
        "zone.updated",
        "zone",
        Some(&id),
        json!({ "name": new_name, "mode": new_mode, "max_capacity": new_cap }),
        Some(&ip),
    )
    .await?;

    let row: ZoneRow = sqlx::query_as(
        "SELECT id, name, description, mode, max_capacity, warn_threshold_pct, full_threshold_pct, manual_offset, kiosk_token, is_active, created_at, updated_at FROM zones WHERE id = ?1",
    )
    .bind(&id)
    .fetch_one(&state.pool)
    .await?;

    let public = build_zone_public(&state.pool, row).await?;
    publish_ws(
        &state.ws_tx,
        WsEvent::ZoneOccupancyChanged(ZoneOccupancyPayload {
            zone_id: public.id.clone(),
            zone_name: public.name.clone(),
            current_occupancy: public.current_occupancy,
            max_capacity: public.max_capacity,
            status: public.traffic_light,
            updated_at: now,
        }),
    );

    Ok(Json(public))
}

pub async fn delete_zone(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    Path(id): Path<String>,
    ClientIp(ip): ClientIp,
) -> Result<StatusCode, AppError> {
    let existing: ZoneRow = sqlx::query_as(
        "SELECT id, name, description, mode, max_capacity, warn_threshold_pct, full_threshold_pct, manual_offset, kiosk_token, is_active, created_at, updated_at FROM zones WHERE id = ?1",
    )
    .bind(&id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Zone '{id}' not found")))?;

    sqlx::query("DELETE FROM zones WHERE id = ?1")
        .bind(&id)
        .execute(&state.pool)
        .await?;

    record_audit(
        &state.pool,
        Some(&admin.user.id),
        &admin.user.username,
        "zone.deleted",
        "zone",
        Some(&id),
        json!({ "name": existing.name }),
        Some(&ip),
    )
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn occupancy_override(
    RequireOperatorOrAdmin(actor): RequireOperatorOrAdmin,
    State(state): State<AppState>,
    Path(id): Path<String>,
    ClientIp(ip): ClientIp,
    Json(payload): Json<OccupancyOverrideRequest>,
) -> Result<Json<ZonePublic>, AppError> {
    if payload.count < 0 {
        return Err(AppError::BadRequest(
            "Override occupancy count must be >= 0".to_string(),
        ));
    }

    let existing = sqlx::query("SELECT id FROM zones WHERE id = ?1")
        .bind(&id)
        .fetch_optional(&state.pool)
        .await?;
    if existing.is_none() {
        return Err(AppError::NotFound(format!("Zone '{id}' not found")));
    }

    let mut tx = state.pool.begin().await?;
    if payload.clear_presence.unwrap_or(false) {
        sqlx::query("DELETE FROM zone_presence WHERE zone_id = ?1")
            .bind(&id)
            .execute(&mut *tx)
            .await?;
    }

    let pres_row = sqlx::query("SELECT COUNT(*) AS cnt FROM zone_presence WHERE zone_id = ?1")
        .bind(&id)
        .fetch_one(&mut *tx)
        .await?;
    let presence_count: i64 = pres_row.try_get("cnt")?;
    let new_offset = payload.count - presence_count;
    let now = Utc::now().to_rfc3339();

    sqlx::query("UPDATE zones SET manual_offset = ?1, updated_at = ?2 WHERE id = ?3")
        .bind(new_offset)
        .bind(&now)
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    record_audit(
        &state.pool,
        Some(&actor.user.id),
        &actor.user.username,
        "zone.occupancy_overridden",
        "zone",
        Some(&id),
        json!({ "target_count": payload.count, "manual_offset": new_offset, "clear_presence": payload.clear_presence.unwrap_or(false) }),
        Some(&ip),
    )
    .await?;

    let row: ZoneRow = sqlx::query_as(
        "SELECT id, name, description, mode, max_capacity, warn_threshold_pct, full_threshold_pct, manual_offset, kiosk_token, is_active, created_at, updated_at FROM zones WHERE id = ?1",
    )
    .bind(&id)
    .fetch_one(&state.pool)
    .await?;
    let public = build_zone_public(&state.pool, row).await?;

    publish_ws(
        &state.ws_tx,
        WsEvent::ZoneOccupancyChanged(ZoneOccupancyPayload {
            zone_id: public.id.clone(),
            zone_name: public.name.clone(),
            current_occupancy: public.current_occupancy,
            max_capacity: public.max_capacity,
            status: public.traffic_light,
            updated_at: now,
        }),
    );

    Ok(Json(public))
}

pub async fn list_zone_rules(
    _auth: RequireOperatorOrAdmin,
    State(state): State<AppState>,
    Path(zone_id): Path<String>,
) -> Result<Json<Vec<ZoneAccessRulePublic>>, AppError> {
    let exists = sqlx::query("SELECT id FROM zones WHERE id = ?1")
        .bind(&zone_id)
        .fetch_optional(&state.pool)
        .await?;
    if exists.is_none() {
        return Err(AppError::NotFound(format!("Zone '{zone_id}' not found")));
    }
    let rules = fetch_zone_rules(&state.pool, &zone_id).await?;
    Ok(Json(rules))
}

pub async fn create_zone_rule(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    Path(zone_id): Path<String>,
    ClientIp(ip): ClientIp,
    Json(payload): Json<CreateZoneRuleRequest>,
) -> Result<(StatusCode, Json<ZoneAccessRulePublic>), AppError> {
    let zone_exists = sqlx::query("SELECT id FROM zones WHERE id = ?1")
        .bind(&zone_id)
        .fetch_optional(&state.pool)
        .await?;
    if zone_exists.is_none() {
        return Err(AppError::NotFound(format!("Zone '{zone_id}' not found")));
    }

    let group_row = sqlx::query("SELECT id, name FROM groups WHERE id = ?1")
        .bind(&payload.group_id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::BadRequest(format!("Group '{}' does not exist", payload.group_id)))?;
    let group_name: String = group_row.try_get("name")?;

    let days_of_week = normalize_days_of_week(payload.days_of_week.as_deref().unwrap_or("1,2,3,4,5,6,7"))?;
    let start_raw = payload.start_time.as_deref().unwrap_or("00:00").trim();
    let end_raw = payload.end_time.as_deref().unwrap_or("23:59").trim();
    validate_hhmm(start_raw)?;
    validate_hhmm(end_raw)?;
    let tz_raw = payload.timezone.as_deref().unwrap_or("UTC").trim();
    validate_timezone(tz_raw)?;

    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        INSERT INTO zone_access_rules (id, zone_id, group_id, days_of_week, start_time, end_time, timezone, is_active, created_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8)
        "#,
    )
    .bind(&id)
    .bind(&zone_id)
    .bind(&payload.group_id)
    .bind(&days_of_week)
    .bind(start_raw)
    .bind(end_raw)
    .bind(tz_raw)
    .bind(&now)
    .execute(&state.pool)
    .await?;

    record_audit(
        &state.pool,
        Some(&admin.user.id),
        &admin.user.username,
        "zone.rule_created",
        "zone_access_rule",
        Some(&id),
        json!({ "zone_id": zone_id, "group_id": payload.group_id, "days": days_of_week, "window": format!("{start_raw}-{end_raw} {tz_raw}") }),
        Some(&ip),
    )
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(ZoneAccessRulePublic {
            id,
            zone_id,
            group_id: payload.group_id,
            group_name,
            days_of_week,
            start_time: start_raw.to_string(),
            end_time: end_raw.to_string(),
            timezone: tz_raw.to_string(),
            is_active: true,
            created_at: now,
        }),
    ))
}

pub async fn delete_zone_rule(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    Path((zone_id, rule_id)): Path<(String, String)>,
    ClientIp(ip): ClientIp,
) -> Result<StatusCode, AppError> {
    let res = sqlx::query("DELETE FROM zone_access_rules WHERE id = ?1 AND zone_id = ?2")
        .bind(&rule_id)
        .bind(&zone_id)
        .execute(&state.pool)
        .await?;

    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!(
            "Rule '{rule_id}' not found in zone '{zone_id}'"
        )));
    }

    record_audit(
        &state.pool,
        Some(&admin.user.id),
        &admin.user.username,
        "zone.rule_deleted",
        "zone_access_rule",
        Some(&rule_id),
        json!({ "zone_id": zone_id }),
        Some(&ip),
    )
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
pub struct KioskTokenQuery {
    pub token: Option<String>,
}

pub async fn build_kiosk_zone_view(pool: &SqlitePool, row: ZoneRow) -> Result<KioskZoneView, AppError> {
    let settings_row = sqlx::query(
        "SELECT org_name, logo_url, accent_color, terminology_json FROM app_settings WHERE id = 1",
    )
    .fetch_one(pool)
    .await?;

    let org_name: String = settings_row.try_get("org_name")?;
    let logo_url: Option<String> = settings_row.try_get("logo_url")?;
    let accent_color: String = settings_row.try_get("accent_color")?;
    let term_json: String = settings_row.try_get("terminology_json")?;
    let terminology: TerminologyConfig = serde_json::from_str(&term_json)
        .map_err(|e| AppError::Internal(format!("Corrupt terminology_json: {e}")))?;

    let public = build_zone_public(pool, row).await?;

    Ok(KioskZoneView {
        zone_id: public.id,
        zone_name: public.name,
        mode: public.mode,
        current_occupancy: public.current_occupancy,
        max_capacity: public.max_capacity,
        warn_threshold_pct: public.warn_threshold_pct,
        full_threshold_pct: public.full_threshold_pct,
        status: public.traffic_light,
        org_name,
        logo_url,
        accent_color,
        zone_label: terminology.zone_singular,
        updated_at: Utc::now().to_rfc3339(),
    })
}

pub async fn list_kiosk_zones(
    _auth: AuthUser,
    State(state): State<AppState>,
) -> Result<Json<Vec<KioskZoneView>>, AppError> {
    let rows: Vec<ZoneRow> = sqlx::query_as(
        "SELECT id, name, description, mode, max_capacity, warn_threshold_pct, full_threshold_pct, manual_offset, kiosk_token, is_active, created_at, updated_at FROM zones WHERE is_active = 1 ORDER BY name ASC",
    )
    .fetch_all(&state.pool)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        out.push(build_kiosk_zone_view(&state.pool, row).await?);
    }
    Ok(Json(out))
}

pub async fn get_kiosk_zone(
    State(state): State<AppState>,
    Path(zone_id): Path<String>,
    Query(query): Query<KioskTokenQuery>,
    req: Request<axum::body::Body>,
) -> Result<Json<KioskZoneView>, AppError> {
    let (mut parts, _) = req.into_parts();
    let auth_user = AuthUser::from_parts_optional(&mut parts, &state).await?;

    let row: ZoneRow = sqlx::query_as(
        "SELECT id, name, description, mode, max_capacity, warn_threshold_pct, full_threshold_pct, manual_offset, kiosk_token, is_active, created_at, updated_at FROM zones WHERE id = ?1",
    )
    .bind(&zone_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Zone '{zone_id}' not found")))?;

    if auth_user.is_none() {
        let token_matches = query
            .token
            .as_deref()
            .map(|t| t == row.kiosk_token)
            .unwrap_or(false);
        if !token_matches {
            return Err(AppError::Unauthorized);
        }
    }

    Ok(Json(build_kiosk_zone_view(&state.pool, row).await?))
}
