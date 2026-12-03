use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use chrono::{DateTime, Duration, Utc};
use serde_json::json;
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

use crate::audit::record_audit;
use crate::auth::extractors::{AuthDevice, RequireOperatorOrAdmin};
use crate::crypto::{hash_uid, mask_uid, normalize_uid};
use crate::error::AppError;
use crate::middleware::rate_limit::ClientIp;
use crate::models::device::{DevicePublic, DeviceRole};
use crate::models::domain::{
    DeviceAllowlistResponse, DeviceBatchItemResult, DeviceBatchScanRequest,
    DeviceBatchScanResponse, DeviceCommandOut, DeviceHeartbeatRequest, DeviceHeartbeatResponse,
    DeviceScanRequest, DeviceScanResponse, EnrollModeRequest, EnrollModeResponse,
    RelayPulseRequest, ZoneAccessRuleRow, ZoneMode, ZoneRow,
};
use crate::services::occupancy::{compute_occupancy, compute_traffic_light, TrafficLight};
use crate::services::realtime::{
    publish_ws, EnrollmentCapturePayload, ScanBroadcastPayload, WsEvent, ZoneOccupancyPayload,
};
use crate::services::schedule::is_within_schedule;
use crate::services::webhooks::dispatch_event;
use crate::AppState;

struct CardMemberLookup {
    member_id: String,
    member_name: String,
    member_status: String,
    card_is_active: i64,
    card_expires_at: Option<String>,
}

async fn lookup_card_and_member(
    pool: &SqlitePool,
    uid_hash: &str,
) -> Result<Option<CardMemberLookup>, AppError> {
    let row = sqlx::query(
        r#"
        SELECT c.is_active AS card_is_active,
               c.expires_at AS card_expires_at,
               m.id AS member_id,
               m.full_name AS member_name,
               m.status AS member_status
        FROM cards c
        JOIN members m ON m.id = c.member_id
        WHERE c.uid_hash = ?1
        "#,
    )
    .bind(uid_hash)
    .fetch_optional(pool)
    .await?;

    let Some(r) = row else {
        return Ok(None);
    };

    Ok(Some(CardMemberLookup {
        member_id: r.try_get("member_id")?,
        member_name: r.try_get("member_name")?,
        member_status: r.try_get("member_status")?,
        card_is_active: r.try_get("card_is_active")?,
        card_expires_at: r.try_get("card_expires_at")?,
    }))
}

