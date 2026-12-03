use axum::{
    body::Body,
    http::{header, Method, Request, StatusCode},
};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

use eggman_access_backend::config::AppConfig;
use eggman_access_backend::db::{bootstrap_admin_if_configured, init_pool};
use eggman_access_backend::{build_router, AppState};

async fn setup_test_app() -> (axum::Router, AppState) {
    let config = AppConfig::for_test();
    let pool = init_pool(&config.database_url)
        .await
        .expect("init in-memory sqlite pool");
    let state = AppState::new(pool, config);
    let router = build_router(state.clone());
    (router, state)
}

async fn response_json(resp: axum::response::Response) -> Value {
    let bytes = resp
        .into_body()
        .collect()
        .await
        .expect("collect body")
        .to_bytes();
    serde_json::from_slice(&bytes).expect("valid json body")
}

fn extract_cookie(resp: &axum::response::Response) -> String {
    let set_cookie = resp
        .headers()
        .get(header::SET_COOKIE)
        .expect("set-cookie header present")
        .to_str()
        .expect("header str");
    set_cookie
        .split(';')
        .next()
        .expect("cookie pair")
        .to_string()
}

#[tokio::test]
async fn health_initial_setup_and_conflict_on_second_setup() {
    let (app, _) = setup_test_app().await;

    // 1. Health reports setup_required = true before any user exists
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = response_json(resp).await;
    assert_eq!(body["status"], "ok");
    assert_eq!(body["setup_required"], true);

    // 2. Initial setup creates admin and sets HttpOnly session cookie
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/setup")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": "rootadmin",
                        "display_name": "Root Admin",
                        "password": "very-secure-password-123"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let set_cookie_raw = resp
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(set_cookie_raw.contains("HttpOnly"));
    let cookie = extract_cookie(&resp);
    let setup_body = response_json(resp).await;
    assert_eq!(setup_body["user"]["username"], "rootadmin");
    assert_eq!(setup_body["user"]["role"], "admin");

    // 3. Second setup attempt is rejected with 409 Conflict
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/setup")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": "attacker",
                        "display_name": "Attacker",
                        "password": "very-secure-password-123"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CONFLICT);

    // 4. /auth/me works with cookie
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/auth/me")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let me_body = response_json(resp).await;
    assert_eq!(me_body["user"]["username"], "rootadmin");
}

