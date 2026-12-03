use std::collections::HashMap;

use axum::{
    body::Bytes,
    extract::{Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};
use chrono::{DateTime, Utc};
use serde_json::{json, Map, Value};
use sqlx::{QueryBuilder, Row, Sqlite, SqlitePool};
use uuid::Uuid;

use crate::audit::record_audit;
use crate::auth::extractors::RequireOperatorOrAdmin;
use crate::crypto::{hash_uid, mask_uid, normalize_uid};
use crate::error::AppError;
use crate::middleware::rate_limit::ClientIp;
use crate::models::domain::{
    CardPublic, CardRow, CreateMemberRequest, CsvImportJsonRequest, CsvImportResponse,
    CsvImportRowError, EnrollCardRequest, GroupSummary, MemberListResponse, MemberPublic,
    MemberQuery, MemberRow, MemberStatus, UpdateCardRequest, UpdateMemberRequest,
};
use crate::models::settings::{CustomFieldDefinition, CustomFieldType};
use crate::services::metadata::validate_member_metadata;
use crate::AppState;

async fn fetch_custom_field_schema(
    pool: &SqlitePool,
) -> Result<Vec<CustomFieldDefinition>, AppError> {
    let row = sqlx::query("SELECT custom_fields_json FROM app_settings WHERE id = 1")
        .fetch_one(pool)
        .await?;
    let raw: String = row.try_get("custom_fields_json")?;
    serde_json::from_str(&raw)
        .map_err(|e| AppError::Internal(format!("Corrupt custom_fields_json: {e}")))
}

fn validate_full_name(name: &str) -> Result<String, AppError> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > 120 {
        return Err(AppError::BadRequest(
            "full_name must be between 1 and 120 characters".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

fn validate_optional_trimmed(val: Option<String>, max_len: usize, field: &str) -> Result<Option<String>, AppError> {
    let Some(s) = val else {
        return Ok(None);
    };
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.len() > max_len {
        return Err(AppError::BadRequest(format!(
            "{field} must be at most {max_len} characters"
        )));
    }
    Ok(Some(trimmed.to_string()))
}

fn validate_optional_rfc3339(raw: Option<String>, field: &str) -> Result<Option<String>, AppError> {
    let Some(s) = raw else {
        return Ok(None);
    };
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let dt = DateTime::parse_from_rfc3339(trimmed).map_err(|_| {
        AppError::BadRequest(format!("{field} must be a valid RFC3339 timestamp"))
    })?;
    Ok(Some(dt.with_timezone(&Utc).to_rfc3339()))
}

async fn validate_group_ids_exist(pool: &SqlitePool, group_ids: &[String]) -> Result<Vec<String>, AppError> {
    let mut clean = Vec::new();
    for gid in group_ids {
        let trimmed = gid.trim();
        if trimmed.is_empty() {
            continue;
        }
        let exists = sqlx::query("SELECT id FROM groups WHERE id = ?1")
            .bind(trimmed)
            .fetch_optional(pool)
            .await?;
        if exists.is_none() {
            return Err(AppError::BadRequest(format!(
                "Group '{trimmed}' does not exist"
            )));
        }
        if !clean.iter().any(|g| g == trimmed) {
            clean.push(trimmed.to_string());
        }
    }
    Ok(clean)
}

async fn hydrate_members(pool: &SqlitePool, rows: Vec<MemberRow>) -> Result<Vec<MemberPublic>, AppError> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }

    let member_ids: Vec<String> = rows.iter().map(|r| r.id.clone()).collect();

    let mut groups_qb: QueryBuilder<Sqlite> = QueryBuilder::new(
        "SELECT mg.member_id, g.id AS group_id, g.name AS group_name FROM member_groups mg JOIN groups g ON g.id = mg.group_id WHERE mg.member_id IN (",
    );
    {
        let mut separated = groups_qb.separated(", ");
        for id in &member_ids {
            separated.push_bind(id);
        }
    }
    groups_qb.push(") ORDER BY g.name ASC");
    let group_rows = groups_qb.build().fetch_all(pool).await?;

    let mut group_map: HashMap<String, Vec<GroupSummary>> = HashMap::new();
    for r in group_rows {
        let mid: String = r.try_get("member_id")?;
        group_map.entry(mid).or_default().push(GroupSummary {
            id: r.try_get("group_id")?,
            name: r.try_get("group_name")?,
        });
    }

    let mut cards_qb: QueryBuilder<Sqlite> = QueryBuilder::new(
        "SELECT id, member_id, uid_hash, offline_hash, uid_masked, label, is_active, expires_at, created_at, updated_at FROM cards WHERE member_id IN (",
    );
    {
        let mut separated = cards_qb.separated(", ");
        for id in &member_ids {
            separated.push_bind(id);
        }
    }
    cards_qb.push(") ORDER BY created_at ASC");
    let card_rows: Vec<CardRow> = cards_qb.build_query_as().fetch_all(pool).await?;

    let mut card_map: HashMap<String, Vec<CardPublic>> = HashMap::new();
    for c in card_rows {
        let mid = c.member_id.clone();
        card_map.entry(mid).or_default().push(CardPublic::from(c));
    }

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let status = MemberStatus::parse(&row.status)?;
        let metadata: Value = serde_json::from_str(&row.metadata_json)
            .unwrap_or_else(|_| Value::Object(Map::new()));
        let groups = group_map.remove(&row.id).unwrap_or_default();
        let cards = card_map.remove(&row.id).unwrap_or_default();
        out.push(MemberPublic {
            id: row.id,
            external_id: row.external_id,
            full_name: row.full_name,
            email: row.email,
            status,
            metadata,
            groups,
            cards,
            created_at: row.created_at,
            updated_at: row.updated_at,
        });
    }

    Ok(out)
}

async fn fetch_member_public(pool: &SqlitePool, id: &str) -> Result<MemberPublic, AppError> {
    let row: MemberRow = sqlx::query_as(
        "SELECT id, external_id, full_name, email, status, metadata_json, created_at, updated_at FROM members WHERE id = ?1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Member '{id}' not found")))?;

    let mut list = hydrate_members(pool, vec![row]).await?;
    list.pop()
        .ok_or_else(|| AppError::Internal("Member hydration returned empty list".to_string()))
}