async fn process_single_scan(
    state: &AppState,
    device: &DevicePublic,
    raw_uid: &str,
    scanned_at: Option<&str>,
    is_offline_sync: bool,
) -> Result<DeviceScanResponse, AppError> {
    let normalized_uid = normalize_uid(raw_uid)?;
    let uid_hash = hash_uid(&state.config.uid_hmac_secret, &normalized_uid)?;
    let uid_masked = mask_uid(&normalized_uid);

    let scan_dt: DateTime<Utc> = match scanned_at {
        Some(ts) if !ts.trim().is_empty() => DateTime::parse_from_rfc3339(ts.trim())
            .map(|d| d.with_timezone(&Utc))
            .map_err(|_| AppError::BadRequest("scanned_at must be valid RFC3339".to_string()))?,
        _ => Utc::now(),
    };
    let scan_dt_str = scan_dt.to_rfc3339();
    let now_str = Utc::now().to_rfc3339();

    // Update device last_seen_at
    sqlx::query("UPDATE devices SET last_seen_at = ?1, offline_notified = 0, updated_at = ?1 WHERE id = ?2")
        .bind(&now_str)
        .bind(&device.id)
        .execute(&state.pool)
        .await?;

    // 1. Check Tap-to-Enroll mode for live scans
    if !is_offline_sync {
        if let Some(_session) = state.enrollment.take_if_active(&device.id) {
            let log_id = Uuid::new_v4().to_string();
            sqlx::query(
                r#"
                INSERT INTO scan_logs (id, zone_id, device_id, member_id, uid_hash, action, result, reason, is_offline_sync, scanned_at, created_at)
                VALUES (?1, ?2, ?3, NULL, ?4, 'enroll_capture', 'granted', 'enrollment_mode', 0, ?5, ?6)
                "#,
            )
            .bind(&log_id)
            .bind(&device.zone_id)
            .bind(&device.id)
            .bind(&uid_hash)
            .bind(&scan_dt_str)
            .bind(&now_str)
            .execute(&state.pool)
            .await?;

            publish_ws(
                &state.ws_tx,
                WsEvent::EnrollmentCaptured(EnrollmentCapturePayload {
                    device_id: device.id.clone(),
                    uid: normalized_uid,
                    uid_masked,
                    captured_at: now_str,
                }),
            );

            return Ok(DeviceScanResponse {
                decision: "enroll_captured".to_string(),
                action: "enroll_capture".to_string(),
                reason: Some("enrollment_mode".to_string()),
                relay_ms: 0,
                current_occupancy: None,
                max_capacity: None,
                occupancy_status: None,
                enroll_captured: true,
            });
        }
    }

    // 2. Load global settings
    let settings_row = sqlx::query(
        "SELECT anonymous_capacity_mode, default_debounce_secs FROM app_settings WHERE id = 1",
    )
    .fetch_one(&state.pool)
    .await?;
    let anonymous_mode = settings_row.try_get::<i64, _>("anonymous_capacity_mode")? == 1;
    let debounce_secs: i64 = settings_row.try_get("default_debounce_secs")?;

    // 3. Server-side debounce on live scans
    if !is_offline_sync && debounce_secs > 0 {
        let cutoff = (scan_dt - Duration::seconds(debounce_secs)).to_rfc3339();
        let recent = sqlx::query(
            r#"
            SELECT id FROM scan_logs
            WHERE device_id = ?1 AND uid_hash = ?2 AND action != 'enroll_capture' AND scanned_at >= ?3
            LIMIT 1
            "#,
        )
        .bind(&device.id)
        .bind(&uid_hash)
        .bind(&cutoff)
        .fetch_optional(&state.pool)
        .await?;

        if recent.is_some() {
            return Ok(DeviceScanResponse {
                decision: "debounced".to_string(),
                action: "ignored".to_string(),
                reason: Some("debounced".to_string()),
                relay_ms: 0,
                current_occupancy: None,
                max_capacity: None,
                occupancy_status: None,
                enroll_captured: false,
            });
        }
    }

    // 4. Verify assigned zone
    let Some(ref zone_id) = device.zone_id else {
        let log_id = Uuid::new_v4().to_string();
        sqlx::query(
            r#"
            INSERT INTO scan_logs (id, zone_id, device_id, member_id, uid_hash, action, result, reason, is_offline_sync, scanned_at, created_at)
            VALUES (?1, NULL, ?2, NULL, ?3, 'access_deny', 'denied', 'device_unassigned', ?4, ?5, ?6)
            "#,
        )
        .bind(&log_id)
        .bind(&device.id)
        .bind(&uid_hash)
        .bind(if is_offline_sync { 1 } else { 0 })
        .bind(&scan_dt_str)
        .bind(&now_str)
        .execute(&state.pool)
        .await?;

        return Ok(DeviceScanResponse {
            decision: "deny".to_string(),
            action: "access_deny".to_string(),
            reason: Some("device_unassigned".to_string()),
            relay_ms: 0,
            current_occupancy: None,
            max_capacity: None,
            occupancy_status: None,
            enroll_captured: false,
        });
    };

    let zone_row: Option<ZoneRow> = sqlx::query_as(
        "SELECT id, name, description, mode, max_capacity, warn_threshold_pct, full_threshold_pct, manual_offset, kiosk_token, is_active, created_at, updated_at FROM zones WHERE id = ?1",
    )
    .bind(zone_id)
    .fetch_optional(&state.pool)
    .await?;

    let Some(zone) = zone_row else {
        return Err(AppError::Internal("Device references missing zone".to_string()));
    };

    if zone.is_active != 1 {
        let log_id = Uuid::new_v4().to_string();
        sqlx::query(
            r#"
            INSERT INTO scan_logs (id, zone_id, device_id, member_id, uid_hash, action, result, reason, is_offline_sync, scanned_at, created_at)
            VALUES (?1, ?2, ?3, NULL, ?4, 'access_deny', 'denied', 'zone_inactive', ?5, ?6, ?7)
            "#,
        )
        .bind(&log_id)
        .bind(&zone.id)
        .bind(&device.id)
        .bind(&uid_hash)
        .bind(if is_offline_sync { 1 } else { 0 })
        .bind(&scan_dt_str)
        .bind(&now_str)
        .execute(&state.pool)
        .await?;

        return Ok(DeviceScanResponse {
            decision: "deny".to_string(),
            action: "access_deny".to_string(),
            reason: Some("zone_inactive".to_string()),
            relay_ms: 0,
            current_occupancy: None,
            max_capacity: zone.max_capacity,
            occupancy_status: None,
            enroll_captured: false,
        });
    }

    let zone_mode = ZoneMode::parse(&zone.mode)?;

    // 5. Card & Member validity
    let lookup = lookup_card_and_member(&state.pool, &uid_hash).await?;
    let mut deny_reason: Option<String> = None;
    let mut resolved_member_id: Option<String> = None;
    let mut resolved_member_name: Option<String> = None;

    match lookup {
        None => {
            deny_reason = Some("unknown_card".to_string());
        }
        Some(ref cm) => {
            resolved_member_id = Some(cm.member_id.clone());
            resolved_member_name = Some(cm.member_name.clone());
            if cm.card_is_active != 1 {
                deny_reason = Some("card_revoked".to_string());
            } else if let Some(ref exp) = cm.card_expires_at {
                if let Ok(exp_dt) = DateTime::parse_from_rfc3339(exp) {
                    if exp_dt.with_timezone(&Utc) < scan_dt {
                        deny_reason = Some("card_expired".to_string());
                    }
                }
            }
            if deny_reason.is_none() && cm.member_status != "active" {
                deny_reason = Some("member_suspended".to_string());
            }
        }
    }

    let mut action = "access_deny".to_string();
    let mut result = "denied".to_string();
    let mut relay_ms = 0u32;
    let mut current_occupancy: Option<i64> = None;
    let mut occupancy_status: Option<TrafficLight> = None;

    if deny_reason.is_none() {
        let member_id = resolved_member_id.as_deref().unwrap_or("");

        match zone_mode {
            ZoneMode::Occupancy => {
                let is_present = sqlx::query(
                    "SELECT 1 FROM zone_presence WHERE zone_id = ?1 AND uid_hash = ?2",
                )
                .bind(&zone.id)
                .bind(&uid_hash)
                .fetch_optional(&state.pool)
                .await?
                .is_some();

                let want_entry = match device.role {
                    DeviceRole::In => true,
                    DeviceRole::Out => false,
                    DeviceRole::Toggle | DeviceRole::Door => !is_present,
                };

                let pres_row = sqlx::query(
                    "SELECT COUNT(*) AS cnt FROM zone_presence WHERE zone_id = ?1",
                )
                .bind(&zone.id)
                .fetch_one(&state.pool)
                .await?;
                let pres_count: i64 = pres_row.try_get("cnt")?;
                let before_occ = compute_occupancy(pres_count, zone.manual_offset);

                if want_entry {
                    if !is_present {
                        if let Some(max_cap) = zone.max_capacity {
                            if before_occ >= max_cap {
                                deny_reason = Some("zone_at_capacity".to_string());
                                action = "access_deny".to_string();
                                result = "denied".to_string();
                            }
                        }
                        if deny_reason.is_none() {
                            let stored_member_id = if anonymous_mode {
                                None
                            } else {
                                resolved_member_id.as_deref()
                            };
                            sqlx::query(
                                "INSERT OR IGNORE INTO zone_presence (zone_id, uid_hash, member_id, entered_at, device_id) VALUES (?1, ?2, ?3, ?4, ?5)",
                            )
                            .bind(&zone.id)
                            .bind(&uid_hash)
                            .bind(stored_member_id)
                            .bind(&scan_dt_str)
                            .bind(&device.id)
                            .execute(&state.pool)
                            .await?;
                            action = "entry".to_string();
                            result = "granted".to_string();
                        }
                    } else {
                        // Already inside on an IN-only reader
                        action = "entry".to_string();
                        result = "granted".to_string();
                    }
                } else {
                    sqlx::query("DELETE FROM zone_presence WHERE zone_id = ?1 AND uid_hash = ?2")
                        .bind(&zone.id)
                        .bind(&uid_hash)
                        .execute(&state.pool)
                        .await?;
                    action = "exit".to_string();
                    result = "granted".to_string();
                }

                let after_row = sqlx::query(
                    "SELECT COUNT(*) AS cnt FROM zone_presence WHERE zone_id = ?1",
                )
                .bind(&zone.id)
                .fetch_one(&state.pool)
                .await?;
                let after_count: i64 = after_row.try_get("cnt")?;
                let after_occ = compute_occupancy(after_count, zone.manual_offset);
                let light = compute_traffic_light(
                    after_occ,
                    zone.max_capacity,
                    zone.warn_threshold_pct,
                    zone.full_threshold_pct,
                );
                current_occupancy = Some(after_occ);
                occupancy_status = Some(light);

                publish_ws(
                    &state.ws_tx,
                    WsEvent::ZoneOccupancyChanged(ZoneOccupancyPayload {
                        zone_id: zone.id.clone(),
                        zone_name: zone.name.clone(),
                        current_occupancy: after_occ,
                        max_capacity: zone.max_capacity,
                        status: light,
                        updated_at: now_str.clone(),
                    }),
                );

                if !is_offline_sync && result == "granted" {
                    if let Some(max_cap) = zone.max_capacity {
                        if after_occ >= max_cap && before_occ < max_cap {
                            dispatch_event(
                                state.pool.clone(),
                                state.http_client.clone(),
                                "zone.capacity_reached".to_string(),
                                json!({
                                    "zone_id": zone.id,
                                    "zone_name": zone.name,
                                    "current_occupancy": after_occ,
                                    "max_capacity": max_cap
                                }),
                            );
                        }
                    }
                }
            }
            ZoneMode::Attendance => {
                let open_session = sqlx::query(
                    r#"
                    SELECT id, clock_in_at FROM attendance_sessions
                    WHERE zone_id = ?1 AND uid_hash = ?2 AND clock_out_at IS NULL
                    ORDER BY clock_in_at DESC
                    LIMIT 1
                    "#,
                )
                .bind(&zone.id)
                .bind(&uid_hash)
                .fetch_optional(&state.pool)
                .await?;

                let want_clock_in = match device.role {
                    DeviceRole::In => true,
                    DeviceRole::Out => false,
                    DeviceRole::Toggle | DeviceRole::Door => open_session.is_none(),
                };

                if want_clock_in {
                    if open_session.is_some() {
                        deny_reason = Some("already_clocked_in".to_string());
                    } else {
                        let sess_id = Uuid::new_v4().to_string();
                        let work_date = scan_dt.format("%Y-%m-%d").to_string();
                        sqlx::query(
                            r#"
                            INSERT INTO attendance_sessions (id, zone_id, member_id, uid_hash, clock_in_at, in_device_id, work_date)
                            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                            "#,
                        )
                        .bind(&sess_id)
                        .bind(&zone.id)
                        .bind(resolved_member_id.as_deref())
                        .bind(&uid_hash)
                        .bind(&scan_dt_str)
                        .bind(&device.id)
                        .bind(&work_date)
                        .execute(&state.pool)
                        .await?;
                        action = "clock_in".to_string();
                        result = "granted".to_string();
                    }
                } else if let Some(sess) = open_session {
                    let sess_id: String = sess.try_get("id")?;
                    let clock_in_str: String = sess.try_get("clock_in_at")?;
                    let duration_secs = DateTime::parse_from_rfc3339(&clock_in_str)
                        .map(|cin| (scan_dt - cin.with_timezone(&Utc)).num_seconds().max(0))
                        .unwrap_or(0);

                    sqlx::query(
                        r#"
                        UPDATE attendance_sessions
                        SET clock_out_at = ?1, duration_seconds = ?2, out_device_id = ?3
                        WHERE id = ?4
                        "#,
                    )
                    .bind(&scan_dt_str)
                    .bind(duration_secs)
                    .bind(&device.id)
                    .bind(&sess_id)
                    .execute(&state.pool)
                    .await?;
                    action = "clock_out".to_string();
                    result = "granted".to_string();
                } else {
                    deny_reason = Some("not_clocked_in".to_string());
                }
            }
            ZoneMode::AccessControl => {
                let rules: Vec<ZoneAccessRuleRow> = sqlx::query_as(
                    r#"
                    SELECT r.id, r.zone_id, r.group_id, r.days_of_week, r.start_time, r.end_time, r.timezone, r.is_active, r.created_at
                    FROM zone_access_rules r
                    JOIN member_groups mg ON mg.group_id = r.group_id
                    WHERE r.zone_id = ?1 AND r.is_active = 1 AND mg.member_id = ?2
                    "#,
                )
                .bind(&zone.id)
                .bind(member_id)
                .fetch_all(&state.pool)
                .await?;

                if rules.is_empty() {
                    deny_reason = Some("no_access_rule".to_string());
                } else {
                    let mut granted_by_schedule = false;
                    for rule in &rules {
                        if is_within_schedule(
                            scan_dt,
                            &rule.days_of_week,
                            &rule.start_time,
                            &rule.end_time,
                            &rule.timezone,
                        )? {
                            granted_by_schedule = true;
                            break;
                        }
                    }

                    if granted_by_schedule {
                        action = "access_grant".to_string();
                        result = "granted".to_string();
                        relay_ms = 3000;
                    } else {
                        deny_reason = Some("outside_schedule".to_string());
                    }
                }
            }
        }
    }

    let log_member_id = if zone_mode == ZoneMode::Occupancy && anonymous_mode {
        None
    } else {
        resolved_member_id.clone()
    };

    let log_id = Uuid::new_v4().to_string();
    sqlx::query(
        r#"
        INSERT INTO scan_logs (id, zone_id, device_id, member_id, uid_hash, action, result, reason, is_offline_sync, scanned_at, created_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
        "#,
    )
    .bind(&log_id)
    .bind(&zone.id)
    .bind(&device.id)
    .bind(&log_member_id)
    .bind(&uid_hash)
    .bind(&action)
    .bind(&result)
    .bind(&deny_reason)
    .bind(if is_offline_sync { 1 } else { 0 })
    .bind(&scan_dt_str)
    .bind(&now_str)
    .execute(&state.pool)
    .await?;

    let (broadcast_member_id, broadcast_member_name, broadcast_uid_masked) =
        if zone_mode == ZoneMode::Occupancy && anonymous_mode {
            (None, None, None)
        } else {
            (resolved_member_id, resolved_member_name, Some(uid_masked))
        };

    publish_ws(
        &state.ws_tx,
        WsEvent::ScanEvent(ScanBroadcastPayload {
            id: log_id.clone(),
            zone_id: Some(zone.id.clone()),
            zone_name: Some(zone.name.clone()),
            device_id: device.id.clone(),
            device_name: device.name.clone(),
            member_id: broadcast_member_id.clone(),
            member_name: broadcast_member_name,
            uid_masked: broadcast_uid_masked,
            action: action.clone(),
            result: result.clone(),
            reason: deny_reason.clone(),
            scanned_at: scan_dt_str.clone(),
        }),
    );

    if !is_offline_sync {
        let webhook_event = if result == "granted" {
            "scan.granted"
        } else {
            "scan.denied"
        };
        dispatch_event(
            state.pool.clone(),
            state.http_client.clone(),
            webhook_event.to_string(),
            json!({
                "scan_id": log_id,
                "zone_id": zone.id,
                "zone_name": zone.name,
                "device_id": device.id,
                "device_name": device.name,
                "member_id": broadcast_member_id,
                "action": action,
                "result": result,
                "reason": deny_reason,
                "scanned_at": scan_dt_str
            }),
        );
    }

    Ok(DeviceScanResponse {
        decision: if result == "granted" {
            "grant".to_string()
        } else {
            "deny".to_string()
        },
        action,
        reason: deny_reason,
        relay_ms,
        current_occupancy,
        max_capacity: zone.max_capacity,
        occupancy_status,
        enroll_captured: false,
    })
}

pub async fn device_scan(
    AuthDevice { device }: AuthDevice,
    State(state): State<AppState>,
    Json(payload): Json<DeviceScanRequest>,
) -> Result<Json<DeviceScanResponse>, AppError> {
    if let Err(retry_after_secs) = state.scan_limiter.check(&format!("scan:{}", device.id)) {
        return Err(AppError::RateLimited { retry_after_secs });
    }

    let resp = process_single_scan(
        &state,
        &device,
        &payload.uid,
        payload.scanned_at.as_deref(),
        false,
    )
    .await?;
    Ok(Json(resp))
}

pub async fn device_scans_batch(
    AuthDevice { device }: AuthDevice,
    State(state): State<AppState>,
    Json(payload): Json<DeviceBatchScanRequest>,
) -> Result<Json<DeviceBatchScanResponse>, AppError> {
    if payload.scans.len() > 200 {
        return Err(AppError::BadRequest(
            "Batch scan limit is 200 events per request".to_string(),
        ));
    }

    let mut results = Vec::with_capacity(payload.scans.len());
    for (idx, item) in payload.scans.iter().enumerate() {
        let res = process_single_scan(&state, &device, &item.uid, Some(&item.scanned_at), true)
            .await?;
        results.push(DeviceBatchItemResult {
            index: idx,
            decision: res.decision,
            action: res.action,
            reason: res.reason,
        });
    }

    Ok(Json(DeviceBatchScanResponse {
        processed: results.len(),
        results,
    }))
}

pub async fn device_heartbeat(
    AuthDevice { device }: AuthDevice,
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    payload: Option<Json<DeviceHeartbeatRequest>>,
) -> Result<Json<DeviceHeartbeatResponse>, AppError> {
    let fw_header = headers
        .get("x-firmware-version")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 64)
        .map(ToString::to_string);
    let fw_body = payload
        .and_then(|Json(p)| p.firmware_version)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && s.len() <= 64);
    let fw = fw_body.or(fw_header);

    let ip_opt = if ip == "unknown" {
        None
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
    .bind(&fw)
    .bind(&ip_opt)
    .bind(&device.id)
    .execute(&state.pool)
    .await?;

    // Mark expired commands and fetch pending commands
    sqlx::query(
        "UPDATE device_commands SET status = 'expired' WHERE device_id = ?1 AND status = 'pending' AND expires_at IS NOT NULL AND expires_at < ?2",
    )
    .bind(&device.id)
    .bind(&now)
    .execute(&state.pool)
    .await?;

    let cmd_rows = sqlx::query(
        r#"
        SELECT id, command_type, payload_json, created_at
        FROM device_commands
        WHERE device_id = ?1 AND status = 'pending'
        ORDER BY created_at ASC
        "#,
    )
    .bind(&device.id)
    .fetch_all(&state.pool)
    .await?;

    let mut commands = Vec::with_capacity(cmd_rows.len());
    for row in cmd_rows {
        let cmd_id: String = row.try_get("id")?;
        let command_type: String = row.try_get("command_type")?;
        let payload_json: String = row.try_get("payload_json")?;
        let created_at: String = row.try_get("created_at")?;
        let payload_val = serde_json::from_str(&payload_json).unwrap_or_else(|_| json!({}));

        sqlx::query(
            "UPDATE device_commands SET status = 'delivered', delivered_at = ?1 WHERE id = ?2",
        )
        .bind(&now)
        .bind(&cmd_id)
        .execute(&state.pool)
        .await?;

        commands.push(DeviceCommandOut {
            id: cmd_id,
            command_type,
            payload: payload_val,
            created_at,
        });
    }

    let settings_row = sqlx::query("SELECT default_debounce_secs FROM app_settings WHERE id = 1")
        .fetch_one(&state.pool)
        .await?;
    let debounce_secs: i64 = settings_row.try_get("default_debounce_secs")?;

    Ok(Json(DeviceHeartbeatResponse {
        ok: true,
        server_time: now,
        enroll_mode_active: state.enrollment.is_active(&device.id).is_some(),
        debounce_secs,
        commands,
    }))
}

