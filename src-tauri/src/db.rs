use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use std::path::Path;

use crate::editors::CustomEditor;
use crate::error::AppError;
use crate::models::{Category, Repository, Settings};
use crate::paths;
use crate::winpos::{
    clamp_saved_size, parse_appearing_position, AppearingPosition, WindowLayout, WindowSnapshot,
};

pub const KEY_WORKSPACE_ROOT: &str = "workspace_root";
pub const KEY_PREFERRED_TERMINAL: &str = "preferred_terminal";
pub const KEY_MARKDOWN_FONT_SIZE: &str = "markdown_font_size";
pub const KEY_CUSTOM_EDITORS: &str = "custom_editors";
pub const KEY_APPEARING_POSITION: &str = "appearing_position";
pub const KEY_WINDOW_WIDTH: &str = "window_width";
pub const KEY_WINDOW_HEIGHT: &str = "window_height";
pub const KEY_WINDOW_MAXIMIZED: &str = "window_maximized";
pub const DEFAULT_MARKDOWN_FONT_SIZE: u32 = 14;
pub const MIN_MARKDOWN_FONT_SIZE: u32 = 12;
pub const MAX_MARKDOWN_FONT_SIZE: u32 = 28;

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
    apply_0002_category_parent_key(pool).await?;
    Ok(())
}

async fn apply_0002_category_parent_key(pool: &SqlitePool) -> Result<(), AppError> {
    // table_xinfo includes generated VIRTUAL columns; table_info can omit them.
    let cols: Vec<(String,)> = sqlx::query_as("SELECT name FROM pragma_table_xinfo('categories')")
        .fetch_all(pool)
        .await?;
    if !cols.iter().any(|(name,)| name == "parent_key") {
        let sql = include_str!("../migrations/0002_category_parent_key.sql");
        if let Err(err) = sqlx::raw_sql(sql).execute(pool).await {
            let duplicate = matches!(
                &err,
                sqlx::Error::Database(db) if db.message().contains("duplicate column name")
            );
            if !duplicate {
                return Err(err.into());
            }
        }
    } else {
        sqlx::query(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_categories_parent_key_name
             ON categories(parent_key, name)",
        )
        .execute(pool)
        .await?;
        sqlx::query(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_categories_parent_key_slug
             ON categories(parent_key, slug)",
        )
        .execute(pool)
        .await?;
    }
    Ok(())
}

fn map_constraint(err: sqlx::Error) -> AppError {
    if let sqlx::Error::Database(db) = &err {
        if db.is_unique_violation() {
            return AppError::new(
                "DUPLICATE",
                "A category with this name or folder already exists here",
            );
        }
    }
    err.into()
}

fn reject_reserved_root(parent_id: Option<&str>, slug: &str) -> Result<(), AppError> {
    if parent_id.is_none() && slug.eq_ignore_ascii_case("Uncategorized") {
        return Err(AppError::new(
            "reserved",
            "Uncategorized is reserved for repos without a category",
        ));
    }
    Ok(())
}

pub async fn set_workspace(pool: &SqlitePool, path: &str) -> Result<(), AppError> {
    upsert_setting(pool, KEY_WORKSPACE_ROOT, path).await
}

pub async fn set_preferred_terminal(pool: &SqlitePool, cmd: &str) -> Result<(), AppError> {
    upsert_setting(pool, KEY_PREFERRED_TERMINAL, cmd).await
}

pub fn parse_markdown_font_size(value: &str) -> u32 {
    value
        .parse::<u32>()
        .ok()
        .filter(|n| (MIN_MARKDOWN_FONT_SIZE..=MAX_MARKDOWN_FONT_SIZE).contains(n))
        .unwrap_or(DEFAULT_MARKDOWN_FONT_SIZE)
}

pub async fn set_markdown_font_size(pool: &SqlitePool, size: u32) -> Result<(), AppError> {
    if !(MIN_MARKDOWN_FONT_SIZE..=MAX_MARKDOWN_FONT_SIZE).contains(&size) {
        return Err(AppError::new(
            "INVALID",
            format!(
                "Markdown font size must be between {MIN_MARKDOWN_FONT_SIZE} and {MAX_MARKDOWN_FONT_SIZE}"
            ),
        ));
    }
    upsert_setting(pool, KEY_MARKDOWN_FONT_SIZE, &size.to_string()).await
}

pub async fn set_appearing_position(
    pool: &SqlitePool,
    position: AppearingPosition,
) -> Result<(), AppError> {
    upsert_setting(pool, KEY_APPEARING_POSITION, position.as_str()).await
}

