use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::{Arc, Mutex};

use serde::Serialize;
use sqlx::SqlitePool;
use tauri::{Emitter, State};

use crate::db;
use crate::error::AppError;
use crate::git;
use crate::github::{self, RepoRef};
use crate::models::{Category, GitCheck, Repository, Settings};
use crate::paths;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub type CloneChildSlot = Arc<Mutex<Option<Child>>>;

pub fn new_clone_slot() -> CloneChildSlot {
    Arc::new(Mutex::new(None))
}

#[derive(Clone, Serialize)]
struct CloneProgress {
    repo: String,
    line: String,
}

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

pub async fn resolve_clone_plan(
    pool: &SqlitePool,
    input: &str,
    category_id: Option<&str>,
) -> Result<(RepoRef, PathBuf), AppError> {
    let parsed = github::parse_repo_input(input)?;
    let settings = db::load_settings(pool).await?;
    let workspace = settings.workspace_root.ok_or_else(|| {
        AppError::new(
            "NO_WORKSPACE",
            "Choose a workspace folder in settings before cloning",
        )
    })?;
    if let Some(id) = category_id {
        db::get_category(pool, id).await?;
    }
    let dest = paths::workspace_dest(pool, &workspace, category_id, &parsed.name).await?;
    if dest.exists() {
        return Err(AppError::new(
            "exists",
            format!("Destination already exists: {}", dest.display()),
        ));
    }
    Ok((parsed, dest))
}

fn lock_slot(slot: &CloneChildSlot) -> Result<std::sync::MutexGuard<'_, Option<Child>>, AppError> {
    slot.lock()
        .map_err(|_| AppError::new("IO", "clone lock poisoned"))
}

fn recycle_dest(dest: &Path) -> Result<(), AppError> {
    if dest.exists() {
        trash::delete(dest).map_err(|e| {
            AppError::new(
                "IO",
                format!("Failed to send incomplete clone to Recycle Bin: {e}"),
            )
        })?;
    }
    Ok(())
}

fn run_clone(
    url: &str,
    dest: &Path,
    repo: &str,
    slot: &CloneChildSlot,
    app: &tauri::AppHandle,
) -> Result<(), AppError> {
    let stderr = {
        let mut g = lock_slot(slot)?;
        if g.is_some() {
            return Err(AppError::new("BUSY", "A clone is already in progress"));
        }
        let mut child = git::spawn_clone(url, dest)
            .map_err(|e| AppError::new("clone_failed", format!("Failed to start git: {e}")))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| AppError::new("clone_failed", "git stderr was not piped"))?;
        *g = Some(child);
        stderr
    };

    let mut reader = BufReader::new(stderr);
    let mut buf = Vec::new();
    let mut collected = String::new();
    loop {
        match git::read_git_progress_line(&mut reader, &mut buf) {
            Ok(Some(line)) => {
                collected.push_str(&line);
                collected.push('\n');
                let _ = app.emit(
                    "clone-progress",
                    CloneProgress {
                        repo: repo.to_string(),
                        line,
                    },
                );
            }
            Ok(None) => break,
            Err(e) => {
                let _ = lock_slot(slot)?.take();
                recycle_dest(dest)?;
                return Err(AppError::new("clone_failed", e.to_string()));
            }
        }
    }

    let wait_res = {
        let mut g = lock_slot(slot)?;
        match g.take() {
            Some(mut child) => child.wait(),
            None => {
                recycle_dest(dest)?;
                return Err(AppError::new("clone_failed", "Clone process was lost"));
            }
        }
    };

    let status = match wait_res {
        Ok(s) => s,
        Err(e) => {
            recycle_dest(dest)?;
            return Err(AppError::new("clone_failed", e.to_string()));
        }
    };

    if !status.success() {
        recycle_dest(dest)?;
        return Err(AppError::new(
            "clone_failed",
            git::stderr_tail(&collected, 2000),
        ));
    }
    Ok(())
}

fn dest_mtime_rfc3339(dest: &Path) -> Option<String> {
    dest.metadata()
        .and_then(|m| m.modified())
        .ok()
        .map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339())
}

#[tauri::command]
pub async fn add_repository(
    app: tauri::AppHandle,
    pool: State<'_, SqlitePool>,
    clone_slot: State<'_, CloneChildSlot>,
    input: String,
    category_id: Option<String>,
) -> Result<Repository, AppError> {
    let pool = pool.inner().clone();
    let slot = clone_slot.inner().clone();
    let (parsed, dest) = resolve_clone_plan(&pool, &input, category_id.as_deref()).await?;
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let url = parsed.clone_url.clone();
    let dest_for_clone = dest.clone();
    let repo_name = parsed.name.clone();
    let app_for_clone = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        run_clone(&url, &dest_for_clone, &repo_name, &slot, &app_for_clone)
    })
    .await
    .map_err(|e| AppError::new("clone_failed", e.to_string()))??;

    let last_modified = dest_mtime_rfc3339(&dest);
    db::insert_repository(
        &pool,
        category_id.as_deref(),
        &parsed.name,
        &parsed.owner,
        &parsed.clone_url,
        &dest.to_string_lossy(),
        last_modified.as_deref(),
    )
    .await
}

#[tauri::command]
pub async fn cancel_clone(clone_slot: State<'_, CloneChildSlot>) -> Result<(), AppError> {
    let mut g = lock_slot(&clone_slot)?;
    if let Some(child) = g.as_mut() {
        let _ = child.kill();
    }
    Ok(())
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

    #[tokio::test]
    async fn resolve_clone_plan_requires_workspace() {
        let pool = db::init_in_memory().await;
        let err = resolve_clone_plan(&pool, "octocat/Hello-World", None)
            .await
            .unwrap_err();
        assert_eq!(err.code, "NO_WORKSPACE");
    }

    #[tokio::test]
    async fn resolve_clone_plan_rejects_existing_dest() {
        let pool = db::init_in_memory().await;
        let dir = unique_temp_dir("repoorganizer-clone-exists");
        db::set_workspace(&pool, dir.to_str().unwrap())
            .await
            .unwrap();
        let dest = dir.join("Uncategorized").join("Hello-World");
        std::fs::create_dir_all(&dest).unwrap();
        let err = resolve_clone_plan(&pool, "octocat/Hello-World", None)
            .await
            .unwrap_err();
        assert_eq!(err.code, "exists");
    }

    #[tokio::test]
    async fn resolve_clone_plan_rejects_invalid_repo() {
        let pool = db::init_in_memory().await;
        let dir = unique_temp_dir("repoorganizer-clone-invalid");
        db::set_workspace(&pool, dir.to_str().unwrap())
            .await
            .unwrap();
        let err = resolve_clone_plan(&pool, "not-a-repo", None)
            .await
            .unwrap_err();
        assert_eq!(err.code, "INVALID_REPO");
    }
}