pub async fn device_allowlist(
    AuthDevice { device }: AuthDevice,
    State(state): State<AppState>,
) -> Result<Json<DeviceAllowlistResponse>, AppError> {
    let now = Utc::now().to_rfc3339();
    let cache_key_hex = hex::encode(&state.config.offline_cache_secret);

    let Some(ref zone_id) = device.zone_id else {
        return Ok(Json(DeviceAllowlistResponse {
            hash_algo: "hmac-sha256",
            cache_key_hex,
            zone_id: None,
            generated_at: now,
            entries: Vec::new(),
        }));
    };

    let zone_row = sqlx::query("SELECT mode, is_active FROM zones WHERE id = ?1")
        .bind(zone_id)
        .fetch_optional(&state.pool)
        .await?;

    let Some(zr) = zone_row else {
        return Ok(Json(DeviceAllowlistResponse {
            hash_algo: "hmac-sha256",
            cache_key_hex,
            zone_id: Some(zone_id.clone()),
            generated_at: now,
            entries: Vec::new(),
        }));
    };

    let zone_active = zr.try_get::<i64, _>("is_active")? == 1;
    let zone_mode_str: String = zr.try_get("mode")?;
    let zone_mode = ZoneMode::parse(&zone_mode_str)?;

    if !zone_active {
        return Ok(Json(DeviceAllowlistResponse {
            hash_algo: "hmac-sha256",
            cache_key_hex,
            zone_id: Some(zone_id.clone()),
            generated_at: now,
            entries: Vec::new(),
        }));
    }

    let rows = if zone_mode == ZoneMode::AccessControl {
        sqlx::query(
            r#"
            SELECT DISTINCT c.offline_hash
            FROM cards c
            JOIN members m ON m.id = c.member_id
            JOIN member_groups mg ON mg.member_id = m.id
            JOIN zone_access_rules r ON r.group_id = mg.group_id
            WHERE c.is_active = 1
              AND (c.expires_at IS NULL OR c.expires_at > ?1)
              AND m.status = 'active'
              AND r.zone_id = ?2
              AND r.is_active = 1
            ORDER BY c.offline_hash ASC
            "#,
        )
        .bind(&now)
        .bind(zone_id)
        .fetch_all(&state.pool)
        .await?
    } else {
        sqlx::query(
            r#"
            SELECT DISTINCT c.offline_hash
            FROM cards c
            JOIN members m ON m.id = c.member_id
            WHERE c.is_active = 1
              AND (c.expires_at IS NULL OR c.expires_at > ?1)
              AND m.status = 'active'
            ORDER BY c.offline_hash ASC
            "#,
        )
        .bind(&now)
        .fetch_all(&state.pool)
        .await?
    };

    let mut entries = Vec::with_capacity(rows.len());
    for r in rows {
        entries.push(r.try_get("offline_hash")?);
    }

    Ok(Json(DeviceAllowlistResponse {
        hash_algo: "hmac-sha256",
        cache_key_hex,
        zone_id: Some(zone_id.clone()),
        generated_at: now,
        entries,
    }))
}

