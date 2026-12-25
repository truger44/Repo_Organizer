use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::path::Path;

use crate::error::AppError;
use crate::models::Settings;

pub const KEY_WORKSPACE_ROOT: &str = "workspace_root";
pub const KEY_PREFERRED_TERMINAL: &str = "preferred_terminal";

pub async fn init(app_data_dir: &Path) -> Result<SqlitePool, AppError> {
    std::fs::create_dir_all(app_data_dir)?;
    let db_path = app_data_dir.join("repoorganizer.db");
    let options = SqliteConnectOptions::new()
        .filename(&db_path)
        .create_if_missing(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await?;
    run_migrations(&pool).await?;
    Ok(pool)
}

#[cfg(test)]
pub async fn init_in_memory() -> SqlitePool {
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .expect("in-memory sqlite");
    run_migrations(&pool).await.expect("migrations");
    pool
}

async fn run_migrations(pool: &SqlitePool) -> Result<(), AppError> {
    sqlx::raw_sql(include_str!("../migrations/0001_init.sql"))
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn set_workspace(pool: &SqlitePool, path: &str) -> Result<(), AppError> {
    upsert_setting(pool, KEY_WORKSPACE_ROOT, path).await
}

pub async fn set_preferred_terminal(pool: &SqlitePool, cmd: &str) -> Result<(), AppError> {
    upsert_setting(pool, KEY_PREFERRED_TERMINAL, cmd).await
}

pub async fn upsert_setting(pool: &SqlitePool, key: &str, value: &str) -> Result<(), AppError> {
    sqlx::query(
        "INSERT INTO settings (key, value) VALUES (?, ?)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
    )
    .bind(key)
    .bind(value)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn load_settings(pool: &SqlitePool) -> Result<Settings, AppError> {
    let rows: Vec<(String, String)> = sqlx::query_as("SELECT key, value FROM settings")
        .fetch_all(pool)
        .await?;

    let mut workspace_root = None;
    let mut preferred_terminal = String::new();
    for (key, value) in rows {
        match key.as_str() {
            KEY_WORKSPACE_ROOT => {
                if !value.is_empty() {
                    workspace_root = Some(value);
                }
            }
            KEY_PREFERRED_TERMINAL => preferred_terminal = value,
            _ => {}
        }
    }

    Ok(Settings {
        workspace_root,
        preferred_terminal,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn set_and_get_workspace_root() {
        let pool = init_in_memory().await;
        set_workspace(&pool, "C:\\ws").await.unwrap();
        let s = load_settings(&pool).await.unwrap();
        assert_eq!(s.workspace_root.as_deref(), Some("C:\\ws"));
    }

    #[tokio::test]
    async fn settings_default_when_empty() {
        let pool = init_in_memory().await;
        let s = load_settings(&pool).await.unwrap();
        assert_eq!(s.workspace_root, None);
        assert_eq!(s.preferred_terminal, "");
    }

    #[tokio::test]
    async fn set_and_get_preferred_terminal() {
        let pool = init_in_memory().await;
        set_preferred_terminal(&pool, "wt.exe -d .").await.unwrap();
        let s = load_settings(&pool).await.unwrap();
        assert_eq!(s.preferred_terminal, "wt.exe -d .");
    }

    #[tokio::test]
    async fn init_file_db_round_trip() {
        let dir = std::env::temp_dir().join(format!(
            "repoorganizer-db-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let pool = init(&dir).await.unwrap();
        set_workspace(&pool, "C:\\ws").await.unwrap();
        let s = load_settings(&pool).await.unwrap();
        assert_eq!(s.workspace_root.as_deref(), Some("C:\\ws"));
        assert!(dir.join("repoorganizer.db").is_file());
    }
}
