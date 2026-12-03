use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::error::AppError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceRole {
    In,
    Out,
    Toggle,
    Door,
}

impl DeviceRole {
    pub fn as_str(self) -> &'static str {
        match self {
            DeviceRole::In => "in",
            DeviceRole::Out => "out",
            DeviceRole::Toggle => "toggle",
            DeviceRole::Door => "door",
        }
    }

    pub fn parse(value: &str) -> Result<Self, AppError> {
        match value {
            "in" => Ok(DeviceRole::In),
            "out" => Ok(DeviceRole::Out),
            "toggle" => Ok(DeviceRole::Toggle),
            "door" => Ok(DeviceRole::Door),
            _ => Err(AppError::BadRequest(format!(
                "Invalid device role '{value}'; expected in, out, toggle, or door"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceStatus {
    Active,
    Revoked,
}

impl DeviceStatus {
    pub fn parse(value: &str) -> Result<Self, AppError> {
        match value {
            "active" => Ok(DeviceStatus::Active),
            "revoked" => Ok(DeviceStatus::Revoked),
            _ => Err(AppError::Internal(format!(
                "Unexpected device status '{value}' in database"
            ))),
        }
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct DeviceRow {
    pub id: String,
    pub name: String,
    pub zone_id: Option<String>,
    pub role: String,
    pub token_prefix: String,
    pub status: String,
    pub firmware_version: Option<String>,
    pub ip_address: Option<String>,
    pub last_seen_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DevicePublic {
    pub id: String,
    pub name: String,
    pub zone_id: Option<String>,
    pub role: DeviceRole,
    pub token_prefix: String,
    pub status: DeviceStatus,
    pub firmware_version: Option<String>,
    pub ip_address: Option<String>,
    pub last_seen_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl TryFrom<DeviceRow> for DevicePublic {
    type Error = AppError;

    fn try_from(row: DeviceRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: row.id,
            name: row.name,
            zone_id: row.zone_id,
            role: DeviceRole::parse(&row.role)?,
            token_prefix: row.token_prefix,
            status: DeviceStatus::parse(&row.status)?,
            firmware_version: row.firmware_version,
            ip_address: row.ip_address,
            last_seen_at: row.last_seen_at,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }
}

#[derive(Debug, Deserialize)]
pub struct CreateDeviceRequest {
    pub name: String,
    pub zone_id: Option<String>,
    pub role: DeviceRole,
}

#[derive(Debug, Deserialize)]
pub struct UpdateDeviceRequest {
    pub name: Option<String>,
    pub zone_id: Option<Option<String>>,
    pub role: Option<DeviceRole>,
}

#[derive(Debug, Serialize)]
pub struct ProvisionedDeviceResponse {
    pub device: DevicePublic,
    pub device_token: String,
}

#[derive(Debug, Serialize)]
pub struct DeviceZoneSummary {
    pub id: String,
    pub name: String,
    pub mode: String,
    pub is_active: bool,
}

#[derive(Debug, Serialize)]
pub struct DeviceSelfResponse {
    pub device: DevicePublic,
    pub zone: Option<DeviceZoneSummary>,
    pub debounce_secs: i64,
}