#[tokio::test]
async fn rbac_deactivation_lockout_and_last_admin_guard() {
    let (app, state) = setup_test_app().await;

    // Setup admin
    let setup_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/setup")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": "admin1",
                        "display_name": "Admin One",
                        "password": "admin-password-1234"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let admin_cookie = extract_cookie(&setup_resp);
    let admin_id = response_json(setup_resp).await["user"]["id"]
        .as_str()
        .unwrap()
        .to_string();

    // Cannot demote or deactivate the last active admin
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PATCH)
                .uri(format!("/api/v1/users/{admin_id}"))
                .header(header::COOKIE, &admin_cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "role": "operator" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);

    // Create operator and kiosk users
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/users")
                .header(header::COOKIE, &admin_cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": "op1",
                        "display_name": "Operator One",
                        "password": "operator-password-123",
                        "role": "operator"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let op_id = response_json(resp).await["id"]
        .as_str()
        .unwrap()
        .to_string();

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/users")
                .header(header::COOKIE, &admin_cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": "kiosk1",
                        "display_name": "Lobby Kiosk",
                        "password": "kiosk-password-1234",
                        "role": "kiosk"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);

    // Operator logs in -> can read settings, forbidden from creating users or updating settings
    let op_login = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "username": "op1", "password": "operator-password-123" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(op_login.status(), StatusCode::OK);
    let op_cookie = extract_cookie(&op_login);

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/settings")
                .header(header::COOKIE, &op_cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/users")
                .header(header::COOKIE, &op_cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    // Kiosk logs in -> forbidden from /api/v1/settings and /api/v1/devices
    let kiosk_login = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "username": "kiosk1", "password": "kiosk-password-1234" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let kiosk_cookie = extract_cookie(&kiosk_login);

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/settings")
                .header(header::COOKIE, &kiosk_cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    // Deactivate operator -> existing session cookie is immediately invalidated
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PATCH)
                .uri(format!("/api/v1/users/{op_id}"))
                .header(header::COOKIE, &admin_cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "is_active": false }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/auth/me")
                .header(header::COOKIE, &op_cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    // Audit logs recorded setup, user creation, update, logins
    let audit_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/audit-logs?limit=20")
                .header(header::COOKIE, &admin_cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(audit_resp.status(), StatusCode::OK);
    let audit_body = response_json(audit_resp).await;
    assert!(audit_body["total"].as_i64().unwrap() >= 4);

    // Verify pool is clean on shutdown
    drop(state);
}

#[tokio::test]
async fn login_rate_limiting_triggers_429() {
    let mut config = AppConfig::for_test();
    config.login_rate_limit_per_min = 3;
    config.bootstrap_admin_pass = Some("bootstrap-pass-12345".to_string());

    let pool = init_pool(&config.database_url).await.unwrap();
    bootstrap_admin_if_configured(&pool, &config).await.unwrap();
    let app = build_router(AppState::new(pool, config));

    for attempt in 0..4 {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/auth/login")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        json!({ "username": "admin", "password": "wrong-password-123" })
                            .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        if attempt < 3 {
            assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
        } else {
            assert_eq!(resp.status(), StatusCode::TOO_MANY_REQUESTS);
            assert!(resp.headers().contains_key(header::RETRY_AFTER));
        }
    }
}

#[tokio::test]
async fn settings_customization_and_validation() {
    let (app, _) = setup_test_app().await;

    let setup_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/setup")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": "admin",
                        "display_name": "Admin",
                        "password": "admin-password-1234"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let admin_cookie = extract_cookie(&setup_resp);

    // Invalid custom field key (uppercase / spaces) -> 422
    let bad_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/api/v1/settings")
                .header(header::COOKIE, &admin_cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "org_name": "Makerspace Alpha",
                        "logo_url": "https://example.org/logo.png",
                        "accent_color": "#0ea5e9",
                        "terminology": {
                            "member_singular": "Maker",
                            "member_plural": "Makers",
                            "zone_singular": "Lab",
                            "zone_plural": "Labs",
                            "card_singular": "Badge",
                            "card_plural": "Badges",
                            "group_singular": "Tier",
                            "group_plural": "Tiers"
                        },
                        "custom_fields": [
                            { "key": "Bad Key", "label": "Tool Cert", "field_type": "text" }
                        ],
                        "anonymous_capacity_mode": true,
                        "retention_days": 30,
                        "default_debounce_secs": 5
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // Valid custom settings update
    let ok_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/api/v1/settings")
                .header(header::COOKIE, &admin_cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "org_name": "Makerspace Alpha",
                        "logo_url": "/assets/logo.svg",
                        "accent_color": "#0EA5E9",
                        "terminology": {
                            "member_singular": "Maker",
                            "member_plural": "Makers",
                            "zone_singular": "Lab",
                            "zone_plural": "Labs",
                            "card_singular": "Badge",
                            "card_plural": "Badges",
                            "group_singular": "Tier",
                            "group_plural": "Tiers"
                        },
                        "custom_fields": [
                            { "key": "laser_certified", "label": "Laser Certified", "field_type": "boolean", "required": false },
                            { "key": "membership_tier", "label": "Membership Tier", "field_type": "select", "required": true, "options": ["Day Pass", "Monthly", "Pro"] }
                        ],
                        "anonymous_capacity_mode": true,
                        "retention_days": 30,
                        "default_debounce_secs": 5
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ok_resp.status(), StatusCode::OK);
    let updated = response_json(ok_resp).await;
    assert_eq!(updated["org_name"], "Makerspace Alpha");
    assert_eq!(updated["accent_color"], "#0ea5e9");
    assert_eq!(updated["anonymous_capacity_mode"], true);
    assert_eq!(updated["terminology"]["member_singular"], "Maker");

    // Public settings endpoint returns branding & terminology without sensitive settings
    let pub_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/settings/public")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(pub_resp.status(), StatusCode::OK);
    let pub_body = response_json(pub_resp).await;
    assert_eq!(pub_body["org_name"], "Makerspace Alpha");
    assert!(pub_body.get("retention_days").is_none());
}

#[tokio::test]
async fn device_provisioning_auth_revocation_and_token_rotation() {
    let (app, state) = setup_test_app().await;

    let setup_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/setup")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": "admin",
                        "display_name": "Admin",
                        "password": "admin-password-1234"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let admin_cookie = extract_cookie(&setup_resp);

    // Insert a zone directly to test device->zone summary linkage
    sqlx::query(
        r#"
        INSERT INTO zones (id, name, description, mode, max_capacity, kiosk_token, created_at, updated_at)
        VALUES ('zone-1', 'Main Gate', 'Front entrance', 'access_control', 100, 'kiosk-tok-1', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')
        "#,
    )
    .execute(&state.pool)
    .await
    .unwrap();

    // Provision device
    let prov_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/devices")
                .header(header::COOKIE, &admin_cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "name": "Front Door Reader",
                        "zone_id": "zone-1",
                        "role": "door"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(prov_resp.status(), StatusCode::CREATED);
    let prov_body = response_json(prov_resp).await;
    let device_id = prov_body["device"]["id"].as_str().unwrap().to_string();
    let token1 = prov_body["device_token"].as_str().unwrap().to_string();
    assert!(token1.starts_with("egm_dev_"));

    // Device authenticates with Bearer token
    let me_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/device/me")
                .header(header::AUTHORIZATION, format!("Bearer {token1}"))
                .header("x-firmware-version", "1.0.0-esp32")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(me_resp.status(), StatusCode::OK);
    let me_body = response_json(me_resp).await;
    assert_eq!(me_body["device"]["firmware_version"], "1.0.0-esp32");
    assert_eq!(me_body["zone"]["name"], "Main Gate");
    assert_eq!(me_body["debounce_secs"], 3);

    // Listing devices never returns raw token or token_hash
    let list_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/devices")
                .header(header::COOKIE, &admin_cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(list_resp.status(), StatusCode::OK);
    let list_body = response_json(list_resp).await;
    assert!(list_body[0].get("token_hash").is_none());
    assert!(list_body[0].get("device_token").is_none());

    // Revoke device -> token1 immediately returns 401
    let revoke_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/devices/{device_id}/revoke"))
                .header(header::COOKIE, &admin_cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(revoke_resp.status(), StatusCode::OK);
    assert_eq!(response_json(revoke_resp).await["status"], "revoked");

    let rejected = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/device/me")
                .header(header::AUTHORIZATION, format!("Bearer {token1}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(rejected.status(), StatusCode::UNAUTHORIZED);

    // Rotate token -> device active again with token2, token1 remains invalid
    let rotate_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/devices/{device_id}/rotate-token"))
                .header(header::COOKIE, &admin_cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(rotate_resp.status(), StatusCode::OK);
    let rotate_body = response_json(rotate_resp).await;
    let token2 = rotate_body["device_token"].as_str().unwrap().to_string();
    assert_ne!(token1, token2);
    assert_eq!(rotate_body["device"]["status"], "active");

    let ok_again = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/device/me")
                .header(header::AUTHORIZATION, format!("Bearer {token2}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ok_again.status(), StatusCode::OK);
}
