#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

pub mod audit;
pub mod auth;
pub mod config;
pub mod crypto;
pub mod db;
pub mod error;
pub mod middleware;
pub mod models;
pub mod routes;
pub mod services;

use std::sync::Arc;
use std::time::Duration;

use axum::{
    extract::DefaultBodyLimit,
    http::{header, HeaderValue, Method},
    routing::{delete, get, patch, post},
    Router,
};
use sqlx::SqlitePool;
use tokio::sync::broadcast;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

use crate::config::AppConfig;
use crate::middleware::rate_limit::RateLimiter;
use crate::services::enrollment::EnrollmentCoordinator;
use crate::services::realtime::WsEvent;

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub config: AppConfig,
    pub login_limiter: Arc<RateLimiter>,
    pub scan_limiter: Arc<RateLimiter>,
    pub ws_tx: broadcast::Sender<WsEvent>,
    pub enrollment: Arc<EnrollmentCoordinator>,
    pub http_client: reqwest::Client,
}

impl AppState {
    pub fn new(pool: SqlitePool, config: AppConfig) -> Self {
        let login_limiter = Arc::new(RateLimiter::new(
            config.login_rate_limit_per_min,
            Duration::from_secs(60),
        ));
        let scan_limiter = Arc::new(RateLimiter::new(
            config.scan_rate_limit_per_min,
            Duration::from_secs(60),
        ));
        let (ws_tx, _) = broadcast::channel(512);
        let enrollment = Arc::new(EnrollmentCoordinator::new());
        let http_client = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .user_agent(concat!("EggmanAccess/", env!("CARGO_PKG_VERSION")))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());

        Self {
            pool,
            config,
            login_limiter,
            scan_limiter,
            ws_tx,
            enrollment,
            http_client,
        }
    }
}

pub fn build_router(state: AppState) -> Router {
    let api_router = Router::new()
        // Health & Auth
        .route("/health", get(routes::health::health_check))
        .route("/auth/status", get(routes::auth::auth_status))
        .route("/auth/setup", post(routes::auth::initial_setup))
        .route("/auth/login", post(routes::auth::login))
        .route("/auth/logout", post(routes::auth::logout))
        .route("/auth/me", get(routes::auth::me))
        // Users & Settings
        .route(
            "/users",
            get(routes::users::list_users).post(routes::users::create_user),
        )
        .route(
            "/users/{id}",
            patch(routes::users::update_user).delete(routes::users::delete_user),
        )
        .route("/settings/public", get(routes::settings::get_public_settings))
        .route(
            "/settings",
            get(routes::settings::get_settings).put(routes::settings::update_settings),
        )
        // Groups
        .route(
            "/groups",
            get(routes::groups::list_groups).post(routes::groups::create_group),
        )
        .route(
            "/groups/{id}",
            patch(routes::groups::update_group).delete(routes::groups::delete_group),
        )
        // Members & Cards
        .route(
            "/members",
            get(routes::members::list_members).post(routes::members::create_member),
        )
        .route("/members/export.csv", get(routes::members::export_members_csv))
        .route("/members/import.csv", post(routes::members::import_members_csv))
        .route(
            "/members/{id}",
            get(routes::members::get_member)
                .patch(routes::members::update_member)
                .delete(routes::members::delete_member),
        )
        .route("/members/{id}/cards", post(routes::members::enroll_card))
        .route(
            "/cards/{id}",
            patch(routes::members::update_card).delete(routes::members::delete_card),
        )
        // Zones, Access Rules & Kiosk
        .route(
            "/zones",
            get(routes::zones::list_zones).post(routes::zones::create_zone),
        )
        .route(
            "/zones/{id}",
            get(routes::zones::get_zone_detail)
                .patch(routes::zones::update_zone)
                .delete(routes::zones::delete_zone),
        )
        .route(
            "/zones/{id}/occupancy-override",
            post(routes::zones::occupancy_override),
        )
        .route(
            "/zones/{id}/rules",
            get(routes::zones::list_zone_rules).post(routes::zones::create_zone_rule),
        )
        .route(
            "/zones/{id}/rules/{rule_id}",
            delete(routes::zones::delete_zone_rule),
        )
        .route("/kiosk/zones", get(routes::zones::list_kiosk_zones))
        .route("/kiosk/zones/{id}", get(routes::zones::get_kiosk_zone))
        // Devices, Scans, Commands & Allowlist
        .route(
            "/devices",
            get(routes::devices::list_devices).post(routes::devices::provision_device),
        )
        .route("/devices/{id}", patch(routes::devices::update_device))
        .route("/devices/{id}/revoke", post(routes::devices::revoke_device))
        .route(
            "/devices/{id}/rotate-token",
            post(routes::devices::rotate_device_token),
        )
        .route("/devices/{id}/pulse", post(routes::scans::trigger_relay_pulse))
        .route(
            "/devices/{id}/enroll-mode",
            post(routes::scans::start_enroll_mode).delete(routes::scans::cancel_enroll_mode),
        )
        .route("/device/me", get(routes::devices::device_me))
        .route("/device/scan", post(routes::scans::device_scan))
        .route("/device/scans/batch", post(routes::scans::device_scans_batch))
        .route("/device/heartbeat", post(routes::scans::device_heartbeat))
        .route("/device/allowlist", get(routes::scans::device_allowlist))
        // Logs, Reports, System & Audit
        .route("/scan-logs", get(routes::reports::list_scan_logs))
        .route("/scan-logs/export.csv", get(routes::reports::export_scan_logs_csv))
        .route("/reports/attendance", get(routes::reports::get_attendance_report))
        .route(
            "/reports/attendance/export.csv",
            get(routes::reports::export_attendance_csv),
        )
        .route("/system/backup", get(routes::reports::export_sqlite_backup))
        .route(
            "/system/retention-cleanup",
            post(routes::reports::trigger_retention_cleanup),
        )
        .route("/audit-logs", get(routes::audit::list_audit_logs))
        // Webhooks
        .route(
            "/webhooks",
            get(routes::webhooks::list_webhooks).post(routes::webhooks::create_webhook),
        )
        .route(
            "/webhooks/{id}",
            patch(routes::webhooks::update_webhook).delete(routes::webhooks::delete_webhook),
        )
        .route("/webhooks/{id}/test", post(routes::webhooks::test_webhook))
        // WebSockets
        .route("/ws", get(routes::ws::ws_authenticated))
        .route("/kiosk/ws/{zone_id}", get(routes::ws::ws_kiosk_zone));

    let mut app = Router::new()
        .nest("/api/v1", api_router)
        .fallback(routes::frontend::serve_frontend)
        .with_state(state.clone())
        .layer(DefaultBodyLimit::max(4 * 1024 * 1024))
        .layer(TraceLayer::new_for_http());

    if let Some(ref origin) = state.config.cors_origin {
        if let Ok(origin_header) = HeaderValue::from_str(origin) {
            let cors = CorsLayer::new()
                .allow_origin(origin_header)
                .allow_methods([
                    Method::GET,
                    Method::POST,
                    Method::PUT,
                    Method::PATCH,
                    Method::DELETE,
                    Method::OPTIONS,
                ])
                .allow_headers([header::CONTENT_TYPE, header::AUTHORIZATION])
                .allow_credentials(true);
            app = app.layer(cors);
        }
    }

    app
}