pub async fn save_window_snapshot(
    pool: &SqlitePool,
    snap: &WindowSnapshot,
) -> Result<(), AppError> {
    if let (Some(w), Some(h)) = (snap.width, snap.height) {
        upsert_setting(pool, KEY_WINDOW_WIDTH, &w.to_string()).await?;
        upsert_setting(pool, KEY_WINDOW_HEIGHT, &h.to_string()).await?;
    }
    upsert_setting(
        pool,
        KEY_WINDOW_MAXIMIZED,
        if snap.maximized { "1" } else { "0" },
    )
    .await
}

pub async fn load_window_layout(pool: &SqlitePool) -> Result<WindowLayout, AppError> {
    let settings = load_settings(pool).await?;
    let rows: Vec<(String, String)> = sqlx::query_as("SELECT key, value FROM settings")
        .fetch_all(pool)
        .await?;
    let mut width = None;
    let mut height = None;
    let mut maximized = false;
    for (key, value) in rows {
        match key.as_str() {
            KEY_WINDOW_WIDTH => {
                if let Ok(n) = value.parse::<u32>() {
                    width = Some(n);
                }
            }
            KEY_WINDOW_HEIGHT => {
                if let Ok(n) = value.parse::<u32>() {
                    height = Some(n);
                }
            }
            KEY_WINDOW_MAXIMIZED => {
                maximized = value == "1" || value.eq_ignore_ascii_case("true");
            }
            _ => {}
        }
    }
    let size = match (width, height) {
        (Some(w), Some(h)) => clamp_saved_size(w, h),
        _ => None,
    };
    Ok(WindowLayout {
        appearing: settings.appearing_position,
        width: size.map(|s| s.0),
        height: size.map(|s| s.1),
        maximized,
    })
}

pub async fn load_custom_editors(pool: &SqlitePool) -> Result<Vec<CustomEditor>, AppError> {
    let row: Option<(String,)> = sqlx::query_as("SELECT value FROM settings WHERE key = ?")
        .bind(KEY_CUSTOM_EDITORS)
        .fetch_optional(pool)
        .await?;
    match row {
        None => Ok(Vec::new()),
        Some((value,)) => crate::editors::parse_custom_editors(&value),
    }
}

pub async fn save_custom_editors(pool: &SqlitePool, list: &[CustomEditor]) -> Result<(), AppError> {
    let json = crate::editors::custom_to_json(list)?;
    upsert_setting(pool, KEY_CUSTOM_EDITORS, &json).await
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
    let mut markdown_font_size = DEFAULT_MARKDOWN_FONT_SIZE;
    let mut appearing_position = AppearingPosition::Centered;
    for (key, value) in rows {
        match key.as_str() {
            KEY_WORKSPACE_ROOT => {
                if !value.is_empty() {
                    workspace_root = Some(value);
                }
            }
            KEY_PREFERRED_TERMINAL => preferred_terminal = value,
            KEY_MARKDOWN_FONT_SIZE => markdown_font_size = parse_markdown_font_size(&value),
            KEY_APPEARING_POSITION => {
                if let Some(pos) = parse_appearing_position(&value) {
                    appearing_position = pos;
                }
            }
            _ => {}
        }
    }

    Ok(Settings {
        workspace_root,
        preferred_terminal,
        markdown_font_size,
        appearing_position,
    })
}

const CATEGORY_COLS: &str = "id, parent_id, name, slug, color, icon, sort_order";

pub async fn list_categories(pool: &SqlitePool) -> Result<Vec<Category>, AppError> {
    let rows = sqlx::query_as::<_, Category>(&format!(
        "SELECT {CATEGORY_COLS} FROM categories ORDER BY sort_order ASC, name ASC"
    ))
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn get_category(pool: &SqlitePool, id: &str) -> Result<Category, AppError> {
    sqlx::query_as::<_, Category>(&format!(
        "SELECT {CATEGORY_COLS} FROM categories WHERE id = ?"
    ))
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::new("NOT_FOUND", format!("Category not found: {id}")))
}

async fn parent_chain_len(
    pool: &SqlitePool,
    mut parent_id: Option<String>,
) -> Result<usize, AppError> {
    let mut n = 0usize;
    while let Some(id) = parent_id {
        n += 1;
        if n > 8 {
            return Err(AppError::new("depth", "Category hierarchy is too deep"));
        }
        let next: Option<Option<String>> =
            sqlx::query_as("SELECT parent_id FROM categories WHERE id = ?")
                .bind(&id)
                .fetch_optional(pool)
                .await?
                .map(|(p,)| p);
        let Some(pid) = next else {
            return Err(AppError::new(
                "NOT_FOUND",
                format!("Category not found: {id}"),
            ));
        };
        parent_id = pid;
    }
    Ok(n)
}

