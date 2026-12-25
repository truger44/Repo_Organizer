use sqlx::SqlitePool;
use tauri::State;

use crate::db;
use crate::error::AppError;
use crate::models::{Category, GitCheck, Settings};
use crate::paths;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Confirm `path` exists and is a directory; return an absolute path string.
pub fn resolve_workspace_dir(path: &str) -> Result<String, AppError> {
    let meta = std::fs::metadata(path).map_err(|_| {
        AppError::new("NOT_FOUND", format!("Path does not exist: {path}"))
    })?;
    if !meta.is_dir() {
        return Err(AppError::new(
            "NOT_A_DIRECTORY",
            format!("Path is not a directory: {path}"),
        ));
    }
    let abs = std::path::absolute(path)?;
    Ok(abs.to_string_lossy().into_owned())
}

pub fn git_version() -> GitCheck {
    let mut cmd = std::process::Command::new("git");
    cmd.arg("--version");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    match cmd.output() {
        Ok(out) if out.status.success() => {
            let version = String::from_utf8_lossy(&out.stdout).trim().to_string();
            GitCheck {
                present: true,
                version: if version.is_empty() {
                    None
                } else {
                    Some(version)
                },
            }
        }
        _ => GitCheck {
            present: false,
            version: None,
        },
    }
}

#[tauri::command]
pub async fn get_settings(pool: State<'_, SqlitePool>) -> Result<Settings, AppError> {
    db::load_settings(&pool).await
}

#[tauri::command]
pub async fn set_workspace_root(
    pool: State<'_, SqlitePool>,
    path: String,
) -> Result<Settings, AppError> {
    let abs = resolve_workspace_dir(&path)?;
    db::set_workspace(&pool, &abs).await?;
    db::load_settings(&pool).await
}

#[tauri::command]
pub async fn set_preferred_terminal(
    pool: State<'_, SqlitePool>,
    cmd: String,
) -> Result<Settings, AppError> {
    db::set_preferred_terminal(&pool, &cmd).await?;
    db::load_settings(&pool).await
}

#[tauri::command]
pub async fn check_git() -> Result<GitCheck, AppError> {
    Ok(git_version())
}

#[tauri::command]
pub async fn list_categories(pool: State<'_, SqlitePool>) -> Result<Vec<Category>, AppError> {
    db::list_categories(&pool).await
}

#[tauri::command]
pub async fn create_category(
    pool: State<'_, SqlitePool>,
    parent_id: Option<String>,
    name: String,
    color: Option<String>,
    icon: Option<String>,
) -> Result<Category, AppError> {
    db::create_category(
        &pool,
        parent_id.as_deref(),
        &name,
        color.as_deref(),
        icon.as_deref(),
    )
    .await
}

pub async fn rename_category_inner(
    pool: &SqlitePool,
    id: &str,
    name: &str,
) -> Result<Category, AppError> {
    let before = db::get_category(pool, id).await?;
    let old_rel = paths::category_rel_path(pool, Some(id)).await?;
    let settings = db::load_settings(pool).await?;
    let preview_slug = paths::sanitize_slug(name.trim());
    let new_rel = match before.parent_id.as_deref() {
        Some(pid) => {
            let parent_rel = paths::category_rel_path(pool, Some(pid)).await?;
            parent_rel.join(&preview_slug)
        }
        None => std::path::PathBuf::from(&preview_slug),
    };
    let mut moved = false;
    if let Some(ws) = settings.workspace_root.as_deref() {
        moved = paths::rename_category_dir(std::path::Path::new(ws), &old_rel, &new_rel)?;
    }
    match db::rename_category(pool, id, name).await {
        Ok(updated) => Ok(updated),
        Err(db_err) => {
            if moved {
                if let Some(ws) = settings.workspace_root.as_deref() {
                    if let Err(rb) =
                        paths::rename_category_dir(std::path::Path::new(ws), &new_rel, &old_rel)
                    {
                        return Err(AppError::new(
                            "IO",
                            format!(
                                "Folder renamed but database update failed ({db_err}); restore also failed: {rb}"
                            ),
                        ));
                    }
                }
            }
            Err(db_err)
        }
    }
}

