use axum::{
    extract::State,
    http::{Request, StatusCode},
    Json,
};
use axum_extra::extract::CookieJar;
use chrono::Utc;
use serde::Serialize;
use serde_json::json;
use sqlx::Row;
use uuid::Uuid;

use crate::audit::record_audit;
use crate::auth::extractors::AuthUser;
use crate::auth::jwt::{build_clear_cookie, build_session_cookie, issue_token};
use crate::crypto::{hash_password, verify_password};
use crate::error::AppError;
use crate::middleware::rate_limit::ClientIp;
use crate::models::user::{LoginRequest, SetupRequest, UserPublic, UserRow};
use crate::AppState;

#[derive(Serialize)]
pub struct AuthStatusResponse {
    pub setup_required: bool,
    pub authenticated: bool,
    pub user: Option<UserPublic>,
}

#[derive(Serialize)]
pub struct AuthUserResponse {
    pub user: UserPublic,
}

pub fn validate_username(username: &str) -> Result<String, AppError> {
    let trimmed = username.trim();
    if trimmed.len() < 3 || trimmed.len() > 64 {
        return Err(AppError::BadRequest(
            "Username must be between 3 and 64 characters".to_string(),
        ));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    {
        return Err(AppError::BadRequest(
            "Username may only contain letters, numbers, '.', '_', and '-'".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

pub fn validate_display_name(display_name: &str) -> Result<String, AppError> {
    let trimmed = display_name.trim();
    if trimmed.is_empty() || trimmed.len() > 100 {
        return Err(AppError::BadRequest(
            "Display name must be between 1 and 100 characters".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

pub fn validate_password(password: &str) -> Result<(), AppError> {
    if password.len() < 10 || password.len() > 128 {
        return Err(AppError::BadRequest(
            "Password must be between 10 and 128 characters".to_string(),
        ));
    }
    Ok(())
}

pub async fn auth_status(
    State(state): State<AppState>,
    req: Request<axum::body::Body>,
) -> Result<Json<AuthStatusResponse>, AppError> {
    let row = sqlx::query("SELECT COUNT(*) AS cnt FROM users")
        .fetch_one(&state.pool)
        .await?;
    let count: i64 = row.try_get("cnt")?;

    let (mut parts, _) = req.into_parts();
    let auth_user = AuthUser::from_parts_optional(&mut parts, &state).await?;

    Ok(Json(AuthStatusResponse {
        setup_required: count == 0,
        authenticated: auth_user.is_some(),
        user: auth_user.map(|a| a.user),
    }))
}

pub async fn initial_setup(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    jar: CookieJar,
    Json(payload): Json<SetupRequest>,
) -> Result<(StatusCode, CookieJar, Json<AuthUserResponse>), AppError> {
    if let Err(retry_after_secs) = state.login_limiter.check(&format!("setup:{ip}")) {
        return Err(AppError::RateLimited { retry_after_secs });
    }

    let username = validate_username(&payload.username)?;
    let display_name = validate_display_name(&payload.display_name)?;
    validate_password(&payload.password)?;

    let password_hash = hash_password(&payload.password)?;
    let user_id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();

    let mut tx = state.pool.begin().await?;
    let row = sqlx::query("SELECT COUNT(*) AS cnt FROM users")
        .fetch_one(&mut *tx)
        .await?;
    let existing_count: i64 = row.try_get("cnt")?;
    if existing_count > 0 {
        return Err(AppError::Conflict(
            "Initial setup has already been completed".to_string(),
        ));
    }

    sqlx::query(
        r#"
        INSERT INTO users (id, username, display_name, password_hash, role, is_active, created_at, updated_at, last_login_at)
        VALUES (?1, ?2, ?3, ?4, 'admin', 1, ?5, ?5, ?5)
        "#,
    )
    .bind(&user_id)
    .bind(&username)
    .bind(&display_name)
    .bind(&password_hash)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    let created_row: UserRow = sqlx::query_as(
        r#"
        SELECT id, username, display_name, password_hash, role, is_active, created_at, updated_at, last_login_at
        FROM users
        WHERE id = ?1
        "#,
    )
    .bind(&user_id)
    .fetch_one(&state.pool)
    .await?;

    let token = issue_token(&created_row, &state.config)?;
    let cookie = build_session_cookie(token, state.config.jwt_ttl_secs, state.config.cookie_secure);
    let user = UserPublic::try_from(created_row)?;

    record_audit(
        &state.pool,
        Some(&user.id),
        &user.username,
        "auth.initial_setup",
        "user",
        Some(&user.id),
        json!({ "role": "admin" }),
        Some(&ip),
    )
    .await?;

    Ok((
        StatusCode::CREATED,
        jar.add(cookie),
        Json(AuthUserResponse { user }),
    ))
}

pub async fn login(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    jar: CookieJar,
    Json(payload): Json<LoginRequest>,
) -> Result<(CookieJar, Json<AuthUserResponse>), AppError> {
    if let Err(retry_after_secs) = state.login_limiter.check(&format!("login:{ip}")) {
        return Err(AppError::RateLimited { retry_after_secs });
    }

    let username = payload.username.trim();
    if username.is_empty() || payload.password.is_empty() {
        return Err(AppError::BadRequest(
            "Username and password are required".to_string(),
        ));
    }

    let user_row: Option<UserRow> = sqlx::query_as(
        r#"
        SELECT id, username, display_name, password_hash, role, is_active, created_at, updated_at, last_login_at
        FROM users
        WHERE username = ?1
        "#,
    )
    .bind(username)
    .fetch_optional(&state.pool)
    .await?;

    let Some(mut row) = user_row else {
        let _ = record_audit(
            &state.pool,
            None,
            username,
            "auth.login_failed",
            "user",
            None,
            json!({ "reason": "unknown_user" }),
            Some(&ip),
        )
        .await;
        return Err(AppError::Unauthorized);
    };

    if row.is_active != 1 || !verify_password(&payload.password, &row.password_hash)? {
        let _ = record_audit(
            &state.pool,
            Some(&row.id),
            &row.username,
            "auth.login_failed",
            "user",
            Some(&row.id),
            json!({ "reason": if row.is_active != 1 { "inactive_user" } else { "invalid_password" } }),
            Some(&ip),
        )
        .await;
        return Err(AppError::Unauthorized);
    }

    let now = Utc::now().to_rfc3339();
    sqlx::query("UPDATE users SET last_login_at = ?1 WHERE id = ?2")
        .bind(&now)
        .bind(&row.id)
        .execute(&state.pool)
        .await?;
    row.last_login_at = Some(now);

    let token = issue_token(&row, &state.config)?;
    let cookie = build_session_cookie(token, state.config.jwt_ttl_secs, state.config.cookie_secure);
    let user = UserPublic::try_from(row)?;

    record_audit(
        &state.pool,
        Some(&user.id),
        &user.username,
        "auth.login",
        "user",
        Some(&user.id),
        json!({ "role": user.role }),
        Some(&ip),
    )
    .await?;

    Ok((jar.add(cookie), Json(AuthUserResponse { user })))
}

pub async fn logout(
    State(state): State<AppState>,
    jar: CookieJar,
) -> (CookieJar, StatusCode) {
    let cookie = build_clear_cookie(state.config.cookie_secure);
    (jar.add(cookie), StatusCode::NO_CONTENT)
}

pub async fn me(auth: AuthUser) -> Json<AuthUserResponse> {
    Json(AuthUserResponse { user: auth.user })
}