async fn sibling_conflict(
    pool: &SqlitePool,
    parent_id: Option<&str>,
    name: &str,
    slug: &str,
    exclude_id: Option<&str>,
) -> Result<(), AppError> {
    let siblings = sqlx::query_as::<_, Category>(&format!(
        "SELECT {CATEGORY_COLS} FROM categories WHERE parent_id IS ?"
    ))
    .bind(parent_id)
    .fetch_all(pool)
    .await?;
    for s in siblings {
        if exclude_id.is_some_and(|id| id == s.id) {
            continue;
        }
        if s.name == name {
            return Err(AppError::new(
                "DUPLICATE",
                format!("A category named '{name}' already exists here"),
            ));
        }
        if s.slug.eq_ignore_ascii_case(slug) {
            return Err(AppError::new(
                "DUPLICATE",
                format!("A category folder '{slug}' already exists here"),
            ));
        }
    }
    Ok(())
}

async fn next_sort_order(pool: &SqlitePool, parent_id: Option<&str>) -> Result<i64, AppError> {
    let max: Option<(i64,)> =
        sqlx::query_as("SELECT COALESCE(MAX(sort_order), -1) FROM categories WHERE parent_id IS ?")
            .bind(parent_id)
            .fetch_optional(pool)
            .await?;
    Ok(max.map(|t| t.0 + 1).unwrap_or(0))
}

pub async fn create_category(
    pool: &SqlitePool,
    parent_id: Option<&str>,
    name: &str,
    color: Option<&str>,
    icon: Option<&str>,
) -> Result<Category, AppError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::new("INVALID", "Category name is required"));
    }
    if let Some(pid) = parent_id {
        let _parent = get_category(pool, pid).await?;
        let depth = parent_chain_len(pool, Some(pid.to_string())).await?;
        if depth >= 4 {
            return Err(AppError::new("depth", "Category depth limit is 4"));
        }
    }
    let slug = paths::sanitize_slug(name);
    if slug.is_empty() {
        return Err(AppError::new(
            "INVALID",
            "Category name is not a valid folder name",
        ));
    }
    reject_reserved_root(parent_id, &slug)?;
    sibling_conflict(pool, parent_id, name, &slug, None).await?;
    let sort_order = next_sort_order(pool, parent_id).await?;
    let id = crate::models::new_id();
    sqlx::query(
        "INSERT INTO categories (id, parent_id, name, slug, color, icon, sort_order)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(parent_id)
    .bind(name)
    .bind(&slug)
    .bind(color)
    .bind(icon)
    .bind(sort_order)
    .execute(pool)
    .await
    .map_err(map_constraint)?;
    get_category(pool, &id).await
}

pub async fn rename_category(
    pool: &SqlitePool,
    id: &str,
    name: &str,
) -> Result<Category, AppError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::new("INVALID", "Category name is required"));
    }
    let existing = get_category(pool, id).await?;
    let slug = paths::sanitize_slug(name);
    if slug.is_empty() {
        return Err(AppError::new(
            "INVALID",
            "Category name is not a valid folder name",
        ));
    }
    reject_reserved_root(existing.parent_id.as_deref(), &slug)?;
    sibling_conflict(pool, existing.parent_id.as_deref(), name, &slug, Some(id)).await?;
    sqlx::query("UPDATE categories SET name = ?, slug = ? WHERE id = ?")
        .bind(name)
        .bind(&slug)
        .bind(id)
        .execute(pool)
        .await
        .map_err(map_constraint)?;
    get_category(pool, id).await
}

pub async fn recolor_category(
    pool: &SqlitePool,
    id: &str,
    color: Option<&str>,
) -> Result<Category, AppError> {
    let _ = get_category(pool, id).await?;
    sqlx::query("UPDATE categories SET color = ? WHERE id = ?")
        .bind(color)
        .bind(id)
        .execute(pool)
        .await?;
    get_category(pool, id).await
}

pub async fn set_category_icon(
    pool: &SqlitePool,
    id: &str,
    icon: Option<&str>,
) -> Result<Category, AppError> {
    let _ = get_category(pool, id).await?;
    sqlx::query("UPDATE categories SET icon = ? WHERE id = ?")
        .bind(icon)
        .bind(id)
        .execute(pool)
        .await?;
    get_category(pool, id).await
}

