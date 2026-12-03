use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

use crate::services::occupancy::TrafficLight;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZoneOccupancyPayload {
    pub zone_id: String,
    pub zone_name: String,
    pub current_occupancy: i64,
    pub max_capacity: Option<i64>,
    pub status: TrafficLight,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanBroadcastPayload {
    pub id: String,
    pub zone_id: Option<String>,
    pub zone_name: Option<String>,
    pub device_id: String,
    pub device_name: String,
    pub member_id: Option<String>,
    pub member_name: Option<String>,
    pub uid_masked: Option<String>,
    pub action: String,
    pub result: String,
    pub reason: Option<String>,
    pub scanned_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnrollmentCapturePayload {
    pub device_id: String,
    pub uid: String,
    pub uid_masked: String,
    pub captured_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceStatusPayload {
    pub device_id: String,
    pub device_name: String,
    pub online: bool,
    pub last_seen_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum WsEvent {
    ZoneOccupancyChanged(ZoneOccupancyPayload),
    ScanEvent(ScanBroadcastPayload),
    EnrollmentCaptured(EnrollmentCapturePayload),
    DeviceStatusChanged(DeviceStatusPayload),
}

impl WsEvent {
    pub fn is_kiosk_safe(&self) -> bool {
        matches!(self, WsEvent::ZoneOccupancyChanged(_))
    }

    pub fn kiosk_zone_id(&self) -> Option<&str> {
        match self {
            WsEvent::ZoneOccupancyChanged(p) => Some(&p.zone_id),
            _ => None,
        }
    }
}

pub fn publish_ws(tx: &broadcast::Sender<WsEvent>, event: WsEvent) {
    let _ = tx.send(event);
}
