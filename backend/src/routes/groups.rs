use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use chrono::Utc;
use serde_json::json;
use sqlx::Row;
use uuid::Uuid;

use crate::audit::record_audit;
use crate::auth::extractors::{RequireAdmin, RequireOperatorOrAdmin};
use crate::error::AppError;
use crate::middleware::rate_limit::ClientIp;
use crate::models::domain::{CreateGroupRequest, GroupPublic, GroupRow, UpdateGroupRequest};
use crate::AppState;

fn validate_group_name(name: &str) -> Result<String, AppError> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > 80 {
        return Err(AppError::BadRequest(
            "Group name must be between 1 and 80 characters".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

pub async fn list_groups(
    _auth: RequireOperatorOrAdmin,
    State(state): State<AppState>,
) -> Result<Json<Vec<GroupPublic>>, AppError> {
    let rows = sqlx::query(
        r#"
        SELECT g.id, g.name, g.description, g.created_at, g.updated_at,
               COUNT(mg.member_id) AS member_count
        FROM groups g
        LEFT JOIN member_groups mg ON mg.group_id = g.id
        GROUP BY g.id
        ORDER BY g.name ASC
        "#,
    )
    .fetch_all(&state.pool)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        out.push(GroupPublic {
            id: row.try_get("id")?,
            name: row.try_get("name")?,
            description: row.try_get("description")?,
            member_count: row.try_get("member_count")?,
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
        });
    }
    Ok(Json(out))
}

pub async fn create_group(
    RequireOperatorOrAdmin(actor): RequireOperatorOrAdmin,
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Json(payload): Json<CreateGroupRequest>,
) -> Result<(StatusCode, Json<GroupPublic>), AppError> {
    let name = validate_group_name(&payload.name)?;
    let description = payload
        .description
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        INSERT INTO groups (id, name, description, created_at, updated_at)
        VALUES (?1, ?2, ?3, ?4, ?4)
        "#,
    )
    .bind(&id)
    .bind(&name)
    .bind(&description)
    .bind(&now)
    .execute(&state.pool)
    .await?;

    record_audit(
        &state.pool,
        Some(&actor.user.id),
        &actor.user.username,
        "group.created",
        "group",
        Some(&id),
        json!({ "name": name }),
        Some(&ip),
    )
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(GroupPublic {
            id,
            name,
            description,
            member_count: 0,
            created_at: now.clone(),
            updated_at: now,
        }),
    ))
}

pub async fn update_group(
    RequireOperatorOrAdmin(actor): RequireOperatorOrAdmin,
    State(state): State<AppState>,
    Path(id): Path<String>,
    ClientIp(ip): ClientIp,
    Json(payload): Json<UpdateGroupRequest>,
) -> Result<Json<GroupPublic>, AppError> {
    let existing: GroupRow = sqlx::query_as(
        "SELECT id, name, description, created_at, updated_at FROM groups WHERE id = ?1",
    )
    .bind(&id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Group '{id}' not found")))?;

    let new_name = match payload.name {
        Some(n) => validate_group_name(&n)?,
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
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        "UPDATE groups SET name = ?1, description = ?2, updated_at = ?3 WHERE id = ?4",
    )
    .bind(&new_name)
    .bind(&new_desc)
    .bind(&now)
    .bind(&id)
    .execute(&state.pool)
    .await?;

    let cnt_row = sqlx::query("SELECT COUNT(*) AS cnt FROM member_groups WHERE group_id = ?1")
        .bind(&id)
        .fetch_one(&state.pool)
        .await?;
    let member_count: i64 = cnt_row.try_get("cnt")?;

    record_audit(
        &state.pool,
        Some(&actor.user.id),
        &actor.user.username,
        "group.updated",
        "group",
        Some(&id),
        json!({ "name": new_name }),
        Some(&ip),
    )
    .await?;

    Ok(Json(GroupPublic {
        id,
        name: new_name,
        description: new_desc,
        member_count,
        created_at: existing.created_at,
        updated_at: now,
    }))
}

pub async fn delete_group(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    Path(id): Path<String>,
    ClientIp(ip): ClientIp,
) -> Result<StatusCode, AppError> {
    let existing: GroupRow = sqlx::query_as(
        "SELECT id, name, description, created_at, updated_at FROM groups WHERE id = ?1",
    )
    .bind(&id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Group '{id}' not found")))?;

    sqlx::query("DELETE FROM groups WHERE id = ?1")
        .bind(&id)
        .execute(&state.pool)
        .await?;

    record_audit(
        &state.pool,
        Some(&admin.user.id),
        &admin.user.username,
        "group.deleted",
        "group",
        Some(&id),
        json!({ "name": existing.name }),
        Some(&ip),
    )
    .await?;

    Ok(StatusCode::NO_CONTENT)
}