pub async fn reorder_categories(
    pool: &SqlitePool,
    parent_id: Option<&str>,
    ordered_ids: &[String],
) -> Result<(), AppError> {
    for (i, id) in ordered_ids.iter().enumerate() {
        let cat = get_category(pool, id).await?;
        if cat.parent_id.as_deref() != parent_id {
            return Err(AppError::new(
                "INVALID",
                "Category is not a child of the given parent",
            ));
        }
        sqlx::query("UPDATE categories SET sort_order = ? WHERE id = ?")
            .bind(i as i64)
            .bind(id)
            .execute(pool)
            .await?;
    }
    Ok(())
}

pub async fn delete_category(pool: &SqlitePool, id: &str) -> Result<(), AppError> {
    let _ = get_category(pool, id).await?;
    let children: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM categories WHERE parent_id = ?")
        .bind(id)
        .fetch_one(pool)
        .await?;
    if children.0 > 0 {
        return Err(AppError::new(
            "NOT_EMPTY",
            "Category still has child categories",
        ));
    }
    let repos: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM repositories WHERE category_id = ?")
        .bind(id)
        .fetch_one(pool)
        .await?;
    if repos.0 > 0 {
        return Err(AppError::new(
            "NOT_EMPTY",
            "Category still has repositories",
        ));
    }
    sqlx::query("DELETE FROM categories WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

const REPO_COLS: &str = "id, category_id, name, owner, remote_url, local_path, notes, is_bookmarked, date_added, last_opened, last_modified, path_exists";

pub async fn get_repository(pool: &SqlitePool, id: &str) -> Result<Repository, AppError> {
    sqlx::query_as::<_, Repository>(&format!(
        "SELECT {REPO_COLS} FROM repositories WHERE id = ?"
    ))
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::new("NOT_FOUND", format!("Repository not found: {id}")))
}

pub async fn list_repositories(pool: &SqlitePool) -> Result<Vec<Repository>, AppError> {
    let rows = sqlx::query_as::<_, Repository>(&format!(
        "SELECT {REPO_COLS} FROM repositories ORDER BY name ASC, id ASC"
    ))
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn set_path_exists(pool: &SqlitePool, id: &str, exists: bool) -> Result<(), AppError> {
    let res = sqlx::query("UPDATE repositories SET path_exists = ? WHERE id = ?")
        .bind(exists)
        .bind(id)
        .execute(pool)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::new(
            "NOT_FOUND",
            format!("Repository not found: {id}"),
        ));
    }
    Ok(())
}

pub async fn set_last_modified(
    pool: &SqlitePool,
    id: &str,
    last_modified: &str,
) -> Result<Repository, AppError> {
    let res = sqlx::query("UPDATE repositories SET last_modified = ? WHERE id = ?")
        .bind(last_modified)
        .bind(id)
        .execute(pool)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::new(
            "NOT_FOUND",
            format!("Repository not found: {id}"),
        ));
    }
    get_repository(pool, id).await
}

pub async fn insert_repository(
    pool: &SqlitePool,
    category_id: Option<&str>,
    name: &str,
    owner: &str,
    remote_url: &str,
    local_path: &str,
    last_modified: Option<&str>,
) -> Result<Repository, AppError> {
    let id = crate::models::new_id();
    let date_added = crate::models::now_rfc3339();
    sqlx::query(
        "INSERT INTO repositories
         (id, category_id, name, owner, remote_url, local_path, notes, is_bookmarked, date_added, last_modified, path_exists)
         VALUES (?, ?, ?, ?, ?, ?, '', 0, ?, ?, 1)",
    )
    .bind(&id)
    .bind(category_id)
    .bind(name)
    .bind(owner)
    .bind(remote_url)
    .bind(local_path)
    .bind(&date_added)
    .bind(last_modified)
    .execute(pool)
    .await
    .map_err(map_constraint)?;
    get_repository(pool, &id).await
}

pub async fn record_opened(pool: &SqlitePool, id: &str) -> Result<Repository, AppError> {
    let now = crate::models::now_rfc3339();
    let res = sqlx::query("UPDATE repositories SET last_opened = ? WHERE id = ?")
        .bind(&now)
        .bind(id)
        .execute(pool)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::new(
            "NOT_FOUND",
            format!("Repository not found: {id}"),
        ));
    }
    get_repository(pool, id).await
}

