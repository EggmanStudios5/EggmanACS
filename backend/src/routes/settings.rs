use std::collections::HashSet;
use axum::{extract::State, Json};
use chrono::Utc;
use serde_json::json;
use url::Url;

use crate::audit::record_audit;
use crate::auth::extractors::{RequireAdmin, RequireOperatorOrAdmin};
use crate::error::AppError;
use crate::middleware::rate_limit::ClientIp;
use crate::models::settings::{
    AppSettings, AppSettingsRow, CustomFieldDefinition, CustomFieldType, PublicSettings,
    TerminologyConfig, UpdateSettingsRequest,
};
use crate::AppState;

async fn fetch_settings_row(state: &AppState) -> Result<AppSettings, AppError> {
    let row: AppSettingsRow = sqlx::query_as(
        r#"
        SELECT id, org_name, logo_url, accent_color, terminology_json, custom_fields_json,
               anonymous_capacity_mode, retention_days, default_debounce_secs, updated_at
        FROM app_settings
        WHERE id = 1
        "#,
    )
    .fetch_one(&state.pool)
    .await?;

    let terminology: TerminologyConfig = serde_json::from_str(&row.terminology_json)
        .map_err(|e| AppError::Internal(format!("Corrupt terminology_json: {e}")))?;
    let custom_fields: Vec<CustomFieldDefinition> = serde_json::from_str(&row.custom_fields_json)
        .map_err(|e| AppError::Internal(format!("Corrupt custom_fields_json: {e}")))?;

    Ok(AppSettings {
        org_name: row.org_name,
        logo_url: row.logo_url,
        accent_color: row.accent_color,
        terminology,
        custom_fields,
        anonymous_capacity_mode: row.anonymous_capacity_mode == 1,
        retention_days: row.retention_days,
        default_debounce_secs: row.default_debounce_secs,
        updated_at: row.updated_at,
    })
}

pub async fn get_public_settings(
    State(state): State<AppState>,
) -> Result<Json<PublicSettings>, AppError> {
    let settings = fetch_settings_row(&state).await?;
    Ok(Json(PublicSettings {
        org_name: settings.org_name,
        logo_url: settings.logo_url,
        accent_color: settings.accent_color,
        terminology: settings.terminology,
    }))
}

pub async fn get_settings(
    _auth: RequireOperatorOrAdmin,
    State(state): State<AppState>,
) -> Result<Json<AppSettings>, AppError> {
    let settings = fetch_settings_row(&state).await?;
    Ok(Json(settings))
}

fn validate_hex_color(color: &str) -> Result<String, AppError> {
    let trimmed = color.trim();
    if trimmed.len() != 7
        || !trimmed.starts_with('#')
        || !trimmed[1..].chars().all(|c| c.is_ascii_hexdigit())
    {
        return Err(AppError::BadRequest(
            "accent_color must be a #RRGGBB hex color".to_string(),
        ));
    }
    Ok(trimmed.to_ascii_lowercase())
}

fn validate_logo_url(raw: Option<String>) -> Result<Option<String>, AppError> {
    let Some(val) = raw else {
        return Ok(None);
    };
    let trimmed = val.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.len() > 512 {
        return Err(AppError::BadRequest(
            "logo_url must be at most 512 characters".to_string(),
        ));
    }
    if trimmed.starts_with('/') && !trimmed.starts_with("//") {
        return Ok(Some(trimmed.to_string()));
    }
    let parsed = Url::parse(trimmed).map_err(|_| {
        AppError::BadRequest("logo_url must be a valid http(s) URL or relative path".to_string())
    })?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(AppError::BadRequest(
            "logo_url scheme must be http or https".to_string(),
        ));
    }
    Ok(Some(trimmed.to_string()))
}

fn validate_terminology(t: &TerminologyConfig) -> Result<TerminologyConfig, AppError> {
    let fields = [
        ("member_singular", &t.member_singular),
        ("member_plural", &t.member_plural),
        ("zone_singular", &t.zone_singular),
        ("zone_plural", &t.zone_plural),
        ("card_singular", &t.card_singular),
        ("card_plural", &t.card_plural),
        ("group_singular", &t.group_singular),
        ("group_plural", &t.group_plural),
    ];

    let mut errors = Vec::new();
    for (name, val) in fields {
        let trimmed = val.trim();
        if trimmed.is_empty() || trimmed.len() > 40 {
            errors.push(format!("{name} must be 1 to 40 characters"));
        }
    }
    if !errors.is_empty() {
        return Err(AppError::Validation(errors));
    }

    Ok(TerminologyConfig {
        member_singular: t.member_singular.trim().to_string(),
        member_plural: t.member_plural.trim().to_string(),
        zone_singular: t.zone_singular.trim().to_string(),
        zone_plural: t.zone_plural.trim().to_string(),
        card_singular: t.card_singular.trim().to_string(),
        card_plural: t.card_plural.trim().to_string(),
        group_singular: t.group_singular.trim().to_string(),
        group_plural: t.group_plural.trim().to_string(),
    })
}

