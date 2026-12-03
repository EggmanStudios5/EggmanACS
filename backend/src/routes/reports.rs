use std::collections::BTreeMap;

use axum::{
    extract::{Query, State},
    http::header,
    response::IntoResponse,
    Json,
};
use serde_json::json;
use sqlx::{QueryBuilder, Row, Sqlite};
use uuid::Uuid;

use crate::audit::record_audit;
use crate::auth::extractors::{RequireAdmin, RequireOperatorOrAdmin};
use crate::config::sqlite_file_path;
use crate::error::AppError;
use crate::middleware::rate_limit::ClientIp;
use crate::models::domain::{
    AttendanceDailySummary, AttendanceJoinedRow, AttendanceQuery, AttendanceReportResponse,
    AttendanceSessionEntry, ScanLogEntry, ScanLogJoinedRow, ScanLogListResponse, ScanLogQuery,
};
use crate::services::jobs::{run_retention_cleanup, RetentionCleanupResult};
use crate::AppState;

fn push_scan_filters<'a>(qb: &mut QueryBuilder<'a, Sqlite>, q: &'a ScanLogQuery) {
    if let Some(ref from) = q.from {
        if !from.trim().is_empty() {
            qb.push(" AND sl.scanned_at >= ").push_bind(from.trim());
        }
    }
    if let Some(ref to) = q.to {
        if !to.trim().is_empty() {
            qb.push(" AND sl.scanned_at <= ").push_bind(to.trim());
        }
    }
    if let Some(ref zid) = q.zone_id {
        if !zid.trim().is_empty() {
            qb.push(" AND sl.zone_id = ").push_bind(zid.trim());
        }
    }
    if let Some(ref mid) = q.member_id {
        if !mid.trim().is_empty() {
            qb.push(" AND sl.member_id = ").push_bind(mid.trim());
        }
    }
    if let Some(ref res) = q.result {
        if !res.trim().is_empty() {
            qb.push(" AND sl.result = ").push_bind(res.trim());
        }
    }
    if let Some(ref act) = q.action {
        if !act.trim().is_empty() {
            qb.push(" AND sl.action = ").push_bind(act.trim());
        }
    }
}

pub async fn list_scan_logs(
    _auth: RequireOperatorOrAdmin,
    State(state): State<AppState>,
    Query(query): Query<ScanLogQuery>,
) -> Result<Json<ScanLogListResponse>, AppError> {
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let offset = query.offset.unwrap_or(0).max(0);

    let mut count_qb: QueryBuilder<Sqlite> =
        QueryBuilder::new("SELECT COUNT(*) AS cnt FROM scan_logs sl WHERE 1=1");
    push_scan_filters(&mut count_qb, &query);
    let cnt_row = count_qb.build().fetch_one(&state.pool).await?;
    let total: i64 = cnt_row.try_get("cnt")?;

    let mut data_qb: QueryBuilder<Sqlite> = QueryBuilder::new(
        r#"
        SELECT sl.id,
               sl.zone_id,
               z.name AS zone_name,
               sl.device_id,
               d.name AS device_name,
               sl.member_id,
               m.full_name AS member_name,
               sl.uid_hash,
               sl.action,
               sl.result,
               sl.reason,
               sl.is_offline_sync,
               sl.scanned_at,
               sl.created_at
        FROM scan_logs sl
        LEFT JOIN zones z ON z.id = sl.zone_id
        LEFT JOIN devices d ON d.id = sl.device_id
        LEFT JOIN members m ON m.id = sl.member_id
        WHERE 1=1
        "#,
    );
    push_scan_filters(&mut data_qb, &query);
    data_qb
        .push(" ORDER BY sl.scanned_at DESC LIMIT ")
        .push_bind(limit)
        .push(" OFFSET ")
        .push_bind(offset);

    let rows: Vec<ScanLogJoinedRow> = data_qb.build_query_as().fetch_all(&state.pool).await?;
    let items = rows.into_iter().map(ScanLogEntry::from).collect();

    Ok(Json(ScanLogListResponse { items, total }))
}

