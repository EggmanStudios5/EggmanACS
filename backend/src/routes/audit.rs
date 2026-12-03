use axum::{
    extract::{Query, State},
    Json,
};
use sqlx::{QueryBuilder, Row, Sqlite};

use crate::auth::extractors::RequireAdmin;
use crate::error::AppError;
use crate::models::audit::{AuditListResponse, AuditLogEntry, AuditLogRow, AuditQuery};
use crate::AppState;

pub async fn list_audit_logs(
    _admin: RequireAdmin,
    State(state): State<AppState>,
    Query(query): Query<AuditQuery>,
) -> Result<Json<AuditListResponse>, AppError> {
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let offset = query.offset.unwrap_or(0).max(0);
    let action_filter = query
        .action
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let actor_filter = query
        .actor_username
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let mut count_qb: QueryBuilder<Sqlite> =
        QueryBuilder::new("SELECT COUNT(*) AS cnt FROM audit_logs WHERE 1=1");
    if let Some(action) = action_filter {
        count_qb.push(" AND action = ").push_bind(action);
    }
    if let Some(actor) = actor_filter {
        count_qb.push(" AND actor_username = ").push_bind(actor);
    }
    let count_row = count_qb.build().fetch_one(&state.pool).await?;
    let total: i64 = count_row.try_get("cnt")?;

    let mut data_qb: QueryBuilder<Sqlite> = QueryBuilder::new(
        "SELECT id, actor_user_id, actor_username, action, target_type, target_id, details_json, ip_address, created_at FROM audit_logs WHERE 1=1",
    );
    if let Some(action) = action_filter {
        data_qb.push(" AND action = ").push_bind(action);
    }
    if let Some(actor) = actor_filter {
        data_qb.push(" AND actor_username = ").push_bind(actor);
    }
    data_qb
        .push(" ORDER BY created_at DESC LIMIT ")
        .push_bind(limit)
        .push(" OFFSET ")
        .push_bind(offset);

    let rows: Vec<AuditLogRow> = data_qb.build_query_as().fetch_all(&state.pool).await?;
    let items = rows.into_iter().map(AuditLogEntry::from).collect();

    Ok(Json(AuditListResponse { items, total }))
}
