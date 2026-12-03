use axum::{
    body::Body,
    http::{header, Request, StatusCode},
};
use http_body_util::BodyExt;
use tower::ServiceExt;

use eggman_access_backend::config::AppConfig;
use eggman_access_backend::db::init_pool;
use eggman_access_backend::{build_router, AppState};

async fn setup_app() -> axum::Router {
    let config = AppConfig::for_test();
    let pool = init_pool(&config.database_url)
        .await
        .expect("init sqlite pool");
    build_router(AppState::new(pool, config))
}

#[tokio::test]
async fn serves_embedded_spa_index_deep_links_assets_and_api_404() {
    let app = setup_app().await;

    // 1. Root serves index.html
    let root_resp = app
        .clone()
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(root_resp.status(), StatusCode::OK);
    let ct = root_resp
        .headers()
        .get(header::CONTENT_TYPE)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(ct.contains("text/html"));
    let html = String::from_utf8(
        root_resp
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(html.contains("<div id=\"root\"></div>"));

    // 2. Client-side SPA routes fall back to index.html
    for spa_route in ["/members", "/zones", "/reports", "/kiosk/zone-123", "/settings"] {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(spa_route)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "route {spa_route}");
        let body = String::from_utf8(
            resp.into_body()
                .collect()
                .await
                .unwrap()
                .to_bytes()
                .to_vec(),
        )
        .unwrap();
        assert!(body.contains("<div id=\"root\"></div>"));
    }

    // 3. Real compiled asset in ../frontend/dist/assets/ returns immutable cache header
    let assets_dir = std::path::Path::new("../frontend/dist/assets");
    let first_asset = std::fs::read_dir(assets_dir)
        .expect("frontend/dist/assets exists")
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().to_string())
        .find(|n| n.ends_with(".js") || n.ends_with(".css"))
        .expect("at least one built js/css asset");

    let asset_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/assets/{first_asset}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(asset_resp.status(), StatusCode::OK);
    assert_eq!(
        asset_resp
            .headers()
            .get(header::CACHE_CONTROL)
            .unwrap()
            .to_str()
            .unwrap(),
        "public, max-age=31536000, immutable"
    );

    // 4. Missing asset returns 404 (not index.html)
    let missing_asset = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/assets/nonexistent-chunk.js")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(missing_asset.status(), StatusCode::NOT_FOUND);

    // 5. Unknown API route returns JSON 404 (not HTML)
    let api_404 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/does-not-exist")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(api_404.status(), StatusCode::NOT_FOUND);
    let api_ct = api_404
        .headers()
        .get(header::CONTENT_TYPE)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(api_ct.contains("application/json"));
}