pub async fn export_scan_logs_csv(
    _auth: RequireOperatorOrAdmin,
    State(state): State<AppState>,
    Query(query): Query<ScanLogQuery>,
) -> Result<impl IntoResponse, AppError> {
    let mut data_qb: QueryBuilder<Sqlite> = QueryBuilder::new(
        r#"
        SELECT sl.id,
               sl.zone_id,
               z.name AS zone_name,
               sl.device_id,
               d.name AS device_name,
               sl.member_id,
               m.full_name AS member_name,
               sl.uid_hash,
               sl.action,
               sl.result,
               sl.reason,
               sl.is_offline_sync,
               sl.scanned_at,
               sl.created_at
        FROM scan_logs sl
        LEFT JOIN zones z ON z.id = sl.zone_id
        LEFT JOIN devices d ON d.id = sl.device_id
        LEFT JOIN members m ON m.id = sl.member_id
        WHERE 1=1
        "#,
    );
    push_scan_filters(&mut data_qb, &query);
    data_qb.push(" ORDER BY sl.scanned_at DESC LIMIT 10000");

    let rows: Vec<ScanLogJoinedRow> = data_qb.build_query_as().fetch_all(&state.pool).await?;

    let mut wtr = csv::Writer::from_writer(Vec::new());
    wtr.write_record([
        "id",
        "scanned_at",
        "zone_name",
        "device_name",
        "member_name",
        "action",
        "result",
        "reason",
        "is_offline_sync",
    ])
    .map_err(|e| AppError::Internal(format!("CSV header error: {e}")))?;

    for r in rows {
        let entry = ScanLogEntry::from(r);
        wtr.write_record([
            entry.id,
            entry.scanned_at,
            entry.zone_name.unwrap_or_default(),
            entry.device_name.unwrap_or_default(),
            entry.member_name.unwrap_or_default(),
            entry.action,
            entry.result,
            entry.reason.unwrap_or_default(),
            entry.is_offline_sync.to_string(),
        ])
        .map_err(|e| AppError::Internal(format!("CSV row error: {e}")))?;
    }

    let bytes = wtr
        .into_inner()
        .map_err(|e| AppError::Internal(format!("CSV flush error: {e}")))?;

    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"scan-logs.csv\"",
            ),
        ],
        bytes,
    ))
}

async fn compute_attendance_report(
    state: &AppState,
    query: &AttendanceQuery,
) -> Result<AttendanceReportResponse, AppError> {
    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(
        r#"
        SELECT a.id,
               a.zone_id,
               z.name AS zone_name,
               a.member_id,
               m.full_name AS member_name,
               a.work_date,
               a.clock_in_at,
               a.clock_out_at,
               a.duration_seconds
        FROM attendance_sessions a
        JOIN zones z ON z.id = a.zone_id
        LEFT JOIN members m ON m.id = a.member_id
        WHERE 1=1
        "#,
    );

    if let Some(ref from) = query.from {
        if !from.trim().is_empty() {
            qb.push(" AND a.work_date >= ").push_bind(from.trim());
        }
    }
    if let Some(ref to) = query.to {
        if !to.trim().is_empty() {
            qb.push(" AND a.work_date <= ").push_bind(to.trim());
        }
    }
    if let Some(ref zid) = query.zone_id {
        if !zid.trim().is_empty() {
            qb.push(" AND a.zone_id = ").push_bind(zid.trim());
        }
    }
    if let Some(ref mid) = query.member_id {
        if !mid.trim().is_empty() {
            qb.push(" AND a.member_id = ").push_bind(mid.trim());
        }
    }
    qb.push(" ORDER BY a.clock_in_at DESC LIMIT 5000");

    let rows: Vec<AttendanceJoinedRow> = qb.build_query_as().fetch_all(&state.pool).await?;
    let sessions: Vec<AttendanceSessionEntry> =
        rows.into_iter().map(AttendanceSessionEntry::from).collect();

    type GroupKey = (String, String, Option<String>);
    let mut agg: BTreeMap<GroupKey, (String, Option<String>, i64, usize)> = BTreeMap::new();

    for s in &sessions {
        let key = (s.work_date.clone(), s.zone_id.clone(), s.member_id.clone());
        let entry = agg.entry(key).or_insert_with(|| {
            (
                s.zone_name.clone(),
                s.member_name.clone(),
                0i64,
                0usize,
            )
        });
        entry.2 += s.duration_seconds.unwrap_or(0);
        entry.3 += 1;
    }

    let daily_summaries = agg
        .into_iter()
        .map(
            |((work_date, zone_id, member_id), (zone_name, member_name, total_seconds, sessions_count))| {
                let total_hours = ((total_seconds as f64 / 3600.0) * 100.0).round() / 100.0;
                AttendanceDailySummary {
                    work_date,
                    zone_id,
                    zone_name,
                    member_id,
                    member_name,
                    total_seconds,
                    total_hours,
                    sessions_count,
                }
            },
        )
        .collect();

    Ok(AttendanceReportResponse {
        sessions,
        daily_summaries,
    })
}

