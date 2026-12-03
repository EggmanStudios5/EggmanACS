use std::str::FromStr;
use std::time::Duration;

use chrono::Utc;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

use crate::config::{sqlite_file_path, AppConfig};
use crate::crypto::hash_password;
use crate::error::AppError;

pub async fn init_pool(database_url: &str) -> Result<SqlitePool, AppError> {
    let is_memory = sqlite_file_path(database_url).is_none();

    if let Some(file_path) = sqlite_file_path(database_url) {
        if let Some(parent) = file_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| {
                    AppError::Internal(format!(
                        "Failed to create database directory {}: {e}",
                        parent.display()
                    ))
                })?;
            }
        }
    }

    let mut connect_opts = SqliteConnectOptions::from_str(database_url)?
        .create_if_missing(true)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(5));

    if is_memory {
        connect_opts = connect_opts.journal_mode(SqliteJournalMode::Memory);
    } else {
        connect_opts = connect_opts
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal);
    }

    let max_conns = if is_memory { 1 } else { 8 };
    let pool = SqlitePoolOptions::new()
        .max_connections(max_conns)
        .connect_with(connect_opts)
        .await?;

    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .map_err(|e| AppError::Internal(format!("Database migration failed: {e}")))?;

    Ok(pool)
}

pub async fn bootstrap_admin_if_configured(
    pool: &SqlitePool,
    config: &AppConfig,
) -> Result<(), AppError> {
    let Some(password) = config.bootstrap_admin_pass.as_deref() else {
        return Ok(());
    };

    let row = sqlx::query("SELECT COUNT(*) AS cnt FROM users")
        .fetch_one(pool)
        .await?;
    let user_count: i64 = row.try_get("cnt")?;
    if user_count > 0 {
        return Ok(());
    }

    if password.len() < 10 {
        return Err(AppError::BadRequest(
            "BOOTSTRAP_ADMIN_PASS must be at least 10 characters".to_string(),
        ));
    }

    let password_hash = hash_password(password)?;
    let now = Utc::now().to_rfc3339();
    let user_id = Uuid::new_v4().to_string();

    sqlx::query(
        r#"
        INSERT INTO users (id, username, display_name, password_hash, role, is_active, created_at, updated_at)
        VALUES (?1, ?2, ?3, ?4, 'admin', 1, ?5, ?5)
        "#,
    )
    .bind(&user_id)
    .bind(&config.bootstrap_admin_user)
    .bind("Administrator")
    .bind(&password_hash)
    .bind(&now)
    .execute(pool)
    .await?;

    tracing::info!(
        username = %config.bootstrap_admin_user,
        "Bootstrapped initial admin user from environment"
    );
    Ok(())
}