pub async fn trigger_relay_pulse(
    RequireOperatorOrAdmin(actor): RequireOperatorOrAdmin,
    State(state): State<AppState>,
    Path(device_id): Path<String>,
    ClientIp(ip): ClientIp,
    payload: Option<Json<RelayPulseRequest>>,
) -> Result<(StatusCode, Json<DeviceCommandOut>), AppError> {
    let exists = sqlx::query("SELECT id, name FROM devices WHERE id = ?1 AND status = 'active'")
        .bind(&device_id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Active device '{device_id}' not found")))?;
    let device_name: String = exists.try_get("name")?;

    let duration_ms = payload
        .and_then(|Json(p)| p.duration_ms)
        .unwrap_or(3000)
        .clamp(250, 30_000);

    let cmd_id = Uuid::new_v4().to_string();
    let now = Utc::now();
    let now_str = now.to_rfc3339();
    let expires_at = (now + Duration::seconds(30)).to_rfc3339();
    let cmd_payload = json!({ "duration_ms": duration_ms });
    let cmd_payload_json = serde_json::to_string(&cmd_payload).unwrap_or_else(|_| "{}".to_string());

    sqlx::query(
        r#"
        INSERT INTO device_commands (id, device_id, command_type, payload_json, status, expires_at, created_by, created_at)
        VALUES (?1, ?2, 'relay_pulse', ?3, 'pending', ?4, ?5, ?6)
        "#,
    )
    .bind(&cmd_id)
    .bind(&device_id)
    .bind(&cmd_payload_json)
    .bind(&expires_at)
    .bind(&actor.user.id)
    .bind(&now_str)
    .execute(&state.pool)
    .await?;

    record_audit(
        &state.pool,
        Some(&actor.user.id),
        &actor.user.username,
        "door.manual_pulse",
        "device",
        Some(&device_id),
        json!({ "device_name": device_name, "duration_ms": duration_ms }),
        Some(&ip),
    )
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(DeviceCommandOut {
            id: cmd_id,
            command_type: "relay_pulse".to_string(),
            payload: cmd_payload,
            created_at: now_str,
        }),
    ))
}

