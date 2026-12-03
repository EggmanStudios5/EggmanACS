use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::FromRow;

use crate::error::AppError;
use crate::services::occupancy::TrafficLight;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZoneMode {
    Occupancy,
    Attendance,
    AccessControl,
}

impl ZoneMode {
    pub fn as_str(self) -> &'static str {
        match self {
            ZoneMode::Occupancy => "occupancy",
            ZoneMode::Attendance => "attendance",
            ZoneMode::AccessControl => "access_control",
        }
    }

    pub fn parse(value: &str) -> Result<Self, AppError> {
        match value {
            "occupancy" => Ok(ZoneMode::Occupancy),
            "attendance" => Ok(ZoneMode::Attendance),
            "access_control" => Ok(ZoneMode::AccessControl),
            _ => Err(AppError::BadRequest(format!(
                "Invalid zone mode '{value}'; expected occupancy, attendance, or access_control"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemberStatus {
    Active,
    Suspended,
}

impl MemberStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            MemberStatus::Active => "active",
            MemberStatus::Suspended => "suspended",
        }
    }

    pub fn parse(value: &str) -> Result<Self, AppError> {
        match value {
            "active" => Ok(MemberStatus::Active),
            "suspended" => Ok(MemberStatus::Suspended),
            _ => Err(AppError::BadRequest(format!(
                "Invalid member status '{value}'; expected active or suspended"
            ))),
        }
    }
}

// ============================================================================
// Groups
// ============================================================================

#[derive(Debug, Clone, FromRow)]
pub struct GroupRow {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupPublic {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub member_count: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateGroupRequest {
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateGroupRequest {
    pub name: Option<String>,
    pub description: Option<Option<String>>,
}

// ============================================================================
// Members & Cards
// ============================================================================

#[derive(Debug, Clone, FromRow)]
pub struct MemberRow {
    pub id: String,
    pub external_id: Option<String>,
    pub full_name: String,
    pub email: Option<String>,
    pub status: String,
    pub metadata_json: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, FromRow)]
pub struct CardRow {
    pub id: String,
    pub member_id: String,
    pub uid_hash: String,
    pub offline_hash: String,
    pub uid_masked: String,
    pub label: Option<String>,
    pub is_active: i64,
    pub expires_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CardPublic {
    pub id: String,
    pub member_id: String,
    pub uid_masked: String,
    pub label: Option<String>,
    pub is_active: bool,
    pub expires_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl From<CardRow> for CardPublic {
    fn from(row: CardRow) -> Self {
        Self {
            id: row.id,
            member_id: row.member_id,
            uid_masked: row.uid_masked,
            label: row.label,
            is_active: row.is_active == 1,
            expires_at: row.expires_at,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupSummary {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemberPublic {
    pub id: String,
    pub external_id: Option<String>,
    pub full_name: String,
    pub email: Option<String>,
    pub status: MemberStatus,
    pub metadata: Value,
    pub groups: Vec<GroupSummary>,
    pub cards: Vec<CardPublic>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Serialize)]
pub struct MemberListResponse {
    pub items: Vec<MemberPublic>,
    pub total: i64,
}

#[derive(Debug, Deserialize)]
pub struct MemberQuery {
    pub q: Option<String>,
    pub status: Option<MemberStatus>,
    pub group_id: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct CreateMemberRequest {
    pub external_id: Option<String>,
    pub full_name: String,
    pub email: Option<String>,
    pub status: Option<MemberStatus>,
    #[serde(default = "default_empty_object")]
    pub metadata: Value,
    #[serde(default)]
    pub group_ids: Vec<String>,
}

fn default_empty_object() -> Value {
    Value::Object(Default::default())
}

#[derive(Debug, Deserialize)]
pub struct UpdateMemberRequest {
    pub external_id: Option<Option<String>>,
    pub full_name: Option<String>,
    pub email: Option<Option<String>>,
    pub status: Option<MemberStatus>,
    pub metadata: Option<Value>,
    pub group_ids: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
pub struct EnrollCardRequest {
    pub uid: String,
    pub label: Option<String>,
    pub expires_at: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateCardRequest {
    pub label: Option<Option<String>>,
    pub is_active: Option<bool>,
    pub expires_at: Option<Option<String>>,
}

#[derive(Debug, Deserialize)]
pub struct CsvImportJsonRequest {
    pub csv: String,
}

#[derive(Debug, Serialize)]
pub struct CsvImportRowError {
    pub row: usize,
    pub message: String,
}

#[derive(Debug, Serialize)]
pub struct CsvImportResponse {
    pub created: usize,
    pub updated: usize,
    pub cards_enrolled: usize,
    pub errors: Vec<CsvImportRowError>,
}

// ============================================================================
// Zones, Rules, Presence & Kiosk
// ============================================================================

#[derive(Debug, Clone, FromRow)]
pub struct ZoneRow {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub mode: String,
    pub max_capacity: Option<i64>,
    pub warn_threshold_pct: i64,
    pub full_threshold_pct: i64,
    pub manual_offset: i64,
    pub kiosk_token: String,
    pub is_active: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZonePublic {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub mode: ZoneMode,
    pub max_capacity: Option<i64>,
    pub warn_threshold_pct: i64,
    pub full_threshold_pct: i64,
    pub manual_offset: i64,
    pub current_occupancy: i64,
    pub traffic_light: TrafficLight,
    pub device_count: i64,
    pub kiosk_token: String,
    pub is_active: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, FromRow)]
pub struct ZoneAccessRuleRow {
    pub id: String,
    pub zone_id: String,
    pub group_id: String,
    pub days_of_week: String,
    pub start_time: String,
    pub end_time: String,
    pub timezone: String,
    pub is_active: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZoneAccessRulePublic {
    pub id: String,
    pub zone_id: String,
    pub group_id: String,
    pub group_name: String,
    pub days_of_week: String,
    pub start_time: String,
    pub end_time: String,
    pub timezone: String,
    pub is_active: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZonePresentMember {
    pub member_id: Option<String>,
    pub full_name: Option<String>,
    pub entered_at: String,
    pub device_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ZoneDetailResponse {
    pub zone: ZonePublic,
    pub present_members: Vec<ZonePresentMember>,
    pub rules: Vec<ZoneAccessRulePublic>,
    pub anonymous_mode: bool,
}

#[derive(Debug, Deserialize)]
pub struct CreateZoneRequest {
    pub name: String,
    pub description: Option<String>,
    pub mode: ZoneMode,
    pub max_capacity: Option<i64>,
    pub warn_threshold_pct: Option<i64>,
    pub full_threshold_pct: Option<i64>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateZoneRequest {
    pub name: Option<String>,
    pub description: Option<Option<String>>,
    pub mode: Option<ZoneMode>,
    pub max_capacity: Option<Option<i64>>,
    pub warn_threshold_pct: Option<i64>,
    pub full_threshold_pct: Option<i64>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct OccupancyOverrideRequest {
    pub count: i64,
    pub clear_presence: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct CreateZoneRuleRequest {
    pub group_id: String,
    pub days_of_week: Option<String>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub timezone: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct KioskZoneView {
    pub zone_id: String,
    pub zone_name: String,
    pub mode: ZoneMode,
    pub current_occupancy: i64,
    pub max_capacity: Option<i64>,
    pub warn_threshold_pct: i64,
    pub full_threshold_pct: i64,
    pub status: TrafficLight,
    pub org_name: String,
    pub logo_url: Option<String>,
    pub accent_color: String,
    pub zone_label: String,
    pub updated_at: String,
}

// ============================================================================
// Scans, Device Commands, Enrollment & Allowlist
// ============================================================================

#[derive(Debug, Deserialize)]
pub struct DeviceScanRequest {
    pub uid: String,
    pub scanned_at: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct OfflineScanItem {
    pub uid: String,
    pub scanned_at: String,
    pub offline_granted: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct DeviceBatchScanRequest {
    pub scans: Vec<OfflineScanItem>,
}

#[derive(Debug, Serialize)]
pub struct DeviceScanResponse {
    pub decision: String,
    pub action: String,
    pub reason: Option<String>,
    pub relay_ms: u32,
    pub current_occupancy: Option<i64>,
    pub max_capacity: Option<i64>,
    pub occupancy_status: Option<TrafficLight>,
    pub enroll_captured: bool,
}

#[derive(Debug, Serialize)]
pub struct DeviceBatchItemResult {
    pub index: usize,
    pub decision: String,
    pub action: String,
    pub reason: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct DeviceBatchScanResponse {
    pub processed: usize,
    pub results: Vec<DeviceBatchItemResult>,
}

#[derive(Debug, Deserialize)]
pub struct DeviceHeartbeatRequest {
    pub firmware_version: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct DeviceCommandOut {
    pub id: String,
    pub command_type: String,
    pub payload: Value,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
pub struct DeviceHeartbeatResponse {
    pub ok: bool,
    pub server_time: String,
    pub enroll_mode_active: bool,
    pub debounce_secs: i64,
    pub commands: Vec<DeviceCommandOut>,
}

#[derive(Debug, Serialize)]
pub struct DeviceAllowlistResponse {
    pub hash_algo: &'static str,
    pub cache_key_hex: String,
    pub zone_id: Option<String>,
    pub generated_at: String,
    pub entries: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct RelayPulseRequest {
    pub duration_ms: Option<u32>,
}

#[derive(Debug, Deserialize)]
pub struct EnrollModeRequest {
    pub duration_secs: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct EnrollModeResponse {
    pub device_id: String,
    pub active: bool,
    pub expires_at: String,
}

// ============================================================================
// Scan Logs & Attendance Reports
// ============================================================================

#[derive(Debug, Deserialize)]
pub struct ScanLogQuery {
    pub from: Option<String>,
    pub to: Option<String>,
    pub zone_id: Option<String>,
    pub member_id: Option<String>,
    pub result: Option<String>,
    pub action: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, FromRow)]
pub struct ScanLogJoinedRow {
    pub id: String,
    pub zone_id: Option<String>,
    pub zone_name: Option<String>,
    pub device_id: Option<String>,
    pub device_name: Option<String>,
    pub member_id: Option<String>,
    pub member_name: Option<String>,
    pub uid_hash: String,
    pub action: String,
    pub result: String,
    pub reason: Option<String>,
    pub is_offline_sync: i64,
    pub scanned_at: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScanLogEntry {
    pub id: String,
    pub zone_id: Option<String>,
    pub zone_name: Option<String>,
    pub device_id: Option<String>,
    pub device_name: Option<String>,
    pub member_id: Option<String>,
    pub member_name: Option<String>,
    pub uid_hash_short: String,
    pub action: String,
    pub result: String,
    pub reason: Option<String>,
    pub is_offline_sync: bool,
    pub scanned_at: String,
    pub created_at: String,
}

impl From<ScanLogJoinedRow> for ScanLogEntry {
    fn from(row: ScanLogJoinedRow) -> Self {
        let short_hash = row.uid_hash.chars().take(12).collect::<String>();
        Self {
            id: row.id,
            zone_id: row.zone_id,
            zone_name: row.zone_name,
            device_id: row.device_id,
            device_name: row.device_name,
            member_id: row.member_id,
            member_name: row.member_name,
            uid_hash_short: short_hash,
            action: row.action,
            result: row.result,
            reason: row.reason,
            is_offline_sync: row.is_offline_sync == 1,
            scanned_at: row.scanned_at,
            created_at: row.created_at,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct ScanLogListResponse {
    pub items: Vec<ScanLogEntry>,
    pub total: i64,
}

#[derive(Debug, Deserialize)]
pub struct AttendanceQuery {
    pub from: Option<String>,
    pub to: Option<String>,
    pub zone_id: Option<String>,
    pub member_id: Option<String>,
}

#[derive(Debug, Clone, FromRow)]
pub struct AttendanceJoinedRow {
    pub id: String,
    pub zone_id: String,
    pub zone_name: String,
    pub member_id: Option<String>,
    pub member_name: Option<String>,
    pub work_date: String,
    pub clock_in_at: String,
    pub clock_out_at: Option<String>,
    pub duration_seconds: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AttendanceSessionEntry {
    pub id: String,
    pub zone_id: String,
    pub zone_name: String,
    pub member_id: Option<String>,
    pub member_name: Option<String>,
    pub work_date: String,
    pub clock_in_at: String,
    pub clock_out_at: Option<String>,
    pub duration_seconds: Option<i64>,
}

impl From<AttendanceJoinedRow> for AttendanceSessionEntry {
    fn from(row: AttendanceJoinedRow) -> Self {
        Self {
            id: row.id,
            zone_id: row.zone_id,
            zone_name: row.zone_name,
            member_id: row.member_id,
            member_name: row.member_name,
            work_date: row.work_date,
            clock_in_at: row.clock_in_at,
            clock_out_at: row.clock_out_at,
            duration_seconds: row.duration_seconds,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AttendanceDailySummary {
    pub work_date: String,
    pub zone_id: String,
    pub zone_name: String,
    pub member_id: Option<String>,
    pub member_name: Option<String>,
    pub total_seconds: i64,
    pub total_hours: f64,
    pub sessions_count: usize,
}

#[derive(Debug, Serialize)]
pub struct AttendanceReportResponse {
    pub sessions: Vec<AttendanceSessionEntry>,
    pub daily_summaries: Vec<AttendanceDailySummary>,
}

// ============================================================================
// Webhooks
// ============================================================================

#[derive(Debug, Clone, FromRow)]
pub struct WebhookRow {
    pub id: String,
    pub name: String,
    pub url: String,
    pub secret: String,
    pub events_json: String,
    pub is_active: i64,
    pub last_status_code: Option<i64>,
    pub last_triggered_at: Option<String>,
    pub last_error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct WebhookPublic {
    pub id: String,
    pub name: String,
    pub url: String,
    pub secret_masked: String,
    pub events: Vec<String>,
    pub is_active: bool,
    pub last_status_code: Option<i64>,
    pub last_triggered_at: Option<String>,
    pub last_error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl TryFrom<WebhookRow> for WebhookPublic {
    type Error = AppError;

    fn try_from(row: WebhookRow) -> Result<Self, Self::Error> {
        let events: Vec<String> = serde_json::from_str(&row.events_json)
            .map_err(|e| AppError::Internal(format!("Corrupt webhook events_json: {e}")))?;
        let suffix = if row.secret.len() >= 4 {
            &row.secret[row.secret.len() - 4..]
        } else {
            ""
        };
        Ok(Self {
            id: row.id,
            name: row.name,
            url: row.url,
            secret_masked: format!("****{suffix}"),
            events,
            is_active: row.is_active == 1,
            last_status_code: row.last_status_code,
            last_triggered_at: row.last_triggered_at,
            last_error: row.last_error,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }
}

#[derive(Debug, Serialize)]
pub struct CreatedWebhookResponse {
    pub webhook: WebhookPublic,
    pub secret: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateWebhookRequest {
    pub name: String,
    pub url: String,
    pub events: Vec<String>,
    pub secret: Option<String>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateWebhookRequest {
    pub name: Option<String>,
    pub url: Option<String>,
    pub events: Option<Vec<String>>,
    pub is_active: Option<bool>,
    pub rotate_secret: Option<bool>,
}
