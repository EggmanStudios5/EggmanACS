use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::crypto::generate_random_hex;
use crate::error::AppError;

const MIN_SECRET_LEN: usize = 32;

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub bind_addr: String,
    pub database_url: String,
    pub jwt_secret: Vec<u8>,
    pub uid_hmac_secret: Vec<u8>,
    pub device_token_secret: Vec<u8>,
    pub offline_cache_secret: Vec<u8>,
    pub jwt_ttl_secs: u64,
    pub cookie_secure: bool,
    pub trust_proxy: bool,
    pub cors_origin: Option<String>,
    pub bootstrap_admin_user: String,
    pub bootstrap_admin_pass: Option<String>,
    pub login_rate_limit_per_min: usize,
    pub scan_rate_limit_per_min: usize,
}

#[derive(Debug, Serialize, Deserialize)]
struct PersistedSecrets {
    jwt_secret: String,
    uid_hmac_secret: String,
    device_token_secret: String,
    offline_cache_secret: String,
}

impl AppConfig {
    pub fn from_env() -> Result<Self, AppError> {
        let bind_addr =
            std::env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".to_string());
        let database_url = std::env::var("DATABASE_URL")
            .unwrap_or_else(|_| "sqlite:./data/eggman-access.db".to_string());

        let jwt_ttl_secs = parse_env_u64("JWT_TTL_SECS", 28_800)?;
        let cookie_secure = parse_env_bool("COOKIE_SECURE", false)?;
        let trust_proxy = parse_env_bool("TRUST_PROXY", false)?;
        let cors_origin = std::env::var("CORS_ORIGIN")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let bootstrap_admin_user = std::env::var("BOOTSTRAP_ADMIN_USER")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "admin".to_string());
        let bootstrap_admin_pass = std::env::var("BOOTSTRAP_ADMIN_PASS")
            .ok()
            .filter(|s| !s.is_empty());

        let login_rate_limit_per_min = parse_env_usize("LOGIN_RATE_LIMIT_PER_MIN", 10)?;
        let scan_rate_limit_per_min = parse_env_usize("SCAN_RATE_LIMIT_PER_MIN", 120)?;

        let secrets_path = resolve_secrets_path(&database_url);
        let (jwt_secret, uid_hmac_secret, device_token_secret, offline_cache_secret) =
            load_or_init_secrets(&secrets_path)?;

        Ok(Self {
            bind_addr,
            database_url,
            jwt_secret: jwt_secret.into_bytes(),
            uid_hmac_secret: uid_hmac_secret.into_bytes(),
            device_token_secret: device_token_secret.into_bytes(),
            offline_cache_secret: offline_cache_secret.into_bytes(),
            jwt_ttl_secs,
            cookie_secure,
            trust_proxy,
            cors_origin,
            bootstrap_admin_user,
            bootstrap_admin_pass,
            login_rate_limit_per_min,
            scan_rate_limit_per_min,
        })
    }

    /// Creates an isolated in-memory configuration suitable for automated tests.
    pub fn for_test() -> Self {
        Self {
            bind_addr: "127.0.0.1:0".to_string(),
            database_url: "sqlite::memory:".to_string(),
            jwt_secret: b"test-jwt-secret-must-be-at-least-32-bytes-long!".to_vec(),
            uid_hmac_secret: b"test-uid-hmac-secret-at-least-32-bytes-long!".to_vec(),
            device_token_secret: b"test-device-token-secret-at-least-32-bytes!".to_vec(),
            offline_cache_secret: b"test-offline-cache-secret-at-least-32-bytes!".to_vec(),
            jwt_ttl_secs: 3600,
            cookie_secure: false,
            trust_proxy: false,
            cors_origin: None,
            bootstrap_admin_user: "admin".to_string(),
            bootstrap_admin_pass: None,
            login_rate_limit_per_min: 10,
            scan_rate_limit_per_min: 120,
        }
    }
}

fn parse_env_u64(key: &str, default: u64) -> Result<u64, AppError> {
    match std::env::var(key) {
        Ok(val) if !val.trim().is_empty() => val.trim().parse::<u64>().map_err(|_| {
            AppError::BadRequest(format!("Environment variable {key} must be a positive integer"))
        }),
        _ => Ok(default),
    }
}

fn parse_env_usize(key: &str, default: usize) -> Result<usize, AppError> {
    match std::env::var(key) {
        Ok(val) if !val.trim().is_empty() => val.trim().parse::<usize>().map_err(|_| {
            AppError::BadRequest(format!("Environment variable {key} must be a positive integer"))
        }),
        _ => Ok(default),
    }
}

fn parse_env_bool(key: &str, default: bool) -> Result<bool, AppError> {
    match std::env::var(key) {
        Ok(val) if !val.trim().is_empty() => match val.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" => Ok(true),
            "0" | "false" | "no" => Ok(false),
            _ => Err(AppError::BadRequest(format!(
                "Environment variable {key} must be true/false"
            ))),
        },
        _ => Ok(default),
    }
}