pub async fn start_enroll_mode(
    RequireOperatorOrAdmin(actor): RequireOperatorOrAdmin,
    State(state): State<AppState>,
    Path(device_id): Path<String>,
    ClientIp(ip): ClientIp,
    payload: Option<Json<EnrollModeRequest>>,
) -> Result<Json<EnrollModeResponse>, AppError> {
    let exists = sqlx::query("SELECT id FROM devices WHERE id = ?1 AND status = 'active'")
        .bind(&device_id)
        .fetch_optional(&state.pool)
        .await?;
    if exists.is_none() {
        return Err(AppError::NotFound(format!(
            "Active device '{device_id}' not found"
        )));
    }

    let duration_secs = payload.and_then(|Json(p)| p.duration_secs).unwrap_or(30);
    let expires_at = state
        .enrollment
        .activate(&device_id, &actor.user.id, duration_secs);
    let expires_str = expires_at.to_rfc3339();
    let now_str = Utc::now().to_rfc3339();

    let cmd_id = Uuid::new_v4().to_string();
    let cmd_payload_json = serde_json::to_string(&json!({ "duration_secs": duration_secs.clamp(5, 120) }))
        .unwrap_or_else(|_| "{}".to_string());

    sqlx::query(
        r#"
        INSERT INTO device_commands (id, device_id, command_type, payload_json, status, expires_at, created_by, created_at)
        VALUES (?1, ?2, 'enroll_mode', ?3, 'pending', ?4, ?5, ?6)
        "#,
    )
    .bind(&cmd_id)
    .bind(&device_id)
    .bind(&cmd_payload_json)
    .bind(&expires_str)
    .bind(&actor.user.id)
    .bind(&now_str)
    .execute(&state.pool)
    .await?;

    record_audit(
        &state.pool,
        Some(&actor.user.id),
        &actor.user.username,
        "device.enroll_mode_started",
        "device",
        Some(&device_id),
        json!({ "expires_at": expires_str }),
        Some(&ip),
    )
    .await?;

    Ok(Json(EnrollModeResponse {
        device_id,
        active: true,
        expires_at: expires_str,
    }))
}

pub async fn cancel_enroll_mode(
    RequireOperatorOrAdmin(_actor): RequireOperatorOrAdmin,
    State(state): State<AppState>,
    Path(device_id): Path<String>,
) -> StatusCode {
    state.enrollment.cancel(&device_id);
    StatusCode::NO_CONTENT
}
