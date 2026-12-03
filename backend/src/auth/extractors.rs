use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use axum::http::header::AUTHORIZATION;
use axum_extra::extract::CookieJar;

use crate::auth::jwt::{verify_token, SESSION_COOKIE_NAME};
use crate::crypto::hash_device_token;
use crate::error::AppError;
use crate::models::device::{DevicePublic, DeviceRow};
use crate::models::user::{UserPublic, UserRole, UserRow};
use crate::AppState;

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub user: UserPublic,
}

impl AuthUser {
    pub async fn from_parts_optional(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Option<Self>, AppError> {
        let jar = CookieJar::from_headers(&parts.headers);
        let token = jar
            .get(SESSION_COOKIE_NAME)
            .map(|c| c.value().to_string())
            .or_else(|| {
                parts
                    .headers
                    .get(AUTHORIZATION)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.strip_prefix("Bearer "))
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string)
            });

        let Some(token) = token else {
            return Ok(None);
        };

        let claims = match verify_token(&token, &state.config) {
            Ok(c) => c,
            Err(_) => return Ok(None),
        };

        let row: Option<UserRow> = sqlx::query_as(
            r#"
            SELECT id, username, display_name, password_hash, role, is_active, created_at, updated_at, last_login_at
            FROM users
            WHERE id = ?1 AND is_active = 1
            "#,
        )
        .bind(&claims.sub)
        .fetch_optional(&state.pool)
        .await?;

        let Some(user_row) = row else {
            return Ok(None);
        };

        let user = UserPublic::try_from(user_row)?;
        Ok(Some(AuthUser { user }))
    }
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        AuthUser::from_parts_optional(parts, state)
            .await?
            .ok_or(AppError::Unauthorized)
    }
}

#[derive(Debug, Clone)]
pub struct RequireAdmin(pub AuthUser);

impl FromRequestParts<AppState> for RequireAdmin {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let auth = AuthUser::from_request_parts(parts, state).await?;
        if auth.user.role != UserRole::Admin {
            return Err(AppError::Forbidden);
        }
        Ok(RequireAdmin(auth))
    }
}

#[derive(Debug, Clone)]
pub struct RequireOperatorOrAdmin(pub AuthUser);

impl FromRequestParts<AppState> for RequireOperatorOrAdmin {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let auth = AuthUser::from_request_parts(parts, state).await?;
        if !matches!(auth.user.role, UserRole::Admin | UserRole::Operator) {
            return Err(AppError::Forbidden);
        }
        Ok(RequireOperatorOrAdmin(auth))
    }
}

#[derive(Debug, Clone)]
pub struct AuthDevice {
    pub device: DevicePublic,
}

impl FromRequestParts<AppState> for AuthDevice {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let raw_token = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or(AppError::Unauthorized)?;

        let token_hash = hash_device_token(&state.config.device_token_secret, raw_token)?;

        let row: Option<DeviceRow> = sqlx::query_as(
            r#"
            SELECT id, name, zone_id, role, token_prefix, status, firmware_version, ip_address, last_seen_at, created_at, updated_at
            FROM devices
            WHERE token_hash = ?1 AND status = 'active'
            "#,
        )
        .bind(&token_hash)
        .fetch_optional(&state.pool)
        .await?;

        let device_row = row.ok_or(AppError::Unauthorized)?;
        let device = DevicePublic::try_from(device_row)?;
        Ok(AuthDevice { device })
    }
}