fn validate_custom_fields(
    fields: Vec<CustomFieldDefinition>,
) -> Result<Vec<CustomFieldDefinition>, AppError> {
    if fields.len() > 50 {
        return Err(AppError::BadRequest(
            "Maximum of 50 custom fields allowed".to_string(),
        ));
    }

    let mut seen_keys = HashSet::new();
    let mut errors = Vec::new();
    let mut sanitized = Vec::with_capacity(fields.len());

    for f in fields {
        let key = f.key.trim().to_string();
        let label = f.label.trim().to_string();

        if key.is_empty()
            || key.len() > 48
            || !key
                .chars()
                .next()
                .map(|c| c.is_ascii_lowercase())
                .unwrap_or(false)
            || !key
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        {
            errors.push(format!(
                "Custom field key '{key}' must be lowercase snake_case starting with a-z"
            ));
        }

        if !seen_keys.insert(key.clone()) {
            errors.push(format!("Duplicate custom field key '{key}'"));
        }

        if label.is_empty() || label.len() > 64 {
            errors.push(format!(
                "Custom field '{key}' label must be 1 to 64 characters"
            ));
        }

        let clean_options: Vec<String> = f
            .options
            .into_iter()
            .map(|o| o.trim().to_string())
            .filter(|o| !o.is_empty())
            .collect();

        if f.field_type == CustomFieldType::Select && clean_options.is_empty() {
            errors.push(format!(
                "Custom field '{key}' of type select must define at least one option"
            ));
        }

        sanitized.push(CustomFieldDefinition {
            key,
            label,
            field_type: f.field_type,
            required: f.required,
            options: clean_options,
        });
    }

    if !errors.is_empty() {
        return Err(AppError::Validation(errors));
    }

    Ok(sanitized)
}

pub async fn update_settings(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Json(payload): Json<UpdateSettingsRequest>,
) -> Result<Json<AppSettings>, AppError> {
    let org_name = payload.org_name.trim().to_string();
    if org_name.is_empty() || org_name.len() > 100 {
        return Err(AppError::BadRequest(
            "org_name must be between 1 and 100 characters".to_string(),
        ));
    }
    let logo_url = validate_logo_url(payload.logo_url)?;
    let accent_color = validate_hex_color(&payload.accent_color)?;
    let terminology = validate_terminology(&payload.terminology)?;
    let custom_fields = validate_custom_fields(payload.custom_fields)?;

    if payload.retention_days < 0 {
        return Err(AppError::BadRequest(
            "retention_days must be >= 0".to_string(),
        ));
    }
    if !(0..=300).contains(&payload.default_debounce_secs) {
        return Err(AppError::BadRequest(
            "default_debounce_secs must be between 0 and 300".to_string(),
        ));
    }

    let terminology_json = serde_json::to_string(&terminology)
        .map_err(|e| AppError::Internal(format!("Serialize terminology failed: {e}")))?;
    let custom_fields_json = serde_json::to_string(&custom_fields)
        .map_err(|e| AppError::Internal(format!("Serialize custom fields failed: {e}")))?;
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        UPDATE app_settings
        SET org_name = ?1,
            logo_url = ?2,
            accent_color = ?3,
            terminology_json = ?4,
            custom_fields_json = ?5,
            anonymous_capacity_mode = ?6,
            retention_days = ?7,
            default_debounce_secs = ?8,
            updated_at = ?9
        WHERE id = 1
        "#,
    )
    .bind(&org_name)
    .bind(&logo_url)
    .bind(&accent_color)
    .bind(&terminology_json)
    .bind(&custom_fields_json)
    .bind(if payload.anonymous_capacity_mode { 1 } else { 0 })
    .bind(payload.retention_days)
    .bind(payload.default_debounce_secs)
    .bind(&now)
    .execute(&state.pool)
    .await?;

    record_audit(
        &state.pool,
        Some(&admin.user.id),
        &admin.user.username,
        "settings.updated",
        "app_settings",
        Some("1"),
        json!({
            "org_name": org_name,
            "anonymous_capacity_mode": payload.anonymous_capacity_mode,
            "retention_days": payload.retention_days,
            "custom_fields_count": custom_fields.len()
        }),
        Some(&ip),
    )
    .await?;

    let updated = fetch_settings_row(&state).await?;
    Ok(Json(updated))
}