pub async fn list_members(
    _auth: RequireOperatorOrAdmin,
    State(state): State<AppState>,
    Query(query): Query<MemberQuery>,
) -> Result<Json<MemberListResponse>, AppError> {
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let offset = query.offset.unwrap_or(0).max(0);
    let search = query
        .q
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{s}%"));
    let group_id = query
        .group_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let mut count_qb: QueryBuilder<Sqlite> =
        QueryBuilder::new("SELECT COUNT(*) AS cnt FROM members m WHERE 1=1");
    if let Some(ref s) = search {
        count_qb
            .push(" AND (m.full_name LIKE ")
            .push_bind(s)
            .push(" OR m.external_id LIKE ")
            .push_bind(s)
            .push(" OR m.email LIKE ")
            .push_bind(s)
            .push(" OR m.metadata_json LIKE ")
            .push_bind(s)
            .push(")");
    }
    if let Some(status) = query.status {
        count_qb.push(" AND m.status = ").push_bind(status.as_str());
    }
    if let Some(gid) = group_id {
        count_qb
            .push(" AND EXISTS (SELECT 1 FROM member_groups mg WHERE mg.member_id = m.id AND mg.group_id = ")
            .push_bind(gid)
            .push(")");
    }
    let cnt_row = count_qb.build().fetch_one(&state.pool).await?;
    let total: i64 = cnt_row.try_get("cnt")?;

    let mut data_qb: QueryBuilder<Sqlite> = QueryBuilder::new(
        "SELECT m.id, m.external_id, m.full_name, m.email, m.status, m.metadata_json, m.created_at, m.updated_at FROM members m WHERE 1=1",
    );
    if let Some(ref s) = search {
        data_qb
            .push(" AND (m.full_name LIKE ")
            .push_bind(s)
            .push(" OR m.external_id LIKE ")
            .push_bind(s)
            .push(" OR m.email LIKE ")
            .push_bind(s)
            .push(" OR m.metadata_json LIKE ")
            .push_bind(s)
            .push(")");
    }
    if let Some(status) = query.status {
        data_qb.push(" AND m.status = ").push_bind(status.as_str());
    }
    if let Some(gid) = group_id {
        data_qb
            .push(" AND EXISTS (SELECT 1 FROM member_groups mg WHERE mg.member_id = m.id AND mg.group_id = ")
            .push_bind(gid)
            .push(")");
    }
    data_qb
        .push(" ORDER BY m.full_name ASC LIMIT ")
        .push_bind(limit)
        .push(" OFFSET ")
        .push_bind(offset);

    let rows: Vec<MemberRow> = data_qb.build_query_as().fetch_all(&state.pool).await?;
    let items = hydrate_members(&state.pool, rows).await?;

    Ok(Json(MemberListResponse { items, total }))
}

