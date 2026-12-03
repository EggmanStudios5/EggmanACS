use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, Query, State,
    },
    http::Request,
    response::Response,
};
use futures_util::StreamExt;
use tokio::sync::broadcast;

use crate::auth::extractors::AuthUser;
use crate::error::AppError;
use crate::models::domain::ZoneRow;
use crate::models::user::UserRole;
use crate::routes::zones::{build_zone_public, KioskTokenQuery};
use crate::services::realtime::{WsEvent, ZoneOccupancyPayload};
use crate::AppState;

pub async fn ws_authenticated(
    auth: AuthUser,
    State(state): State<AppState>,
    ws: WebSocketUpgrade,
) -> Response {
    let is_kiosk_role = auth.user.role == UserRole::Kiosk;
    let rx = state.ws_tx.subscribe();
    ws.on_upgrade(move |socket| handle_ws_stream(socket, rx, is_kiosk_role, None, None))
}

pub async fn ws_kiosk_zone(
    State(state): State<AppState>,
    Path(zone_id): Path<String>,
    Query(query): Query<KioskTokenQuery>,
    ws: WebSocketUpgrade,
    req: Request<axum::body::Body>,
) -> Result<Response, AppError> {
    let (mut parts, _) = req.into_parts();
    let auth_user = AuthUser::from_parts_optional(&mut parts, &state).await?;

    let row: ZoneRow = sqlx::query_as(
        "SELECT id, name, description, mode, max_capacity, warn_threshold_pct, full_threshold_pct, manual_offset, kiosk_token, is_active, created_at, updated_at FROM zones WHERE id = ?1",
    )
    .bind(&zone_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Zone '{zone_id}' not found")))?;

    if auth_user.is_none() {
        let token_ok = query
            .token
            .as_deref()
            .map(|t| t == row.kiosk_token)
            .unwrap_or(false);
        if !token_ok {
            return Err(AppError::Unauthorized);
        }
    }

    let public = build_zone_public(&state.pool, row).await?;
    let initial_snapshot = WsEvent::ZoneOccupancyChanged(ZoneOccupancyPayload {
        zone_id: public.id,
        zone_name: public.name,
        current_occupancy: public.current_occupancy,
        max_capacity: public.max_capacity,
        status: public.traffic_light,
        updated_at: chrono::Utc::now().to_rfc3339(),
    });

    let rx = state.ws_tx.subscribe();
    Ok(ws.on_upgrade(move |socket| {
        handle_ws_stream(socket, rx, true, Some(zone_id), Some(initial_snapshot))
    }))
}

async fn handle_ws_stream(
    mut socket: WebSocket,
    mut rx: broadcast::Receiver<WsEvent>,
    kiosk_only: bool,
    zone_filter: Option<String>,
    initial_event: Option<WsEvent>,
) {
    if let Some(ev) = initial_event {
        if let Ok(text) = serde_json::to_string(&ev) {
            if socket.send(Message::Text(text.into())).await.is_err() {
                return;
            }
        }
    }

    loop {
        tokio::select! {
            recv_res = rx.recv() => {
                match recv_res {
                    Ok(ev) => {
                        if kiosk_only && !ev.is_kiosk_safe() {
                            continue;
                        }
                        if let Some(ref zid) = zone_filter {
                            if ev.kiosk_zone_id() != Some(zid.as_str()) {
                                continue;
                            }
                        }
                        if let Ok(text) = serde_json::to_string(&ev) {
                            if socket.send(Message::Text(text.into())).await.is_err() {
                                break;
                            }
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            ws_msg = socket.next() => {
                match ws_msg {
                    Some(Ok(Message::Ping(payload))) => {
                        if socket.send(Message::Pong(payload)).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Err(_)) => break,
                    _ => {}
                }
            }
        }
    }
}
