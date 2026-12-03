#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

use std::net::SocketAddr;
use std::time::Duration;

use tokio::net::TcpListener;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};

use eggman_access_backend::config::AppConfig;
use eggman_access_backend::db::{bootstrap_admin_if_configured, init_pool};
use eggman_access_backend::services::jobs::{check_offline_devices, run_retention_cleanup};
use eggman_access_backend::{build_router, AppState};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let _ = dotenvy::dotenv();

    tracing_subscriber::registry()
        .with(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,eggman_access_backend=debug")),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let config = AppConfig::from_env()?;
    let pool = init_pool(&config.database_url).await?;
    bootstrap_admin_if_configured(&pool, &config).await?;

    let bind_addr = config.bind_addr.clone();
    let state = AppState::new(pool, config);
    spawn_background_jobs(state.clone());

    let app = build_router(state);

    let listener = TcpListener::bind(&bind_addr).await?;
    tracing::info!("Eggman Access backend listening on {bind_addr}");

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await?;

    Ok(())
}

fn spawn_background_jobs(state: AppState) {
    let retention_pool = state.pool.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(3600));
        loop {
            interval.tick().await;
            match run_retention_cleanup(&retention_pool).await {
                Ok(res) => {
                    if res.deleted_scan_logs > 0 || res.deleted_attendance_sessions > 0 {
                        tracing::info!(
                            deleted_scan_logs = res.deleted_scan_logs,
                            deleted_attendance_sessions = res.deleted_attendance_sessions,
                            "Retention cleanup completed"
                        );
                    }
                }
                Err(err) => tracing::warn!(error = %err, "Retention cleanup failed"),
            }
        }
    });

    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(60));
        loop {
            interval.tick().await;
            if let Err(err) =
                check_offline_devices(&state.pool, &state.http_client, &state.ws_tx, 180).await
            {
                tracing::warn!(error = %err, "Offline device monitor tick failed");
            }
        }
    });
}

async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(err) = tokio::signal::ctrl_c().await {
            tracing::error!(error = %err, "Failed to install Ctrl+C handler");
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut stream) => {
                stream.recv().await;
            }
            Err(err) => {
                tracing::error!(error = %err, "Failed to install SIGTERM handler");
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    tracing::info!("Shutdown signal received, draining server");
}