pub async fn get_member(
    _auth: RequireOperatorOrAdmin,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<MemberPublic>, AppError> {
    let member = fetch_member_public(&state.pool, &id).await?;
    Ok(Json(member))
}

pub async fn create_member(
    RequireOperatorOrAdmin(actor): RequireOperatorOrAdmin,
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Json(payload): Json<CreateMemberRequest>,
) -> Result<(StatusCode, Json<MemberPublic>), AppError> {
    let full_name = validate_full_name(&payload.full_name)?;
    let external_id = validate_optional_trimmed(payload.external_id, 64, "external_id")?;
    let email = validate_optional_trimmed(payload.email, 160, "email")?;
    let status = payload.status.unwrap_or(MemberStatus::Active);

    let schema = fetch_custom_field_schema(&state.pool).await?;
    let sanitized_meta = validate_member_metadata(&payload.metadata, &schema)?;
    let metadata_json = serde_json::to_string(&sanitized_meta)
        .map_err(|e| AppError::Internal(format!("Failed to serialize metadata: {e}")))?;

    let clean_groups = validate_group_ids_exist(&state.pool, &payload.group_ids).await?;

    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();

    let mut tx = state.pool.begin().await?;
    sqlx::query(
        r#"
        INSERT INTO members (id, external_id, full_name, email, status, metadata_json, created_at, updated_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)
        "#,
    )
    .bind(&id)
    .bind(&external_id)
    .bind(&full_name)
    .bind(&email)
    .bind(status.as_str())
    .bind(&metadata_json)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    for gid in &clean_groups {
        sqlx::query("INSERT INTO member_groups (member_id, group_id) VALUES (?1, ?2)")
            .bind(&id)
            .bind(gid)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;

    record_audit(
        &state.pool,
        Some(&actor.user.id),
        &actor.user.username,
        "member.created",
        "member",
        Some(&id),
        json!({ "full_name": full_name, "external_id": external_id }),
        Some(&ip),
    )
    .await?;

    let member = fetch_member_public(&state.pool, &id).await?;
    Ok((StatusCode::CREATED, Json(member)))
}

pub async fn update_member(
    RequireOperatorOrAdmin(actor): RequireOperatorOrAdmin,
    State(state): State<AppState>,
    Path(id): Path<String>,
    ClientIp(ip): ClientIp,
    Json(payload): Json<UpdateMemberRequest>,
) -> Result<Json<MemberPublic>, AppError> {
    let existing: MemberRow = sqlx::query_as(
        "SELECT id, external_id, full_name, email, status, metadata_json, created_at, updated_at FROM members WHERE id = ?1",
    )
    .bind(&id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Member '{id}' not found")))?;

    let new_full_name = match payload.full_name {
        Some(n) => validate_full_name(&n)?,
        None => existing.full_name,
    };
    let new_external_id = match payload.external_id {
        Some(opt) => validate_optional_trimmed(opt, 64, "external_id")?,
        None => existing.external_id,
    };
    let new_email = match payload.email {
        Some(opt) => validate_optional_trimmed(opt, 160, "email")?,
        None => existing.email,
    };
    let new_status = match payload.status {
        Some(s) => s,
        None => MemberStatus::parse(&existing.status)?,
    };

    let new_metadata_json = match payload.metadata {
        Some(meta) => {
            let schema = fetch_custom_field_schema(&state.pool).await?;
            let sanitized = validate_member_metadata(&meta, &schema)?;
            serde_json::to_string(&sanitized)
                .map_err(|e| AppError::Internal(format!("Serialize metadata failed: {e}")))?
        }
        None => existing.metadata_json,
    };

    let clean_groups = match payload.group_ids {
        Some(ref gids) => Some(validate_group_ids_exist(&state.pool, gids).await?),
        None => None,
    };

    let now = Utc::now().to_rfc3339();
    let mut tx = state.pool.begin().await?;
    sqlx::query(
        r#"
        UPDATE members
        SET external_id = ?1, full_name = ?2, email = ?3, status = ?4, metadata_json = ?5, updated_at = ?6
        WHERE id = ?7
        "#,
    )
    .bind(&new_external_id)
    .bind(&new_full_name)
    .bind(&new_email)
    .bind(new_status.as_str())
    .bind(&new_metadata_json)
    .bind(&now)
    .bind(&id)
    .execute(&mut *tx)
    .await?;

    if let Some(ref gids) = clean_groups {
        sqlx::query("DELETE FROM member_groups WHERE member_id = ?1")
            .bind(&id)
            .execute(&mut *tx)
            .await?;
        for gid in gids {
            sqlx::query("INSERT INTO member_groups (member_id, group_id) VALUES (?1, ?2)")
                .bind(&id)
                .bind(gid)
                .execute(&mut *tx)
                .await?;
        }
    }
    tx.commit().await?;

    record_audit(
        &state.pool,
        Some(&actor.user.id),
        &actor.user.username,
        "member.updated",
        "member",
        Some(&id),
        json!({ "status": new_status }),
        Some(&ip),
    )
    .await?;

    let member = fetch_member_public(&state.pool, &id).await?;
    Ok(Json(member))
}

pub async fn delete_member(
    RequireOperatorOrAdmin(actor): RequireOperatorOrAdmin,
    State(state): State<AppState>,
    Path(id): Path<String>,
    ClientIp(ip): ClientIp,
) -> Result<StatusCode, AppError> {
    let existing: MemberRow = sqlx::query_as(
        "SELECT id, external_id, full_name, email, status, metadata_json, created_at, updated_at FROM members WHERE id = ?1",
    )
    .bind(&id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Member '{id}' not found")))?;

    sqlx::query("DELETE FROM members WHERE id = ?1")
        .bind(&id)
        .execute(&state.pool)
        .await?;

    record_audit(
        &state.pool,
        Some(&actor.user.id),
        &actor.user.username,
        "member.deleted",
        "member",
        Some(&id),
        json!({ "full_name": existing.full_name }),
        Some(&ip),
    )
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn enroll_card(
    RequireOperatorOrAdmin(actor): RequireOperatorOrAdmin,
    State(state): State<AppState>,
    Path(member_id): Path<String>,
    ClientIp(ip): ClientIp,
    Json(payload): Json<EnrollCardRequest>,
) -> Result<(StatusCode, Json<CardPublic>), AppError> {
    let exists = sqlx::query("SELECT id FROM members WHERE id = ?1")
        .bind(&member_id)
        .fetch_optional(&state.pool)
        .await?;
    if exists.is_none() {
        return Err(AppError::NotFound(format!("Member '{member_id}' not found")));
    }

    let normalized = normalize_uid(&payload.uid)?;
    let uid_hash = hash_uid(&state.config.uid_hmac_secret, &normalized)?;
    let offline_hash = hash_uid(&state.config.offline_cache_secret, &normalized)?;
    let uid_masked = mask_uid(&normalized);
    let label = validate_optional_trimmed(payload.label, 64, "label")?;
    let expires_at = validate_optional_rfc3339(payload.expires_at, "expires_at")?;

    let card_id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        INSERT INTO cards (id, member_id, uid_hash, offline_hash, uid_masked, label, is_active, expires_at, created_at, updated_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?8, ?8)
        "#,
    )
    .bind(&card_id)
    .bind(&member_id)
    .bind(&uid_hash)
    .bind(&offline_hash)
    .bind(&uid_masked)
    .bind(&label)
    .bind(&expires_at)
    .bind(&now)
    .execute(&state.pool)
    .await?;

    let row: CardRow = sqlx::query_as(
        "SELECT id, member_id, uid_hash, offline_hash, uid_masked, label, is_active, expires_at, created_at, updated_at FROM cards WHERE id = ?1",
    )
    .bind(&card_id)
    .fetch_one(&state.pool)
    .await?;

    record_audit(
        &state.pool,
        Some(&actor.user.id),
        &actor.user.username,
        "card.enrolled",
        "card",
        Some(&card_id),
        json!({ "member_id": member_id, "uid_masked": uid_masked }),
        Some(&ip),
    )
    .await?;

    Ok((StatusCode::CREATED, Json(CardPublic::from(row))))
}

pub async fn update_card(
    RequireOperatorOrAdmin(actor): RequireOperatorOrAdmin,
    State(state): State<AppState>,
    Path(card_id): Path<String>,
    ClientIp(ip): ClientIp,
    Json(payload): Json<UpdateCardRequest>,
) -> Result<Json<CardPublic>, AppError> {
    let existing: CardRow = sqlx::query_as(
        "SELECT id, member_id, uid_hash, offline_hash, uid_masked, label, is_active, expires_at, created_at, updated_at FROM cards WHERE id = ?1",
    )
    .bind(&card_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Card '{card_id}' not found")))?;

    let new_label = match payload.label {
        Some(opt) => validate_optional_trimmed(opt, 64, "label")?,
        None => existing.label,
    };
    let new_is_active = payload.is_active.unwrap_or(existing.is_active == 1);
    let new_expires_at = match payload.expires_at {
        Some(opt) => validate_optional_rfc3339(opt, "expires_at")?,
        None => existing.expires_at,
    };
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        "UPDATE cards SET label = ?1, is_active = ?2, expires_at = ?3, updated_at = ?4 WHERE id = ?5",
    )
    .bind(&new_label)
    .bind(if new_is_active { 1 } else { 0 })
    .bind(&new_expires_at)
    .bind(&now)
    .bind(&card_id)
    .execute(&state.pool)
    .await?;

    let updated: CardRow = sqlx::query_as(
        "SELECT id, member_id, uid_hash, offline_hash, uid_masked, label, is_active, expires_at, created_at, updated_at FROM cards WHERE id = ?1",
    )
    .bind(&card_id)
    .fetch_one(&state.pool)
    .await?;

    record_audit(
        &state.pool,
        Some(&actor.user.id),
        &actor.user.username,
        "card.updated",
        "card",
        Some(&card_id),
        json!({ "is_active": new_is_active }),
        Some(&ip),
    )
    .await?;

    Ok(Json(CardPublic::from(updated)))
}

pub async fn delete_card(
    RequireOperatorOrAdmin(actor): RequireOperatorOrAdmin,
    State(state): State<AppState>,
    Path(card_id): Path<String>,
    ClientIp(ip): ClientIp,
) -> Result<StatusCode, AppError> {
    let existing: CardRow = sqlx::query_as(
        "SELECT id, member_id, uid_hash, offline_hash, uid_masked, label, is_active, expires_at, created_at, updated_at FROM cards WHERE id = ?1",
    )
    .bind(&card_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Card '{card_id}' not found")))?;

    sqlx::query("DELETE FROM cards WHERE id = ?1")
        .bind(&card_id)
        .execute(&state.pool)
        .await?;

    record_audit(
        &state.pool,
        Some(&actor.user.id),
        &actor.user.username,
        "card.deleted",
        "card",
        Some(&card_id),
        json!({ "member_id": existing.member_id, "uid_masked": existing.uid_masked }),
        Some(&ip),
    )
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn export_members_csv(
    _auth: RequireOperatorOrAdmin,
    State(state): State<AppState>,
) -> Result<impl IntoResponse, AppError> {
    let schema = fetch_custom_field_schema(&state.pool).await?;
    let rows: Vec<MemberRow> = sqlx::query_as(
        "SELECT id, external_id, full_name, email, status, metadata_json, created_at, updated_at FROM members ORDER BY full_name ASC",
    )
    .fetch_all(&state.pool)
    .await?;

    let members = hydrate_members(&state.pool, rows).await?;

    let mut wtr = csv::Writer::from_writer(Vec::new());
    let mut headers = vec![
        "id".to_string(),
        "external_id".to_string(),
        "full_name".to_string(),
        "email".to_string(),
        "status".to_string(),
        "groups".to_string(),
        "cards_masked".to_string(),
    ];
    for field in &schema {
        headers.push(field.key.clone());
    }
    wtr.write_record(&headers)
        .map_err(|e| AppError::Internal(format!("CSV write header failed: {e}")))?;

    for m in members {
        let groups_joined = m
            .groups
            .iter()
            .map(|g| g.name.as_str())
            .collect::<Vec<_>>()
            .join(";");
        let cards_joined = m
            .cards
            .iter()
            .map(|c| c.uid_masked.as_str())
            .collect::<Vec<_>>()
            .join(";");

        let mut record = vec![
            m.id,
            m.external_id.unwrap_or_default(),
            m.full_name,
            m.email.unwrap_or_default(),
            m.status.as_str().to_string(),
            groups_joined,
            cards_joined,
        ];
        for field in &schema {
            let cell = match m.metadata.get(&field.key) {
                None | Some(Value::Null) => String::new(),
                Some(Value::String(s)) => s.clone(),
                Some(Value::Bool(b)) => b.to_string(),
                Some(Value::Number(n)) => n.to_string(),
                Some(other) => other.to_string(),
            };
            record.push(cell);
        }
        wtr.write_record(&record)
            .map_err(|e| AppError::Internal(format!("CSV write row failed: {e}")))?;
    }

    let bytes = wtr
        .into_inner()
        .map_err(|e| AppError::Internal(format!("CSV flush failed: {e}")))?;

    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"members.csv\"",
            ),
        ],
        bytes,
    ))
}

fn parse_csv_value_for_field(raw: &str, field: &CustomFieldDefinition) -> Result<Value, String> {
    let trimmed = raw.trim();
    match field.field_type {
        CustomFieldType::Text | CustomFieldType::Date | CustomFieldType::Select => {
            Ok(Value::String(trimmed.to_string()))
        }
        CustomFieldType::Number => {
            let num: f64 = trimmed
                .parse()
                .map_err(|_| format!("Field '{}' expects a number, got '{trimmed}'", field.key))?;
            serde_json::Number::from_f64(num)
                .map(Value::Number)
                .ok_or_else(|| format!("Field '{}' must be a finite number", field.key))
        }
        CustomFieldType::Boolean => match trimmed.to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" => Ok(Value::Bool(true)),
            "false" | "0" | "no" => Ok(Value::Bool(false)),
            _ => Err(format!(
                "Field '{}' expects true/false, got '{trimmed}'",
                field.key
            )),
        },
    }
}

pub async fn import_members_csv(
    RequireOperatorOrAdmin(actor): RequireOperatorOrAdmin,
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<CsvImportResponse>, AppError> {
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();

    let csv_text = if content_type.contains("application/json") || body.first() == Some(&b'{') {
        let req: CsvImportJsonRequest = serde_json::from_slice(&body)
            .map_err(|e| AppError::BadRequest(format!("Invalid JSON payload: {e}")))?;
        req.csv
    } else {
        String::from_utf8(body.to_vec())
            .map_err(|_| AppError::BadRequest("CSV body must be valid UTF-8".to_string()))?
    };

    if csv_text.trim().is_empty() {
        return Err(AppError::BadRequest("CSV content is empty".to_string()));
    }

    let schema = fetch_custom_field_schema(&state.pool).await?;
    let mut reader = csv::ReaderBuilder::new()
        .trim(csv::Trim::Headers)
        .from_reader(csv_text.as_bytes());

    let csv_headers: Vec<String> = reader
        .headers()
        .map_err(|e| AppError::BadRequest(format!("Invalid CSV headers: {e}")))?
        .iter()
        .map(|h| h.trim().to_string())
        .collect();

    if !csv_headers.iter().any(|h| h == "full_name") {
        return Err(AppError::BadRequest(
            "CSV must include a 'full_name' column".to_string(),
        ));
    }

    let mut group_cache: HashMap<String, String> = HashMap::new();
    let existing_groups = sqlx::query("SELECT id, name FROM groups")
        .fetch_all(&state.pool)
        .await?;
    for g in existing_groups {
        let gid: String = g.try_get("id")?;
        let gname: String = g.try_get("name")?;
        group_cache.insert(gname.to_ascii_lowercase(), gid);
    }

    let mut created = 0usize;
    let mut updated = 0usize;
    let mut cards_enrolled = 0usize;
    let mut errors = Vec::new();

    for (idx, record_res) in reader.records().enumerate() {
        let row_num = idx + 2; // 1-indexed including header
        let record = match record_res {
            Ok(r) => r,
            Err(e) => {
                errors.push(CsvImportRowError {
                    row: row_num,
                    message: format!("CSV parse error: {e}"),
                });
                continue;
            }
        };

        let mut cols: HashMap<&str, &str> = HashMap::new();
        for (i, hdr) in csv_headers.iter().enumerate() {
            if let Some(val) = record.get(i) {
                cols.insert(hdr.as_str(), val.trim());
            }
        }

        let full_name_raw = cols.get("full_name").copied().unwrap_or("");
        let full_name = match validate_full_name(full_name_raw) {
            Ok(n) => n,
            Err(e) => {
                errors.push(CsvImportRowError {
                    row: row_num,
                    message: e.to_string(),
                });
                continue;
            }
        };

        let external_id = cols
            .get("external_id")
            .copied()
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let email = cols
            .get("email")
            .copied()
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let status_raw = cols.get("status").copied().filter(|s| !s.is_empty()).unwrap_or("active");
        let status = match MemberStatus::parse(status_raw) {
            Ok(s) => s,
            Err(e) => {
                errors.push(CsvImportRowError {
                    row: row_num,
                    message: e.to_string(),
                });
                continue;
            }
        };

        // Build metadata from custom fields present in CSV
        let mut meta_map = Map::new();
        let mut meta_parse_err = None;
        for field in &schema {
            if let Some(&cell) = cols.get(field.key.as_str()) {
                if !cell.is_empty() {
                    match parse_csv_value_for_field(cell, field) {
                        Ok(val) => {
                            meta_map.insert(field.key.clone(), val);
                        }
                        Err(msg) => {
                            meta_parse_err = Some(msg);
                            break;
                        }
                    }
                }
            }
        }
        if let Some(msg) = meta_parse_err {
            errors.push(CsvImportRowError {
                row: row_num,
                message: msg,
            });
            continue;
        }
        let validated_meta = match validate_member_metadata(&Value::Object(meta_map), &schema) {
            Ok(v) => v,
            Err(AppError::Validation(msgs)) => {
                errors.push(CsvImportRowError {
                    row: row_num,
                    message: msgs.join("; "),
                });
                continue;
            }
            Err(e) => {
                errors.push(CsvImportRowError {
                    row: row_num,
                    message: e.to_string(),
                });
                continue;
            }
        };
        let metadata_json = serde_json::to_string(&validated_meta)
            .unwrap_or_else(|_| "{}".to_string());

        // Optional card UID
        let card_parsed = match cols.get("card_uid").copied().filter(|s| !s.is_empty()) {
            Some(raw_uid) => match normalize_uid(raw_uid) {
                Ok(norm) => Some(norm),
                Err(e) => {
                    errors.push(CsvImportRowError {
                        row: row_num,
                        message: e.to_string(),
                    });
                    continue;
                }
            },
            None => None,
        };

        // Resolve or create groups
        let group_names: Vec<&str> = cols
            .get("groups")
            .copied()
            .unwrap_or("")
            .split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();

        let now = Utc::now().to_rfc3339();
        let mut row_tx = state.pool.begin().await?;

        let mut resolved_group_ids = Vec::new();
        for gname in group_names {
            let key = gname.to_ascii_lowercase();
            if let Some(gid) = group_cache.get(&key) {
                resolved_group_ids.push(gid.clone());
            } else {
                let new_gid = Uuid::new_v4().to_string();
                sqlx::query(
                    "INSERT INTO groups (id, name, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
                )
                .bind(&new_gid)
                .bind(gname)
                .bind(&now)
                .execute(&mut *row_tx)
                .await?;
                group_cache.insert(key, new_gid.clone());
                resolved_group_ids.push(new_gid);
            }
        }

        // Upsert by external_id if present
        let existing_id: Option<String> = if let Some(ref ext_id) = external_id {
            sqlx::query("SELECT id FROM members WHERE external_id = ?1")
                .bind(ext_id)
                .fetch_optional(&mut *row_tx)
                .await?
                .map(|r| r.try_get("id"))
                .transpose()?
        } else {
            None
        };

        let member_id = if let Some(eid) = existing_id {
            sqlx::query(
                "UPDATE members SET full_name = ?1, email = ?2, status = ?3, metadata_json = ?4, updated_at = ?5 WHERE id = ?6",
            )
            .bind(&full_name)
            .bind(&email)
            .bind(status.as_str())
            .bind(&metadata_json)
            .bind(&now)
            .bind(&eid)
            .execute(&mut *row_tx)
            .await?;
            updated += 1;
            eid
        } else {
            let new_mid = Uuid::new_v4().to_string();
            sqlx::query(
                "INSERT INTO members (id, external_id, full_name, email, status, metadata_json, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
            )
            .bind(&new_mid)
            .bind(&external_id)
            .bind(&full_name)
            .bind(&email)
            .bind(status.as_str())
            .bind(&metadata_json)
            .bind(&now)
            .execute(&mut *row_tx)
            .await?;
            created += 1;
            new_mid
        };

        if cols.contains_key("groups") {
            sqlx::query("DELETE FROM member_groups WHERE member_id = ?1")
                .bind(&member_id)
                .execute(&mut *row_tx)
                .await?;
            for gid in &resolved_group_ids {
                sqlx::query("INSERT OR IGNORE INTO member_groups (member_id, group_id) VALUES (?1, ?2)")
                    .bind(&member_id)
                    .bind(gid)
                    .execute(&mut *row_tx)
                    .await?;
            }
        }

        if let Some(norm_uid) = card_parsed {
            let uid_hash = hash_uid(&state.config.uid_hmac_secret, &norm_uid)?;
            let offline_hash = hash_uid(&state.config.offline_cache_secret, &norm_uid)?;
            let uid_masked = mask_uid(&norm_uid);

            let card_exists = sqlx::query("SELECT member_id FROM cards WHERE uid_hash = ?1")
                .bind(&uid_hash)
                .fetch_optional(&mut *row_tx)
                .await?;

            match card_exists {
                Some(r) => {
                    let owner: String = r.try_get("member_id")?;
                    if owner != member_id {
                        errors.push(CsvImportRowError {
                            row: row_num,
                            message: "Card UID is already assigned to a different member".to_string(),
                        });
                        row_tx.rollback().await?;
                        continue;
                    }
                }
                None => {
                    let cid = Uuid::new_v4().to_string();
                    sqlx::query(
                        "INSERT INTO cards (id, member_id, uid_hash, offline_hash, uid_masked, label, is_active, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, 'Imported', 1, ?6, ?6)",
                    )
                    .bind(&cid)
                    .bind(&member_id)
                    .bind(&uid_hash)
                    .bind(&offline_hash)
                    .bind(&uid_masked)
                    .bind(&now)
                    .execute(&mut *row_tx)
                    .await?;
                    cards_enrolled += 1;
                }
            }
        }

        row_tx.commit().await?;
    }

    record_audit(
        &state.pool,
        Some(&actor.user.id),
        &actor.user.username,
        "member.csv_imported",
        "member",
        None,
        json!({ "created": created, "updated": updated, "cards_enrolled": cards_enrolled, "error_count": errors.len() }),
        Some(&ip),
    )
    .await?;

    Ok(Json(CsvImportResponse {
        created,
        updated,
        cards_enrolled,
        errors,
    }))
}