pub fn sqlite_file_path(database_url: &str) -> Option<PathBuf> {
    let trimmed = database_url.trim();
    if trimmed == "sqlite::memory:" || trimmed.starts_with("sqlite://:memory:") {
        return None;
    }
    let path_part = trimmed
        .strip_prefix("sqlite://")
        .or_else(|| trimmed.strip_prefix("sqlite:"))
        .unwrap_or(trimmed);
    let path_without_query = path_part.split('?').next().unwrap_or(path_part);
    if path_without_query.is_empty() || path_without_query == ":memory:" {
        return None;
    }
    Some(PathBuf::from(path_without_query))
}

fn resolve_secrets_path(database_url: &str) -> PathBuf {
    if let Some(db_path) = sqlite_file_path(database_url) {
        if let Some(parent) = db_path.parent() {
            if !parent.as_os_str().is_empty() {
                return parent.join(".eggman_secrets.json");
            }
        }
    }
    PathBuf::from("./data/.eggman_secrets.json")
}

fn read_validated_env_secret(key: &str) -> Result<Option<String>, AppError> {
    match std::env::var(key) {
        Ok(val) => {
            let trimmed = val.trim();
            if trimmed.is_empty() {
                return Ok(None);
            }
            if trimmed.len() < MIN_SECRET_LEN {
                return Err(AppError::BadRequest(format!(
                    "{key} must be at least {MIN_SECRET_LEN} characters long"
                )));
            }
            Ok(Some(trimmed.to_string()))
        }
        Err(_) => Ok(None),
    }
}

fn load_or_init_secrets(path: &Path) -> Result<(String, String, String, String), AppError> {
    let env_jwt = read_validated_env_secret("JWT_SECRET")?;
    let env_uid = read_validated_env_secret("UID_HMAC_SECRET")?;
    let env_dev = read_validated_env_secret("DEVICE_TOKEN_SECRET")?;
    let env_offline = read_validated_env_secret("OFFLINE_CACHE_SECRET")?;

    if let (Some(j), Some(u), Some(d), Some(o)) = (
        env_jwt.clone(),
        env_uid.clone(),
        env_dev.clone(),
        env_offline.clone(),
    ) {
        return Ok((j, u, d, o));
    }

    let existing: Option<PersistedSecrets> = if path.exists() {
        let raw = fs::read_to_string(path).map_err(|e| {
            AppError::Internal(format!("Failed to read secrets file {}: {e}", path.display()))
        })?;
        let parsed: PersistedSecrets = serde_json::from_str(&raw).map_err(|e| {
            AppError::Internal(format!(
                "Failed to parse secrets file {}: {e}",
                path.display()
            ))
        })?;
        Some(parsed)
    } else {
        None
    };

    let mut changed = existing.is_none();
    let jwt_secret = match env_jwt {
        Some(v) => v,
        None => match existing.as_ref().filter(|s| s.jwt_secret.len() >= MIN_SECRET_LEN) {
            Some(s) => s.jwt_secret.clone(),
            None => {
                changed = true;
                generate_random_hex(32)
            }
        },
    };
    let uid_hmac_secret = match env_uid {
        Some(v) => v,
        None => match existing
            .as_ref()
            .filter(|s| s.uid_hmac_secret.len() >= MIN_SECRET_LEN)
        {
            Some(s) => s.uid_hmac_secret.clone(),
            None => {
                changed = true;
                generate_random_hex(32)
            }
        },
    };
    let device_token_secret = match env_dev {
        Some(v) => v,
        None => match existing
            .as_ref()
            .filter(|s| s.device_token_secret.len() >= MIN_SECRET_LEN)
        {
            Some(s) => s.device_token_secret.clone(),
            None => {
                changed = true;
                generate_random_hex(32)
            }
        },
    };
    let offline_cache_secret = match env_offline {
        Some(v) => v,
        None => match existing
            .as_ref()
            .filter(|s| s.offline_cache_secret.len() >= MIN_SECRET_LEN)
        {
            Some(s) => s.offline_cache_secret.clone(),
            None => {
                changed = true;
                generate_random_hex(32)
            }
        },
    };

    if changed {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| {
                    AppError::Internal(format!(
                        "Failed to create secrets directory {}: {e}",
                        parent.display()
                    ))
                })?;
            }
        }
        let persisted = PersistedSecrets {
            jwt_secret: jwt_secret.clone(),
            uid_hmac_secret: uid_hmac_secret.clone(),
            device_token_secret: device_token_secret.clone(),
            offline_cache_secret: offline_cache_secret.clone(),
        };
        let json = serde_json::to_string_pretty(&persisted)
            .map_err(|e| AppError::Internal(format!("Failed to serialize secrets: {e}")))?;
        fs::write(path, json).map_err(|e| {
            AppError::Internal(format!("Failed to write secrets file {}: {e}", path.display()))
        })?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let perms = fs::Permissions::from_mode(0o600);
            if let Err(err) = fs::set_permissions(path, perms) {
                tracing::warn!(error = %err, path = %path.display(), "Could not chmod secrets file to 0600");
            }
        }
        tracing::info!(path = %path.display(), "Initialized persisted cryptographic secrets");
    }

    Ok((
        jwt_secret,
        uid_hmac_secret,
        device_token_secret,
        offline_cache_secret,
    ))
}