pub async fn set_bookmarked(
    pool: &SqlitePool,
    id: &str,
    bookmarked: bool,
) -> Result<Repository, AppError> {
    let res = sqlx::query("UPDATE repositories SET is_bookmarked = ? WHERE id = ?")
        .bind(bookmarked)
        .bind(id)
        .execute(pool)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::new(
            "NOT_FOUND",
            format!("Repository not found: {id}"),
        ));
    }
    get_repository(pool, id).await
}

pub async fn update_repository_location(
    pool: &SqlitePool,
    id: &str,
    category_id: Option<&str>,
    local_path: &str,
    path_exists: bool,
) -> Result<Repository, AppError> {
    let res = sqlx::query(
        "UPDATE repositories SET category_id = ?, local_path = ?, path_exists = ? WHERE id = ?",
    )
    .bind(category_id)
    .bind(local_path)
    .bind(path_exists)
    .bind(id)
    .execute(pool)
    .await
    .map_err(map_constraint)?;
    if res.rows_affected() == 0 {
        return Err(AppError::new(
            "NOT_FOUND",
            format!("Repository not found: {id}"),
        ));
    }
    get_repository(pool, id).await
}

/// Returns whether a row was deleted.
pub async fn delete_repository(pool: &SqlitePool, id: &str) -> Result<bool, AppError> {
    let res = sqlx::query("DELETE FROM repositories WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(res.rows_affected() > 0)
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
        assert_eq!(s.markdown_font_size, DEFAULT_MARKDOWN_FONT_SIZE);
        assert_eq!(s.appearing_position, AppearingPosition::Centered);
    }

    #[tokio::test]
    async fn category_parent_key_migration_is_idempotent() {
        let pool = init_in_memory().await;
        apply_0002_category_parent_key(&pool).await.unwrap();
        apply_0002_category_parent_key(&pool).await.unwrap();
    }

    #[tokio::test]
    async fn set_and_get_preferred_terminal() {
        let pool = init_in_memory().await;
        set_preferred_terminal(&pool, "wt.exe -d .").await.unwrap();
        let s = load_settings(&pool).await.unwrap();
        assert_eq!(s.preferred_terminal, "wt.exe -d .");
    }

    #[tokio::test]
    async fn set_and_get_markdown_font_size() {
        let pool = init_in_memory().await;
        set_markdown_font_size(&pool, 20).await.unwrap();
        let s = load_settings(&pool).await.unwrap();
        assert_eq!(s.markdown_font_size, 20);
    }

    #[tokio::test]
    async fn markdown_font_size_rejects_out_of_range() {
        let pool = init_in_memory().await;
        let err = set_markdown_font_size(&pool, 48).await.unwrap_err();
        assert_eq!(err.code, "INVALID");
        let s = load_settings(&pool).await.unwrap();
        assert_eq!(s.markdown_font_size, DEFAULT_MARKDOWN_FONT_SIZE);
    }

    #[tokio::test]
    async fn markdown_font_size_invalid_stored_value_falls_back() {
        let pool = init_in_memory().await;
        upsert_setting(&pool, KEY_MARKDOWN_FONT_SIZE, "nope")
            .await
            .unwrap();
        let s = load_settings(&pool).await.unwrap();
        assert_eq!(s.markdown_font_size, DEFAULT_MARKDOWN_FONT_SIZE);
    }

    #[tokio::test]
    async fn set_and_get_appearing_position() {
        let pool = init_in_memory().await;
        set_appearing_position(&pool, AppearingPosition::Right)
            .await
            .unwrap();
        let s = load_settings(&pool).await.unwrap();
        assert_eq!(s.appearing_position, AppearingPosition::Right);
    }

    #[tokio::test]
    async fn appearing_position_invalid_stored_value_falls_back() {
        let pool = init_in_memory().await;
        upsert_setting(&pool, KEY_APPEARING_POSITION, "diagonal")
            .await
            .unwrap();
        let s = load_settings(&pool).await.unwrap();
        assert_eq!(s.appearing_position, AppearingPosition::Centered);
    }

    #[tokio::test]
    async fn window_snapshot_round_trip() {
        let pool = init_in_memory().await;
        save_window_snapshot(
            &pool,
            &WindowSnapshot {
                width: Some(1024),
                height: Some(768),
                maximized: false,
            },
        )
        .await
        .unwrap();
        let layout = load_window_layout(&pool).await.unwrap();
        assert_eq!(layout.width, Some(1024));
        assert_eq!(layout.height, Some(768));
        assert!(!layout.maximized);
        assert_eq!(layout.appearing, AppearingPosition::Centered);
    }

    #[tokio::test]
    async fn window_snapshot_skip_size_keeps_previous_size() {
        let pool = init_in_memory().await;
        save_window_snapshot(
            &pool,
            &WindowSnapshot {
                width: Some(900),
                height: Some(700),
                maximized: false,
            },
        )
        .await
        .unwrap();
        save_window_snapshot(
            &pool,
            &WindowSnapshot {
                width: None,
                height: None,
                maximized: true,
            },
        )
        .await
        .unwrap();
        let layout = load_window_layout(&pool).await.unwrap();
        assert_eq!(layout.width, Some(900));
        assert_eq!(layout.height, Some(700));
        assert!(layout.maximized);
    }

    #[tokio::test]
    async fn tiny_saved_window_size_is_ignored() {
        let pool = init_in_memory().await;
        upsert_setting(&pool, KEY_WINDOW_WIDTH, "80").await.unwrap();
        upsert_setting(&pool, KEY_WINDOW_HEIGHT, "80").await.unwrap();
        let layout = load_window_layout(&pool).await.unwrap();
        assert_eq!(layout.width, None);
        assert_eq!(layout.height, None);
    }

    #[tokio::test]
    async fn custom_editors_round_trip() {
        let pool = init_in_memory().await;
        assert!(load_custom_editors(&pool).await.unwrap().is_empty());
        let list = vec![crate::editors::CustomEditor {
            id: "custom:1".into(),
            name: "Foo".into(),
            path: r"C:\ed\foo.exe".into(),
        }];
        save_custom_editors(&pool, &list).await.unwrap();
        let loaded = load_custom_editors(&pool).await.unwrap();
        assert_eq!(loaded, list);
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

    #[tokio::test]
    async fn create_category_sets_slug() {
        let pool = init_in_memory().await;
        let c = create_category(&pool, None, "Game Development", None, None)
            .await
            .unwrap();
        assert_eq!(c.name, "Game Development");
        assert_eq!(c.slug, "Game-Development");
        assert_eq!(c.parent_id, None);
        assert_eq!(c.sort_order, 0);
        let listed = list_categories(&pool).await.unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, c.id);
    }

    #[tokio::test]
    async fn create_category_rejects_duplicate_root_names() {
        let pool = init_in_memory().await;
        create_category(&pool, None, "Tools", None, None)
            .await
            .unwrap();
        let err = create_category(&pool, None, "Tools", None, None)
            .await
            .unwrap_err();
        assert_eq!(err.code, "DUPLICATE");
    }

    #[tokio::test]
    async fn unique_index_rejects_duplicate_root_names() {
        let pool = init_in_memory().await;
        sqlx::query(
            "INSERT INTO categories (id, parent_id, name, slug, sort_order)
             VALUES ('a', NULL, 'Tools', 'Tools', 0)",
        )
        .execute(&pool)
        .await
        .unwrap();
        let err = sqlx::query(
            "INSERT INTO categories (id, parent_id, name, slug, sort_order)
             VALUES ('b', NULL, 'Tools', 'Other', 1)",
        )
        .execute(&pool)
        .await
        .unwrap_err();
        assert!(
            matches!(&err, sqlx::Error::Database(db) if db.is_unique_violation()),
            "expected unique violation, got {err}"
        );
    }

    #[tokio::test]
    async fn create_category_rejects_reserved_uncategorized_root() {
        let pool = init_in_memory().await;
        let err = create_category(&pool, None, "Uncategorized", None, None)
            .await
            .unwrap_err();
        assert_eq!(err.code, "reserved");
        let err = create_category(&pool, None, "uncategorized", None, None)
            .await
            .unwrap_err();
        assert_eq!(err.code, "reserved");
    }

    #[tokio::test]
    async fn rename_category_rejects_reserved_uncategorized_root() {
        let pool = init_in_memory().await;
        let c = create_category(&pool, None, "Tools", None, None)
            .await
            .unwrap();
        let err = rename_category(&pool, &c.id, "Uncategorized")
            .await
            .unwrap_err();
        assert_eq!(err.code, "reserved");
        let still = get_category(&pool, &c.id).await.unwrap();
        assert_eq!(still.name, "Tools");
    }

    #[tokio::test]
    async fn create_category_enforces_depth_4() {
        let pool = init_in_memory().await;
        let a = create_category(&pool, None, "L1", None, None)
            .await
            .unwrap();
        let b = create_category(&pool, Some(&a.id), "L2", None, None)
            .await
            .unwrap();
        let c = create_category(&pool, Some(&b.id), "L3", None, None)
            .await
            .unwrap();
        let d = create_category(&pool, Some(&c.id), "L4", None, None)
            .await
            .unwrap();
        let err = create_category(&pool, Some(&d.id), "L5", None, None)
            .await
            .unwrap_err();
        assert_eq!(err.code, "depth");
    }

    #[tokio::test]
    async fn rename_category_updates_slug() {
        let pool = init_in_memory().await;
        let c = create_category(&pool, None, "Old", None, None)
            .await
            .unwrap();
        let c = rename_category(&pool, &c.id, "New Name").await.unwrap();
        assert_eq!(c.name, "New Name");
        assert_eq!(c.slug, "New-Name");
    }

    #[tokio::test]
    async fn recolor_and_icon() {
        let pool = init_in_memory().await;
        let c = create_category(&pool, None, "A", Some("#ff0000"), Some("folder"))
            .await
            .unwrap();
        assert_eq!(c.color.as_deref(), Some("#ff0000"));
        assert_eq!(c.icon.as_deref(), Some("folder"));
        let c = recolor_category(&pool, &c.id, Some("#00ff00"))
            .await
            .unwrap();
        assert_eq!(c.color.as_deref(), Some("#00ff00"));
        let c = set_category_icon(&pool, &c.id, None).await.unwrap();
        assert_eq!(c.icon, None);
    }

    #[tokio::test]
    async fn reorder_categories_sets_sort_order() {
        let pool = init_in_memory().await;
        let a = create_category(&pool, None, "A", None, None).await.unwrap();
        let b = create_category(&pool, None, "B", None, None).await.unwrap();
        reorder_categories(&pool, None, &[b.id.clone(), a.id.clone()])
            .await
            .unwrap();
        let listed = list_categories(&pool).await.unwrap();
        assert_eq!(listed[0].id, b.id);
        assert_eq!(listed[1].id, a.id);
        assert_eq!(listed[0].sort_order, 0);
        assert_eq!(listed[1].sort_order, 1);
    }

    #[tokio::test]
    async fn delete_category_fails_with_children() {
        let pool = init_in_memory().await;
        let a = create_category(&pool, None, "A", None, None).await.unwrap();
        create_category(&pool, Some(&a.id), "B", None, None)
            .await
            .unwrap();
        let err = delete_category(&pool, &a.id).await.unwrap_err();
        assert_eq!(err.code, "NOT_EMPTY");
    }

    #[tokio::test]
    async fn delete_category_fails_with_repos() {
        let pool = init_in_memory().await;
        let a = create_category(&pool, None, "A", None, None).await.unwrap();
        sqlx::query(
            "INSERT INTO repositories
             (id, category_id, name, owner, remote_url, local_path, notes, is_bookmarked, date_added)
             VALUES (?, ?, 'n', 'o', 'u', 'C:\\r', '', 0, 't')",
        )
        .bind("repo1")
        .bind(&a.id)
        .execute(&pool)
        .await
        .unwrap();
        let err = delete_category(&pool, &a.id).await.unwrap_err();
        assert_eq!(err.code, "NOT_EMPTY");
    }

    #[tokio::test]
    async fn delete_category_empty_ok() {
        let pool = init_in_memory().await;
        let a = create_category(&pool, None, "A", None, None).await.unwrap();
        delete_category(&pool, &a.id).await.unwrap();
        assert!(list_categories(&pool).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn insert_repository_sets_path_exists_and_date() {
        let pool = init_in_memory().await;
        let repo = insert_repository(
            &pool,
            None,
            "Hello-World",
            "octocat",
            "https://github.com/octocat/Hello-World.git",
            "C:\\ws\\Uncategorized\\Hello-World",
            Some("2026-01-01T00:00:00+00:00"),
        )
        .await
        .unwrap();
        assert_eq!(repo.name, "Hello-World");
        assert_eq!(repo.owner, "octocat");
        assert_eq!(repo.category_id, None);
        assert!(repo.path_exists);
        assert!(!repo.is_bookmarked);
        assert_eq!(
            repo.last_modified.as_deref(),
            Some("2026-01-01T00:00:00+00:00")
        );
        assert!(!repo.date_added.is_empty());
    }

    #[tokio::test]
    async fn list_repositories_returns_inserted() {
        let pool = init_in_memory().await;
        insert_repository(
            &pool,
            None,
            "Beta",
            "o",
            "https://github.com/o/Beta.git",
            "C:\\ws\\Beta",
            None,
        )
        .await
        .unwrap();
        insert_repository(
            &pool,
            None,
            "Alpha",
            "o",
            "https://github.com/o/Alpha.git",
            "C:\\ws\\Alpha",
            None,
        )
        .await
        .unwrap();
        let list = list_repositories(&pool).await.unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "Alpha");
        assert_eq!(list[1].name, "Beta");
    }

    #[tokio::test]
    async fn set_path_exists_flips_flag() {
        let pool = init_in_memory().await;
        let repo = insert_repository(
            &pool,
            None,
            "Gone",
            "o",
            "https://github.com/o/Gone.git",
            "C:\\ws\\Gone",
            None,
        )
        .await
        .unwrap();
        assert!(repo.path_exists);
        set_path_exists(&pool, &repo.id, false).await.unwrap();
        let again = get_repository(&pool, &repo.id).await.unwrap();
        assert!(!again.path_exists);
    }

    #[tokio::test]
    async fn record_opened_sets_timestamp() {
        let pool = init_in_memory().await;
        let repo = insert_repository(
            &pool,
            None,
            "Hello",
            "o",
            "https://github.com/o/Hello.git",
            "C:\\ws\\Hello",
            None,
        )
        .await
        .unwrap();
        assert!(repo.last_opened.is_none());
        let updated = record_opened(&pool, &repo.id).await.unwrap();
        assert!(updated.last_opened.is_some());
        assert!(!updated.last_opened.as_ref().unwrap().is_empty());
    }

    #[tokio::test]
    async fn record_opened_missing_id() {
        let pool = init_in_memory().await;
        let err = record_opened(&pool, "nope").await.unwrap_err();
        assert_eq!(err.code, "NOT_FOUND");
    }

    #[tokio::test]
    async fn set_bookmarked_toggles_flag() {
        let pool = init_in_memory().await;
        let repo = insert_repository(
            &pool,
            None,
            "Pinned",
            "o",
            "https://github.com/o/Pinned.git",
            "C:\\ws\\Pinned",
            None,
        )
        .await
        .unwrap();
        assert!(!repo.is_bookmarked);
        let on = set_bookmarked(&pool, &repo.id, true).await.unwrap();
        assert!(on.is_bookmarked);
        let off = set_bookmarked(&pool, &repo.id, false).await.unwrap();
        assert!(!off.is_bookmarked);
        assert!(!get_repository(&pool, &repo.id).await.unwrap().is_bookmarked);
    }

    #[tokio::test]
    async fn set_bookmarked_missing_id() {
        let pool = init_in_memory().await;
        let err = set_bookmarked(&pool, "nope", true).await.unwrap_err();
        assert_eq!(err.code, "NOT_FOUND");
    }

    #[tokio::test]
    async fn update_repository_location_sets_category_and_path() {
        let pool = init_in_memory().await;
        let cat = create_category(&pool, None, "Tools", None, None)
            .await
            .unwrap();
        let repo = insert_repository(
            &pool,
            None,
            "Hello-World",
            "o",
            "https://github.com/o/Hello-World.git",
            "C:\\ws\\Uncategorized\\Hello-World",
            None,
        )
        .await
        .unwrap();
        let updated = update_repository_location(
            &pool,
            &repo.id,
            Some(&cat.id),
            "C:\\ws\\Tools\\Hello-World",
            true,
        )
        .await
        .unwrap();
        assert_eq!(updated.category_id.as_deref(), Some(cat.id.as_str()));
        assert_eq!(updated.local_path, "C:\\ws\\Tools\\Hello-World");
        assert!(updated.path_exists);
    }

    #[tokio::test]
    async fn update_repository_location_missing_id() {
        let pool = init_in_memory().await;
        let err = update_repository_location(&pool, "nope", None, "C:\\ws\\x", false)
            .await
            .unwrap_err();
        assert_eq!(err.code, "NOT_FOUND");
    }

    #[tokio::test]
    async fn delete_repository_removes_row() {
        let pool = init_in_memory().await;
        let repo = insert_repository(
            &pool,
            None,
            "Bye",
            "o",
            "https://github.com/o/Bye.git",
            "C:\\ws\\Bye",
            None,
        )
        .await
        .unwrap();
        assert!(delete_repository(&pool, &repo.id).await.unwrap());
        let err = get_repository(&pool, &repo.id).await.unwrap_err();
        assert_eq!(err.code, "NOT_FOUND");
    }

    #[tokio::test]
    async fn delete_repository_missing_id() {
        let pool = init_in_memory().await;
        assert!(!delete_repository(&pool, "nope").await.unwrap());
    }
}