pub async fn get_attendance_report(
    _auth: RequireOperatorOrAdmin,
    State(state): State<AppState>,
    Query(query): Query<AttendanceQuery>,
) -> Result<Json<AttendanceReportResponse>, AppError> {
    let report = compute_attendance_report(&state, &query).await?;
    Ok(Json(report))
}

pub async fn export_attendance_csv(
    _auth: RequireOperatorOrAdmin,
    State(state): State<AppState>,
    Query(query): Query<AttendanceQuery>,
) -> Result<impl IntoResponse, AppError> {
    let report = compute_attendance_report(&state, &query).await?;

    let mut wtr = csv::Writer::from_writer(Vec::new());
    wtr.write_record([
        "work_date",
        "zone_name",
        "member_name",
        "total_seconds",
        "total_hours",
        "sessions_count",
    ])
    .map_err(|e| AppError::Internal(format!("CSV header error: {e}")))?;

    for row in report.daily_summaries {
        wtr.write_record([
            row.work_date,
            row.zone_name,
            row.member_name.unwrap_or_default(),
            row.total_seconds.to_string(),
            format!("{:.2}", row.total_hours),
            row.sessions_count.to_string(),
        ])
        .map_err(|e| AppError::Internal(format!("CSV row error: {e}")))?;
    }

    let bytes = wtr
        .into_inner()
        .map_err(|e| AppError::Internal(format!("CSV flush error: {e}")))?;

    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"attendance-summary.csv\"",
            ),
        ],
        bytes,
    ))
}

pub async fn export_sqlite_backup(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
) -> Result<impl IntoResponse, AppError> {
    if sqlite_file_path(&state.config.database_url).is_none() {
        return Err(AppError::BadRequest(
            "SQLite backup export is only available for file-backed databases".to_string(),
        ));
    }

    let tmp_path = std::env::temp_dir().join(format!("eggman-backup-{}.db", Uuid::new_v4()));
    let tmp_str = tmp_path.to_string_lossy().to_string();

    sqlx::query("VACUUM INTO ?1")
        .bind(&tmp_str)
        .execute(&state.pool)
        .await?;

    let bytes = std::fs::read(&tmp_path)
        .map_err(|e| AppError::Internal(format!("Failed to read backup file: {e}")))?;
    let _ = std::fs::remove_file(&tmp_path);

    record_audit(
        &state.pool,
        Some(&admin.user.id),
        &admin.user.username,
        "system.backup_exported",
        "system",
        None,
        json!({ "bytes": bytes.len() }),
        Some(&ip),
    )
    .await?;

    Ok((
        [
            (header::CONTENT_TYPE, "application/octet-stream"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"eggman-access-backup.db\"",
            ),
        ],
        bytes,
    ))
}

pub async fn trigger_retention_cleanup(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
) -> Result<Json<RetentionCleanupResult>, AppError> {
    let result = run_retention_cleanup(&state.pool).await?;

    record_audit(
        &state.pool,
        Some(&admin.user.id),
        &admin.user.username,
        "system.retention_cleanup",
        "system",
        None,
        json!({
            "deleted_scan_logs": result.deleted_scan_logs,
            "deleted_attendance_sessions": result.deleted_attendance_sessions,
            "expired_commands": result.expired_commands
        }),
        Some(&ip),
    )
    .await?;

    Ok(Json(result))
}
