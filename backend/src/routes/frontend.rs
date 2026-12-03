use axum::{
    http::{header, HeaderValue, StatusCode, Uri},
    response::{IntoResponse, Response},
    Json,
};
use rust_embed::RustEmbed;
use serde_json::json;

#[derive(RustEmbed)]
#[folder = "../frontend/dist"]
struct FrontendAssets;

fn build_asset_response(path: &str, data: &[u8], cache_control: &'static str) -> Response {
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    let mut resp = (StatusCode::OK, data.to_vec()).into_response();
    if let Ok(ct) = HeaderValue::from_str(mime.as_ref()) {
        resp.headers_mut().insert(header::CONTENT_TYPE, ct);
    }
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static(cache_control));
    resp
}

pub async fn serve_frontend(uri: Uri) -> Response {
    let raw_path = uri.path();

    // Never return SPA HTML for unknown /api/* endpoints
    if raw_path == "/api" || raw_path.starts_with("/api/") {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({
                "error": {
                    "code": "not_found",
                    "message": "API endpoint not found"
                }
            })),
        )
            .into_response();
    }

    let trimmed = raw_path.trim_start_matches('/');
    if !trimmed.is_empty() {
        if let Some(asset) = FrontendAssets::get(trimmed) {
            let cache = if trimmed.starts_with("assets/") {
                "public, max-age=31536000, immutable"
            } else {
                "no-cache"
            };
            return build_asset_response(trimmed, asset.data.as_ref(), cache);
        }

        // Never fall back to index.html for missing hashed assets
        if trimmed.starts_with("assets/") {
            return (StatusCode::NOT_FOUND, "Asset not found").into_response();
        }
    }

    match FrontendAssets::get("index.html") {
        Some(index) => build_asset_response("index.html", index.data.as_ref(), "no-cache"),
        None => (
            StatusCode::SERVICE_UNAVAILABLE,
            "Frontend bundle is not embedded. Run `npm run build` inside frontend/ before building the backend.",
        )
            .into_response(),
    }
}
