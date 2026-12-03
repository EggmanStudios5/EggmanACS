use std::collections::HashMap;
use std::sync::Mutex;

use chrono::{DateTime, Duration, Utc};

#[derive(Debug, Clone)]
pub struct EnrollmentSession {
    pub device_id: String,
    pub started_by_user_id: String,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Default)]
pub struct EnrollmentCoordinator {
    sessions: Mutex<HashMap<String, EnrollmentSession>>,
}

impl EnrollmentCoordinator {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn activate(&self, device_id: &str, user_id: &str, duration_secs: u64) -> DateTime<Utc> {
        let clamped_secs = i64::try_from(duration_secs.clamp(5, 120)).unwrap_or(30);
        let now = Utc::now();
        let expires_at = now + Duration::seconds(clamped_secs);

        let mut map = match self.sessions.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        map.retain(|_, s| s.expires_at > now);
        map.insert(
            device_id.to_string(),
            EnrollmentSession {
                device_id: device_id.to_string(),
                started_by_user_id: user_id.to_string(),
                expires_at,
            },
        );
        expires_at
    }

    pub fn cancel(&self, device_id: &str) {
        let mut map = match self.sessions.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        map.remove(device_id);
    }

    pub fn is_active(&self, device_id: &str) -> Option<DateTime<Utc>> {
        let now = Utc::now();
        let mut map = match self.sessions.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        map.retain(|_, s| s.expires_at > now);
        map.get(device_id).map(|s| s.expires_at)
    }

    pub fn take_if_active(&self, device_id: &str) -> Option<EnrollmentSession> {
        let now = Utc::now();
        let mut map = match self.sessions.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        map.retain(|_, s| s.expires_at > now);
        map.remove(device_id)
    }
}
