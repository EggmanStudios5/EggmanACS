use axum_extra::extract::cookie::{Cookie, SameSite};
use chrono::Utc;
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use time::Duration as CookieDuration;

use crate::config::AppConfig;
use crate::error::AppError;
use crate::models::user::{UserRole, UserRow};

pub const SESSION_COOKIE_NAME: &str = "eggman_session";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    pub sub: String,
    pub username: String,
    pub role: UserRole,
    pub iat: i64,
    pub exp: i64,
}

pub fn issue_token(user: &UserRow, config: &AppConfig) -> Result<String, AppError> {
    let role = UserRole::parse(&user.role)?;
    let now = Utc::now().timestamp();
    let ttl = i64::try_from(config.jwt_ttl_secs).unwrap_or(28_800);
    let claims = Claims {
        sub: user.id.clone(),
        username: user.username.clone(),
        role,
        iat: now,
        exp: now + ttl,
    };

    encode(
        &Header::new(Algorithm::HS256),
        &claims,
        &EncodingKey::from_secret(&config.jwt_secret),
    )
    .map_err(|e| AppError::Internal(format!("Failed to encode JWT: {e}")))
}

pub fn verify_token(token: &str, config: &AppConfig) -> Result<Claims, AppError> {
    let mut validation = Validation::new(Algorithm::HS256);
    validation.validate_exp = true;
    validation.leeway = 30;

    let data = decode::<Claims>(
        token,
        &DecodingKey::from_secret(&config.jwt_secret),
        &validation,
    )
    .map_err(|_| AppError::Unauthorized)?;

    Ok(data.claims)
}

pub fn build_session_cookie(token: String, ttl_secs: u64, secure: bool) -> Cookie<'static> {
    let max_age_secs = i64::try_from(ttl_secs).unwrap_or(28_800);
    Cookie::build((SESSION_COOKIE_NAME, token))
        .http_only(true)
        .same_site(SameSite::Lax)
        .path("/")
        .secure(secure)
        .max_age(CookieDuration::seconds(max_age_secs))
        .build()
}

pub fn build_clear_cookie(secure: bool) -> Cookie<'static> {
    Cookie::build((SESSION_COOKIE_NAME, ""))
        .http_only(true)
        .same_site(SameSite::Lax)
        .path("/")
        .secure(secure)
        .max_age(CookieDuration::seconds(0))
        .build()
}