#[tauri::command]
pub async fn rename_category(
    pool: State<'_, SqlitePool>,
    id: String,
    name: String,
) -> Result<Category, AppError> {
    rename_category_inner(&pool, &id, &name).await
}

#[tauri::command]
pub async fn recolor_category(
    pool: State<'_, SqlitePool>,
    id: String,
    color: Option<String>,
) -> Result<Category, AppError> {
    db::recolor_category(&pool, &id, color.as_deref()).await
}

#[tauri::command]
pub async fn set_category_icon(
    pool: State<'_, SqlitePool>,
    id: String,
    icon: Option<String>,
) -> Result<Category, AppError> {
    db::set_category_icon(&pool, &id, icon.as_deref()).await
}

#[tauri::command]
pub async fn reorder_categories(
    pool: State<'_, SqlitePool>,
    parent_id: Option<String>,
    ordered_ids: Vec<String>,
) -> Result<(), AppError> {
    db::reorder_categories(&pool, parent_id.as_deref(), &ordered_ids).await
}

#[tauri::command]
pub async fn delete_category(pool: State<'_, SqlitePool>, id: String) -> Result<(), AppError> {
    db::delete_category(&pool, &id).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn resolve_workspace_dir_rejects_missing() {
        let err = resolve_workspace_dir("C:\\this-path-should-not-exist-repoorganizer").unwrap_err();
        assert_eq!(err.code, "NOT_FOUND");
    }

    #[test]
    fn resolve_workspace_dir_rejects_file() {
        let dir = std::env::temp_dir();
        let file = dir.join("repoorganizer-settings-test.txt");
        {
            let mut f = std::fs::File::create(&file).unwrap();
            writeln!(f, "x").unwrap();
        }
        let err = resolve_workspace_dir(file.to_str().unwrap()).unwrap_err();
        assert_eq!(err.code, "NOT_A_DIRECTORY");
    }

    #[test]
    fn resolve_workspace_dir_accepts_directory() {
        let dir = std::env::temp_dir();
        let abs = resolve_workspace_dir(dir.to_str().unwrap()).unwrap();
        assert!(std::path::Path::new(&abs).is_dir());
        assert!(std::path::Path::new(&abs).is_absolute());
    }

    #[test]
    fn git_version_does_not_panic() {
        let _ = git_version();
    }

    fn unique_temp_dir(prefix: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "{prefix}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[tokio::test]
    async fn rename_moves_folder_when_present() {
        let pool = db::init_in_memory().await;
        let dir = unique_temp_dir("repoorganizer-cat-rename");
        db::set_workspace(&pool, dir.to_str().unwrap())
            .await
            .unwrap();
        let c = db::create_category(&pool, None, "Old Name", None, None)
            .await
            .unwrap();
        let old_path = dir.join("Old-Name");
        std::fs::create_dir_all(&old_path).unwrap();
        std::fs::write(old_path.join("marker.txt"), "x").unwrap();
        let c = rename_category_inner(&pool, &c.id, "New Name")
            .await
            .unwrap();
        assert_eq!(c.slug, "New-Name");
        assert!(!old_path.exists());
        assert!(dir.join("New-Name").join("marker.txt").is_file());
    }

    #[tokio::test]
    async fn rename_fails_if_dest_exists() {
        let pool = db::init_in_memory().await;
        let dir = unique_temp_dir("repoorganizer-cat-exists");
        db::set_workspace(&pool, dir.to_str().unwrap())
            .await
            .unwrap();
        let c = db::create_category(&pool, None, "Old Name", None, None)
            .await
            .unwrap();
        std::fs::create_dir_all(dir.join("Old-Name")).unwrap();
        std::fs::create_dir_all(dir.join("New-Name")).unwrap();
        let err = rename_category_inner(&pool, &c.id, "New Name")
            .await
            .unwrap_err();
        assert_eq!(err.code, "exists");
        let still = db::get_category(&pool, &c.id).await.unwrap();
        assert_eq!(still.name, "Old Name");
        assert_eq!(still.slug, "Old-Name");
    }
}
