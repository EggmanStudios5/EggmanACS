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
use crate::auth::extractors::RequireAdmin;
use crate::crypto::hash_password;
use crate::error::AppError;
use crate::middleware::rate_limit::ClientIp;
use crate::models::user::{CreateUserRequest, UpdateUserRequest, UserPublic, UserRole, UserRow};
use crate::routes::auth::{validate_display_name, validate_password, validate_username};
use crate::AppState;

pub async fn list_users(
    _admin: RequireAdmin,
    State(state): State<AppState>,
) -> Result<Json<Vec<UserPublic>>, AppError> {
    let rows: Vec<UserRow> = sqlx::query_as(
        r#"
        SELECT id, username, display_name, password_hash, role, is_active, created_at, updated_at, last_login_at
        FROM users
        ORDER BY created_at ASC
        "#,
    )
    .fetch_all(&state.pool)
    .await?;

    let users = rows
        .into_iter()
        .map(UserPublic::try_from)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Json(users))
}

pub async fn create_user(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Json(payload): Json<CreateUserRequest>,
) -> Result<(StatusCode, Json<UserPublic>), AppError> {
    let username = validate_username(&payload.username)?;
    let display_name = validate_display_name(&payload.display_name)?;
    validate_password(&payload.password)?;

    let password_hash = hash_password(&payload.password)?;
    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        INSERT INTO users (id, username, display_name, password_hash, role, is_active, created_at, updated_at)
        VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, ?6)
        "#,
    )
    .bind(&id)
    .bind(&username)
    .bind(&display_name)
    .bind(&password_hash)
    .bind(payload.role.as_str())
    .bind(&now)
    .execute(&state.pool)
    .await?;

    let row: UserRow = sqlx::query_as(
        r#"
        SELECT id, username, display_name, password_hash, role, is_active, created_at, updated_at, last_login_at
        FROM users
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
        "user.created",
        "user",
        Some(&id),
        json!({ "username": username, "role": payload.role }),
        Some(&ip),
    )
    .await?;

    Ok((StatusCode::CREATED, Json(UserPublic::try_from(row)?)))
}

async fn count_active_admins(pool: &sqlx::SqlitePool) -> Result<i64, AppError> {
    let row = sqlx::query(
        "SELECT COUNT(*) AS cnt FROM users WHERE role = 'admin' AND is_active = 1",
    )
    .fetch_one(pool)
    .await?;
    Ok(row.try_get("cnt")?)
}

pub async fn update_user(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    Path(id): Path<String>,
    ClientIp(ip): ClientIp,
    Json(payload): Json<UpdateUserRequest>,
) -> Result<Json<UserPublic>, AppError> {
    let existing: UserRow = sqlx::query_as(
        r#"
        SELECT id, username, display_name, password_hash, role, is_active, created_at, updated_at, last_login_at
        FROM users
        WHERE id = ?1
        "#,
    )
    .bind(&id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("User '{id}' not found")))?;

    let current_role = UserRole::parse(&existing.role)?;
    let new_role = payload.role.unwrap_or(current_role);
    let new_is_active = payload.is_active.unwrap_or(existing.is_active == 1);

    if current_role == UserRole::Admin
        && existing.is_active == 1
        && (new_role != UserRole::Admin || !new_is_active)
        && count_active_admins(&state.pool).await? <= 1
    {
        return Err(AppError::BadRequest(
            "Cannot demote or deactivate the last active admin".to_string(),
        ));
    }

    let new_display_name = match payload.display_name {
        Some(dn) => validate_display_name(&dn)?,
        None => existing.display_name,
    };

    let password_changed = payload.password.is_some();
    let new_password_hash = match payload.password {
        Some(pw) => {
            validate_password(&pw)?;
            hash_password(&pw)?
        }
        None => existing.password_hash,
    };

    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        UPDATE users
        SET display_name = ?1, password_hash = ?2, role = ?3, is_active = ?4, updated_at = ?5
        WHERE id = ?6
        "#,
    )
    .bind(&new_display_name)
    .bind(&new_password_hash)
    .bind(new_role.as_str())
    .bind(if new_is_active { 1 } else { 0 })
    .bind(&now)
    .bind(&id)
    .execute(&state.pool)
    .await?;

    let updated: UserRow = sqlx::query_as(
        r#"
        SELECT id, username, display_name, password_hash, role, is_active, created_at, updated_at, last_login_at
        FROM users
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
        "user.updated",
        "user",
        Some(&id),
        json!({
            "role": new_role,
            "is_active": new_is_active,
            "password_changed": password_changed
        }),
        Some(&ip),
    )
    .await?;

    Ok(Json(UserPublic::try_from(updated)?))
}

pub async fn delete_user(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    Path(id): Path<String>,
    ClientIp(ip): ClientIp,
) -> Result<StatusCode, AppError> {
    if admin.user.id == id {
        return Err(AppError::BadRequest(
            "You cannot delete your own user account".to_string(),
        ));
    }

    let existing: UserRow = sqlx::query_as(
        r#"
        SELECT id, username, display_name, password_hash, role, is_active, created_at, updated_at, last_login_at
        FROM users
        WHERE id = ?1
        "#,
    )
    .bind(&id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("User '{id}' not found")))?;

    if existing.role == "admin"
        && existing.is_active == 1
        && count_active_admins(&state.pool).await? <= 1
    {
        return Err(AppError::BadRequest(
            "Cannot delete the last active admin".to_string(),
        ));
    }

    sqlx::query("DELETE FROM users WHERE id = ?1")
        .bind(&id)
        .execute(&state.pool)
        .await?;

    record_audit(
        &state.pool,
        Some(&admin.user.id),
        &admin.user.username,
        "user.deleted",
        "user",
        Some(&id),
        json!({ "username": existing.username }),
        Some(&ip),
    )
    .await?;

    Ok(StatusCode::NO_CONTENT)
}
