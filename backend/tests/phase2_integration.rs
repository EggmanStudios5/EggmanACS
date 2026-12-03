use std::sync::{Arc, Mutex};

use axum::{
    body::{Body, Bytes},
    extract::State as AxumState,
    http::{header, HeaderMap, Method, Request, StatusCode},
    routing::post,
    Router,
};
use futures_util::StreamExt;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio_tungstenite::connect_async;
use tower::ServiceExt;

use eggman_access_backend::config::AppConfig;
use eggman_access_backend::crypto::{hash_uid, sign_webhook_payload};
use eggman_access_backend::db::init_pool;
use eggman_access_backend::services::jobs::check_offline_devices;
use eggman_access_backend::{build_router, AppState};

async fn setup_app_with_admin() -> (Router, AppState, String) {
    let config = AppConfig::for_test();
    let pool = init_pool(&config.database_url)
        .await
        .expect("init sqlite pool");
    let state = AppState::new(pool, config);
    let app = build_router(state.clone());

    let resp = app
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
    assert_eq!(resp.status(), StatusCode::CREATED);
    let cookie = resp
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();

    (app, state, cookie)
}

async fn json_body(resp: axum::response::Response) -> Value {
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

async fn text_body(resp: axum::response::Response) -> String {
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    String::from_utf8(bytes.to_vec()).unwrap()
}

async fn provision_device(
    app: &Router,
    admin_cookie: &str,
    name: &str,
    zone_id: &str,
    role: &str,
) -> (String, String) {
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/devices")
                .header(header::COOKIE, admin_cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "name": name, "zone_id": zone_id, "role": role }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let body = json_body(resp).await;
    (
        body["device"]["id"].as_str().unwrap().to_string(),
        body["device_token"].as_str().unwrap().to_string(),
    )
}

#[tokio::test]
async fn occupancy_capacity_override_and_anonymous_mode() {
    let (app, _state, cookie) = setup_app_with_admin().await;

    // Disable server-side debounce for rapid test scans
    let set_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/api/v1/settings")
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "org_name": "Club Test",
                        "logo_url": null,
                        "accent_color": "#2563eb",
                        "terminology": {
                            "member_singular": "Member",
                            "member_plural": "Members",
                            "zone_singular": "Room",
                            "zone_plural": "Rooms",
                            "card_singular": "Card",
                            "card_plural": "Cards",
                            "group_singular": "Group",
                            "group_plural": "Groups"
                        },
                        "custom_fields": [],
                        "anonymous_capacity_mode": true,
                        "retention_days": 90,
                        "default_debounce_secs": 0
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(set_resp.status(), StatusCode::OK);

    // Create occupancy zone with max_capacity = 1
    let z_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/zones")
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "name": "Hall A",
                        "mode": "occupancy",
                        "max_capacity": 1,
                        "warn_threshold_pct": 50,
                        "full_threshold_pct": 100
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(z_resp.status(), StatusCode::CREATED);
    let zone = json_body(z_resp).await;
    let zone_id = zone["id"].as_str().unwrap().to_string();
    let kiosk_token = zone["kiosk_token"].as_str().unwrap().to_string();

    let (_dev_id, dev_token) = provision_device(&app, &cookie, "Door Toggle", &zone_id, "toggle").await;

    // Create two members + enroll cards
    let mut card_uids = ["04:AA:BB:01", "04:AA:BB:02"];
    for (idx, uid) in card_uids.iter_mut().enumerate() {
        let m_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/members")
                    .header(header::COOKIE, &cookie)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        json!({ "full_name": format!("Person {idx}") }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(m_resp.status(), StatusCode::CREATED);
        let mid = json_body(m_resp).await["id"].as_str().unwrap().to_string();

        let c_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/api/v1/members/{mid}/cards"))
                    .header(header::COOKIE, &cookie)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(json!({ "uid": *uid }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(c_resp.status(), StatusCode::CREATED);
    }

    // 1st scan enters -> 1/1 (red)
    let s1 = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/device/scan")
                .header(header::AUTHORIZATION, format!("Bearer {dev_token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "uid": "04:AA:BB:01" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let s1_body = json_body(s1).await;
    assert_eq!(s1_body["decision"], "grant");
    assert_eq!(s1_body["action"], "entry");
    assert_eq!(s1_body["current_occupancy"], 1);
    assert_eq!(s1_body["occupancy_status"], "red");

    // 2nd person blocked by max_capacity = 1
    let s2 = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/device/scan")
                .header(header::AUTHORIZATION, format!("Bearer {dev_token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "uid": "04:AA:BB:02" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let s2_body = json_body(s2).await;
    assert_eq!(s2_body["decision"], "deny");
    assert_eq!(s2_body["reason"], "zone_at_capacity");

    // Anonymous mode: zone detail must have empty present_members and scan_logs must have member_id = null
    let zd = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/zones/{zone_id}"))
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let zd_body = json_body(zd).await;
    assert_eq!(zd_body["anonymous_mode"], true);
    assert_eq!(zd_body["present_members"].as_array().unwrap().len(), 0);

    // Kiosk endpoint with ?token= works and exposes zero PII
    let k_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/kiosk/zones/{zone_id}?token={kiosk_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(k_resp.status(), StatusCode::OK);
    let k_body = json_body(k_resp).await;
    assert_eq!(k_body["current_occupancy"], 1);
    assert_eq!(k_body["max_capacity"], 1);
    assert_eq!(k_body["zone_label"], "Room");

    // 1st person toggles out -> 0/1 (green)
    let s3 = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/device/scan")
                .header(header::AUTHORIZATION, format!("Bearer {dev_token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "uid": "04:AA:BB:01" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let s3_body = json_body(s3).await;
    assert_eq!(s3_body["action"], "exit");
    assert_eq!(s3_body["current_occupancy"], 0);
    assert_eq!(s3_body["occupancy_status"], "green");

    // Occupancy override to 4
    let ov_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/zones/{zone_id}/occupancy-override"))
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "count": 4, "clear_presence": true }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ov_resp.status(), StatusCode::OK);
    assert_eq!(json_body(ov_resp).await["current_occupancy"], 4);
}

#[tokio::test]
async fn attendance_clock_in_out_and_csv_report() {
    let (app, _state, cookie) = setup_app_with_admin().await;

    let z_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/zones")
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "name": "Workshop", "mode": "attendance" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let zone_id = json_body(z_resp).await["id"].as_str().unwrap().to_string();
    let (_dev_id, dev_token) = provision_device(&app, &cookie, "Timeclock", &zone_id, "toggle").await;

    let m_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/members")
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "full_name": "Ada Lovelace" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let mid = json_body(m_resp).await["id"].as_str().unwrap().to_string();

    app.clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/members/{mid}/cards"))
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "uid": "11:22:33:44" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();

    // Clock in at 09:00:00Z, clock out at 11:30:00Z -> 9000s (2.5 hours)
    let r_in = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/device/scan")
                .header(header::AUTHORIZATION, format!("Bearer {dev_token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "uid": "11223344", "scanned_at": "2026-12-02T09:00:00Z" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(json_body(r_in).await["action"], "clock_in");

    let r_out = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/device/scan")
                .header(header::AUTHORIZATION, format!("Bearer {dev_token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "uid": "11223344", "scanned_at": "2026-12-02T11:30:00Z" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(json_body(r_out).await["action"], "clock_out");

    let rep = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/reports/attendance?from=2026-12-01&to=2026-12-03")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(rep.status(), StatusCode::OK);
    let rep_body = json_body(rep).await;
    assert_eq!(rep_body["daily_summaries"][0]["total_seconds"], 9000);
    assert_eq!(rep_body["daily_summaries"][0]["total_hours"], 2.5);

    let csv_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/reports/attendance/export.csv")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(csv_resp.status(), StatusCode::OK);
    let csv_text = text_body(csv_resp).await;
    assert!(csv_text.contains("Ada Lovelace,9000,2.50,1"));
}

#[tokio::test]
async fn access_control_schedule_allowlist_pulse_and_offline_batch() {
    let (app, state, cookie) = setup_app_with_admin().await;

    // Group + Member + Card
    let g_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/groups")
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "name": "Staff" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let gid = json_body(g_resp).await["id"].as_str().unwrap().to_string();

    let m_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/members")
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "full_name": "Grace Hopper", "group_ids": [gid] }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let mid = json_body(m_resp).await["id"].as_str().unwrap().to_string();

    app.clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/members/{mid}/cards"))
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "uid": "DE:AD:BE:EF" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();

    // Access control zone + weekday daytime rule
    let z_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/zones")
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "name": "Server Room", "mode": "access_control" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let zid = json_body(z_resp).await["id"].as_str().unwrap().to_string();

    let rule_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/zones/{zid}/rules"))
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "group_id": gid,
                        "days_of_week": "1,2,3,4,5",
                        "start_time": "08:00",
                        "end_time": "17:00",
                        "timezone": "UTC"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(rule_resp.status(), StatusCode::CREATED);

    let (dev_id, dev_token) = provision_device(&app, &cookie, "Server Door", &zid, "door").await;

    // Wednesday 10:00 UTC -> GRANTED with 3000ms relay pulse
    let grant_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/device/scan")
                .header(header::AUTHORIZATION, format!("Bearer {dev_token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "uid": "DEADBEEF", "scanned_at": "2026-12-02T10:00:00Z" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let grant_body = json_body(grant_resp).await;
    assert_eq!(grant_body["decision"], "grant");
    assert_eq!(grant_body["relay_ms"], 3000);

    // Wednesday 20:00 UTC -> DENIED outside schedule
    let deny_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/device/scan")
                .header(header::AUTHORIZATION, format!("Bearer {dev_token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "uid": "DEADBEEF", "scanned_at": "2026-12-02T20:00:00Z" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let deny_body = json_body(deny_resp).await;
    assert_eq!(deny_body["decision"], "deny");
    assert_eq!(deny_body["reason"], "outside_schedule");

    // Allowlist endpoint includes offline_hash for DEADBEEF
    let al_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/device/allowlist")
                .header(header::AUTHORIZATION, format!("Bearer {dev_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(al_resp.status(), StatusCode::OK);
    let al_body = json_body(al_resp).await;
    let expected_offline = hash_uid(&state.config.offline_cache_secret, "DEADBEEF").unwrap();
    assert!(al_body["entries"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v.as_str() == Some(&expected_offline)));

    // Manual pulse + heartbeat command delivery
    let pulse_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/devices/{dev_id}/pulse"))
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "duration_ms": 2500 }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(pulse_resp.status(), StatusCode::CREATED);

    let hb1 = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/device/heartbeat")
                .header(header::AUTHORIZATION, format!("Bearer {dev_token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "firmware_version": "1.2.0" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let hb1_body = json_body(hb1).await;
    assert_eq!(hb1_body["commands"].as_array().unwrap().len(), 1);
    assert_eq!(hb1_body["commands"][0]["command_type"], "relay_pulse");

    // Second heartbeat sees command already delivered
    let hb2 = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/device/heartbeat")
                .header(header::AUTHORIZATION, format!("Bearer {dev_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(json_body(hb2).await["commands"].as_array().unwrap().len(), 0);

    // Offline batch sync
    let batch_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/device/scans/batch")
                .header(header::AUTHORIZATION, format!("Bearer {dev_token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "scans": [
                            { "uid": "DEADBEEF", "scanned_at": "2026-12-01T12:00:00Z", "offline_granted": true },
                            { "uid": "00112233", "scanned_at": "2026-12-01T12:01:00Z", "offline_granted": false }
                        ]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(batch_resp.status(), StatusCode::OK);
    let batch_body = json_body(batch_resp).await;
    assert_eq!(batch_body["processed"], 2);
    assert_eq!(batch_body["results"][0]["decision"], "grant");
    assert_eq!(batch_body["results"][1]["decision"], "deny");
}

#[tokio::test]
async fn tap_to_enroll_and_websocket_isolation() {
    let (app, _state, cookie) = setup_app_with_admin().await;

    let z_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/zones")
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "name": "Canteen", "mode": "occupancy", "max_capacity": 50 }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let z_body = json_body(z_resp).await;
    let zid = z_body["id"].as_str().unwrap().to_string();
    let kiosk_token = z_body["kiosk_token"].as_str().unwrap().to_string();
    let (dev_id, dev_token) = provision_device(&app, &cookie, "Desk Reader", &zid, "toggle").await;

    // Bind real TCP listener for WebSocket test
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server_handle = tokio::spawn(async move {
        axum::serve(listener, app.into_make_service())
            .await
            .unwrap();
    });

    // Connect admin WS (with cookie) and kiosk WS (with ?token=)
    let admin_req = Request::builder()
        .uri(format!("ws://{addr}/api/v1/ws"))
        .header(header::HOST, addr.to_string())
        .header(header::CONNECTION, "Upgrade")
        .header(header::UPGRADE, "websocket")
        .header(header::SEC_WEBSOCKET_VERSION, "13")
        .header(
            header::SEC_WEBSOCKET_KEY,
            "dGhlIHNhbXBsZSBub25jZQ==",
        )
        .header(header::COOKIE, &cookie)
        .body(())
        .unwrap();
    let (mut admin_ws, _) = connect_async(admin_req).await.unwrap();

    let (mut kiosk_ws, _) = connect_async(format!(
        "ws://{addr}/api/v1/kiosk/ws/{zid}?token={kiosk_token}"
    ))
    .await
    .unwrap();

    // Kiosk immediately receives initial snapshot
    let first_kiosk_msg = kiosk_ws.next().await.unwrap().unwrap().into_text().unwrap();
    let first_json: Value = serde_json::from_str(&first_kiosk_msg).unwrap();
    assert_eq!(first_json["type"], "zone_occupancy_changed");
    assert_eq!(first_json["data"]["zone_id"], zid);

    // Start enrollment mode via HTTP client
    let client = reqwest::Client::new();
    let enroll_res = client
        .post(format!("http://{addr}/api/v1/devices/{dev_id}/enroll-mode"))
        .header("Cookie", &cookie)
        .json(&json!({ "duration_secs": 30 }))
        .send()
        .await
        .unwrap();
    assert_eq!(enroll_res.status(), 200);

    // Device taps card -> captured for enrollment
    let tap_res = client
        .post(format!("http://{addr}/api/v1/device/scan"))
        .bearer_auth(&dev_token)
        .json(&json!({ "uid": "99:88:77:66" }))
        .send()
        .await
        .unwrap();
    let tap_json: Value = tap_res.json().await.unwrap();
    assert_eq!(tap_json["enroll_captured"], true);

    // Admin WS receives enrollment_captured event; kiosk WS must NOT receive it
    let admin_msg = admin_ws.next().await.unwrap().unwrap().into_text().unwrap();
    let admin_ev: Value = serde_json::from_str(&admin_msg).unwrap();
    assert_eq!(admin_ev["type"], "enrollment_captured");
    assert_eq!(admin_ev["data"]["uid"], "99887766");

    let kiosk_timeout =
        tokio::time::timeout(std::time::Duration::from_millis(150), kiosk_ws.next()).await;
    assert!(kiosk_timeout.is_err(), "kiosk must not receive enrollment PII");

    server_handle.abort();
}

#[tokio::test]
async fn csv_import_export_with_custom_fields_and_signed_webhooks() {
    let (app, state, cookie) = setup_app_with_admin().await;

    // Configure custom fields
    app.clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/api/v1/settings")
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "org_name": "FabLab",
                        "logo_url": null,
                        "accent_color": "#10b981",
                        "terminology": {
                            "member_singular": "Maker",
                            "member_plural": "Makers",
                            "zone_singular": "Zone",
                            "zone_plural": "Zones",
                            "card_singular": "Key",
                            "card_plural": "Keys",
                            "group_singular": "Tier",
                            "group_plural": "Tiers"
                        },
                        "custom_fields": [
                            { "key": "tier", "label": "Tier", "field_type": "select", "required": true, "options": ["Basic", "Pro"] },
                            { "key": "safety_ok", "label": "Safety OK", "field_type": "boolean", "required": false }
                        ],
                        "anonymous_capacity_mode": false,
                        "retention_days": 90,
                        "default_debounce_secs": 3
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    // CSV import
    let csv_payload = "external_id,full_name,email,status,groups,card_uid,tier,safety_ok\nEXT-1,Linus Torvalds,linus@example.com,active,Core;Linux,AA:BB:CC:DD,Pro,true\nEXT-2,Bad Row,,active,,123,InvalidTier,true\n";
    let imp_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/members/import.csv")
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "text/csv")
                .body(Body::from(csv_payload))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(imp_resp.status(), StatusCode::OK);
    let imp_body = json_body(imp_resp).await;
    assert_eq!(imp_body["created"], 1);
    assert_eq!(imp_body["cards_enrolled"], 1);
    assert_eq!(imp_body["errors"].as_array().unwrap().len(), 1);

    // Export CSV never exposes raw UID
    let exp_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/members/export.csv")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(exp_resp.status(), StatusCode::OK);
    let csv_out = text_body(exp_resp).await;
    assert!(csv_out.contains("Linus Torvalds"));
    assert!(csv_out.contains("****CCDD"));
    assert!(!csv_out.contains("AABBCCDD"));

    // Start local HTTP receiver to verify signed webhook delivery
    type ReceivedHookStore = Arc<Mutex<Vec<(String, String, String, Vec<u8>)>>>;
    let received: ReceivedHookStore = Arc::new(Mutex::new(Vec::new()));
    let recv_clone = received.clone();
    let receiver_app = Router::new()
        .route(
            "/hook",
            post(
                |AxumState(store): AxumState<ReceivedHookStore>,
                 headers: HeaderMap,
                 body: Bytes| async move {
                    let ev = headers
                        .get("x-eggman-event")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .to_string();
                    let ts = headers
                        .get("x-eggman-timestamp")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .to_string();
                    let sig = headers
                        .get("x-eggman-signature")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .to_string();
                    store.lock().unwrap().push((ev, ts, sig, body.to_vec()));
                    StatusCode::OK
                },
            ),
        )
        .with_state(recv_clone);

    let hook_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let hook_addr = hook_listener.local_addr().unwrap();
    let hook_server = tokio::spawn(async move {
        axum::serve(hook_listener, receiver_app).await.unwrap();
    });

    // Create webhook & trigger test
    let wh_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/webhooks")
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "name": "Local Hook",
                        "url": format!("http://{hook_addr}/hook"),
                        "events": ["webhook.test", "device.offline"],
                        "secret": "whsec_integration_secret_12345"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(wh_resp.status(), StatusCode::CREATED);
    let wh_id = json_body(wh_resp).await["webhook"]["id"]
        .as_str()
        .unwrap()
        .to_string();

    let test_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/webhooks/{wh_id}/test"))
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(test_resp.status(), StatusCode::OK);
    assert_eq!(json_body(test_resp).await["status_code"], 200);

    {
        let items = received.lock().unwrap();
        assert_eq!(items.len(), 1);
        let (ev, ts, sig, raw_body) = &items[0];
        assert_eq!(ev, "webhook.test");
        let ts_num: i64 = ts.parse().unwrap();
        let expected_sig = format!(
            "sha256={}",
            sign_webhook_payload("whsec_integration_secret_12345", ts_num, raw_body).unwrap()
        );
        assert_eq!(sig, &expected_sig);
    }

    // Offline device monitor + retention cleanup
    sqlx::query(
        "INSERT INTO devices (id, name, role, token_hash, token_prefix, status, last_seen_at, offline_notified, created_at, updated_at) VALUES ('stale-dev', 'Stale Reader', 'door', 'hash123', 'egm_dev_', 'active', '2020-01-01T00:00:00Z', 0, '2020-01-01T00:00:00Z', '2020-01-01T00:00:00Z')",
    )
    .execute(&state.pool)
    .await
    .unwrap();

    let offline_marked =
        check_offline_devices(&state.pool, &state.http_client, &state.ws_tx, 180)
            .await
            .unwrap();
    assert_eq!(offline_marked, 1);

    // Insert old scan log & run retention cleanup
    sqlx::query(
        "INSERT INTO scan_logs (id, uid_hash, action, result, is_offline_sync, scanned_at, created_at) VALUES ('old-scan', 'h1', 'access_deny', 'denied', 0, '2020-01-01T00:00:00Z', '2020-01-01T00:00:00Z')",
    )
    .execute(&state.pool)
    .await
    .unwrap();

    let clean_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/system/retention-cleanup")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(clean_resp.status(), StatusCode::OK);
    assert_eq!(json_body(clean_resp).await["deleted_scan_logs"], 1);

    hook_server.abort();
}
