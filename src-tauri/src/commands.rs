use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, ExitStatus};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use sqlx::SqlitePool;
use tauri::{Emitter, Manager, State};

use crate::db;
use crate::editors::{self, CustomEditorView, EditorInfo, RealFs};
use crate::error::AppError;
use crate::git;
use crate::github::{self, RepoRef};
use crate::models::{Category, GitCheck, GitStatus, RepoUpdate, Repository, Settings};
use crate::paths;
use crate::terminal::{self, LaunchSpec};
use crate::winpos::{self, parse_appearing_position};
use tauri_plugin_opener::OpenerExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub enum CloneJob {
    Idle,
    Pending { cancel: bool },
    Running { child: Child, cancel: bool },
}

pub type CloneChildSlot = Arc<Mutex<CloneJob>>;

pub fn new_clone_slot() -> CloneChildSlot {
    Arc::new(Mutex::new(CloneJob::Idle))
}

/// Serializes in-process `move_repository` calls (same or different ids).
pub type MoveLock = Arc<tokio::sync::Mutex<()>>;

pub fn new_move_lock() -> MoveLock {
    Arc::new(tokio::sync::Mutex::new(()))
}

#[derive(Clone, Serialize)]
struct CloneProgress {
    repo: String,
    line: String,
}

/// Confirm `path` exists and is a directory; return an absolute path string.
pub fn resolve_workspace_dir(path: &str) -> Result<String, AppError> {
    let meta = std::fs::metadata(path)
        .map_err(|_| AppError::new("NOT_FOUND", format!("Path does not exist: {path}")))?;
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
pub async fn set_markdown_font_size(
    pool: State<'_, SqlitePool>,
    size: u32,
) -> Result<Settings, AppError> {
    db::set_markdown_font_size(&pool, size).await?;
    db::load_settings(&pool).await
}

#[tauri::command]
pub async fn set_appearing_position(
    app: tauri::AppHandle,
    pool: State<'_, SqlitePool>,
    position: String,
) -> Result<Settings, AppError> {
    let parsed = parse_appearing_position(&position).ok_or_else(|| {
        AppError::new(
            "INVALID",
            "Appearing position must be Left, Centered, or Right",
        )
    })?;
    db::set_appearing_position(&pool, parsed).await?;
    if let Some(window) = app.get_webview_window("main") {
        if let Ok(mut layout) = db::load_window_layout(&pool).await {
            layout.maximized = false;
            layout.width = None;
            layout.height = None;
            winpos::apply_to_window(&window.as_ref().window(), &layout);
        }
    }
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
) -> Result<(RepoRef, PathBuf, PathBuf), AppError> {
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
    Ok((parsed, dest, PathBuf::from(workspace)))
}

fn lock_slot(slot: &CloneChildSlot) -> Result<std::sync::MutexGuard<'_, CloneJob>, AppError> {
    slot.lock()
        .map_err(|_| AppError::new("IO", "clone lock poisoned"))
}

fn reserve_clone(slot: &CloneChildSlot) -> Result<(), AppError> {
    let mut g = lock_slot(slot)?;
    match &*g {
        CloneJob::Idle => {
            *g = CloneJob::Pending { cancel: false };
            Ok(())
        }
        _ => Err(AppError::new("BUSY", "A clone is already in progress")),
    }
}

fn release_clone_slot(slot: &CloneChildSlot) {
    if let Ok(mut g) = lock_slot(slot) {
        *g = CloneJob::Idle;
    }
}

fn request_cancel(slot: &CloneChildSlot) -> Result<(), AppError> {
    let mut g = lock_slot(slot)?;
    match &mut *g {
        CloneJob::Idle => {}
        CloneJob::Pending { cancel } => *cancel = true,
        CloneJob::Running { child, cancel } => {
            *cancel = true;
            let _ = child.kill();
        }
    }
    Ok(())
}

fn spawn_into_slot(slot: &CloneChildSlot, url: &str, dest: &Path) -> Result<ChildStderr, AppError> {
    let mut g = lock_slot(slot)?;
    let canceled = match &*g {
        CloneJob::Pending { cancel } => *cancel,
        CloneJob::Idle => {
            return Err(AppError::new("clone_failed", "Clone was not reserved"));
        }
        CloneJob::Running { .. } => {
            return Err(AppError::new("BUSY", "A clone is already in progress"));
        }
    };
    if canceled {
        *g = CloneJob::Idle;
        return Err(AppError::new("clone_failed", "Clone canceled"));
    }
    let mut child = match git::spawn_clone(url, dest) {
        Ok(c) => c,
        Err(e) => {
            *g = CloneJob::Idle;
            return Err(AppError::new(
                "clone_failed",
                format!("Failed to start git: {e}"),
            ));
        }
    };
    let stderr = match child.stderr.take() {
        Some(s) => s,
        None => {
            let _ = child.kill();
            let _ = child.wait();
            *g = CloneJob::Idle;
            return Err(AppError::new("clone_failed", "git stderr was not piped"));
        }
    };
    *g = CloneJob::Running {
        child,
        cancel: false,
    };
    Ok(stderr)
}

/// Kill and wait the stored child, then mark the slot idle.
fn reap_running_child(slot: &CloneChildSlot) {
    let job = lock_slot(slot)
        .ok()
        .map(|mut g| std::mem::replace(&mut *g, CloneJob::Idle));
    if let Some(CloneJob::Running { mut child, .. }) = job {
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn wait_running_child(slot: &CloneChildSlot) -> Result<ExitStatus, AppError> {
    let job = {
        let mut g = lock_slot(slot)?;
        std::mem::replace(&mut *g, CloneJob::Idle)
    };
    match job {
        CloneJob::Running { mut child, .. } => child
            .wait()
            .map_err(|e| AppError::new("clone_failed", e.to_string())),
        CloneJob::Pending { cancel: true } => Err(AppError::new("clone_failed", "Clone canceled")),
        _ => Err(AppError::new("clone_failed", "Clone process was lost")),
    }
}

fn clone_failed_with_recycle(git_msg: &str, trash_err: Option<String>) -> AppError {
    match trash_err {
        None => AppError::new("clone_failed", git_msg),
        Some(t) => AppError::new(
            "clone_failed",
            format!("{git_msg}; also failed to Recycle Bin incomplete clone: {t}"),
        ),
    }
}

/// Recycle only this clone's dest (never a parent / workspace). Always `clone_failed`.
fn recycle_created_dest(workspace: &Path, dest: &Path, git_msg: &str) -> AppError {
    if !dest.exists() {
        return clone_failed_with_recycle(git_msg, None);
    }
    let name_ok = dest
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(paths::is_safe_clone_name);
    if !name_ok || !paths::is_strict_child(workspace, dest) {
        return AppError::new(
            "clone_failed",
            format!(
                "{git_msg}; refusing to Recycle Bin unsafe destination {}",
                dest.display()
            ),
        );
    }
    match trash::delete(dest) {
        Ok(()) => clone_failed_with_recycle(git_msg, None),
        Err(e) => clone_failed_with_recycle(git_msg, Some(e.to_string())),
    }
}

fn run_clone(
    url: &str,
    dest: &Path,
    workspace: &Path,
    repo: &str,
    slot: &CloneChildSlot,
    app: &tauri::AppHandle,
) -> Result<(), AppError> {
    let stderr = match spawn_into_slot(slot, url, dest) {
        Ok(s) => s,
        Err(e) => {
            if dest.exists() {
                return Err(recycle_created_dest(workspace, dest, &e.message));
            }
            return Err(e);
        }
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
                reap_running_child(slot);
                return Err(recycle_created_dest(workspace, dest, &e.to_string()));
            }
        }
    }

    let status = match wait_running_child(slot) {
        Ok(s) => s,
        Err(e) => {
            return Err(recycle_created_dest(workspace, dest, &e.message));
        }
    };

    if !status.success() {
        return Err(recycle_created_dest(
            workspace,
            dest,
            &git::stderr_tail(&collected, 2000),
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
    let (parsed, dest, workspace) =
        resolve_clone_plan(&pool, &input, category_id.as_deref()).await?;
    // Dest already existed → `exists` above. Recycle only this dest if git creates it later.
    reserve_clone(&slot)?;
    if let Some(parent) = dest.parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            release_clone_slot(&slot);
            return Err(e.into());
        }
    }

    let url = parsed.clone_url.clone();
    let dest_for_clone = dest.clone();
    let workspace_for_clone = workspace.clone();
    let repo_name = parsed.name.clone();
    let app_for_clone = app.clone();
    let slot_for_clone = slot.clone();
    let clone_res = tauri::async_runtime::spawn_blocking(move || {
        run_clone(
            &url,
            &dest_for_clone,
            &workspace_for_clone,
            &repo_name,
            &slot_for_clone,
            &app_for_clone,
        )
    })
    .await;
    match clone_res {
        Ok(Ok(())) => {}
        Ok(Err(e)) => return Err(e),
        Err(e) => {
            reap_running_child(&slot);
            return Err(recycle_created_dest(&workspace, &dest, &e.to_string()));
        }
    }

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
    request_cancel(&clone_slot)
}

const README_NAMES: &[&str] = &["README.md", "readme.md", "README.MD", "Readme.md"];

pub fn read_readme_file(dir: &Path) -> Option<String> {
    if !dir.is_dir() {
        return None;
    }
    for name in README_NAMES {
        let path = dir.join(name);
        if let Ok(text) = std::fs::read_to_string(&path) {
            return Some(text);
        }
    }
    None
}

#[tauri::command]
pub async fn list_repositories(pool: State<'_, SqlitePool>) -> Result<Vec<Repository>, AppError> {
    db::list_repositories(&pool).await
}

/// Probe `fs::exists` for every repository in one command and persist `path_exists`.
pub async fn refresh_path_existence_inner(pool: &SqlitePool) -> Result<Vec<Repository>, AppError> {
    let repos = db::list_repositories(pool).await?;
    for repo in &repos {
        let exists = std::fs::exists(Path::new(&repo.local_path)).unwrap_or(false);
        if exists != repo.path_exists {
            db::set_path_exists(pool, &repo.id, exists).await?;
        }
    }
    db::list_repositories(pool).await
}

#[tauri::command]
pub async fn refresh_path_existence(
    pool: State<'_, SqlitePool>,
) -> Result<Vec<Repository>, AppError> {
    refresh_path_existence_inner(&pool).await
}

pub async fn read_readme_inner(pool: &SqlitePool, id: &str) -> Result<Option<String>, AppError> {
    let repo = db::get_repository(pool, id).await?;
    let dir = PathBuf::from(&repo.local_path);
    let exists = dir.is_dir();
    if exists != repo.path_exists {
        db::set_path_exists(pool, id, exists).await?;
    }
    if !exists {
        return Ok(None);
    }
    Ok(read_readme_file(&dir))
}

#[tauri::command]
pub async fn read_readme(
    pool: State<'_, SqlitePool>,
    id: String,
) -> Result<Option<String>, AppError> {
    read_readme_inner(&pool, &id).await
}

pub async fn open_terminal_inner(
    pool: &SqlitePool,
    id: &str,
    lookup: impl Fn(&str) -> bool,
    spawn: impl Fn(&LaunchSpec) -> Result<(), AppError>,
) -> Result<(), AppError> {
    let repo = db::get_repository(pool, id).await?;
    let dir = PathBuf::from(&repo.local_path);
    let exists = dir.is_dir();
    if exists != repo.path_exists {
        db::set_path_exists(pool, id, exists).await?;
    }
    if !exists {
        return Err(AppError::new(
            "missing_path",
            format!("Repository folder is missing: {}", repo.local_path),
        ));
    }
    let settings = db::load_settings(pool).await?;
    let spec = terminal::select_launch(&settings.preferred_terminal, &repo.local_path, lookup)?;
    spawn(&spec)?;
    db::record_opened(pool, id).await?;
    Ok(())
}

async fn require_repo_dir(pool: &SqlitePool, id: &str) -> Result<(Repository, PathBuf), AppError> {
    let repo = db::get_repository(pool, id).await?;
    let dir = PathBuf::from(&repo.local_path);
    let exists = dir.is_dir();
    if exists != repo.path_exists {
        db::set_path_exists(pool, id, exists).await?;
    }
    if !exists {
        return Err(AppError::new(
            "missing_path",
            format!("Repository folder is missing: {}", repo.local_path),
        ));
    }
    Ok((repo, dir))
}

pub async fn git_status_inner(pool: &SqlitePool, id: &str) -> Result<GitStatus, AppError> {
    let repo = db::get_repository(pool, id).await?;
    Ok(git::status_at(Path::new(&repo.local_path)))
}

#[tauri::command]
pub async fn git_status(pool: State<'_, SqlitePool>, id: String) -> Result<GitStatus, AppError> {
    git_status_inner(&pool, &id).await
}

pub async fn check_for_update_inner(pool: &SqlitePool, id: &str) -> Result<RepoUpdate, AppError> {
    let (_repo, dir) = require_repo_dir(pool, id).await?;
    let dest = dir.clone();
    let result = tauri::async_runtime::spawn_blocking(move || git::update_at(&dest))
        .await
        .map_err(|e| AppError::new("IO", e.to_string()))??;
    if result.outcome == crate::models::UpdateOutcome::Updated {
        if let Some(mtime) = dest_mtime_rfc3339(&dir) {
            db::set_last_modified(pool, id, &mtime).await?;
        }
    }
    Ok(result)
}

#[tauri::command]
pub async fn check_for_update(
    pool: State<'_, SqlitePool>,
    id: String,
) -> Result<RepoUpdate, AppError> {
    check_for_update_inner(&pool, &id).await
}

pub async fn open_file_manager_inner(
    pool: &SqlitePool,
    id: &str,
    reveal: impl Fn(&Path) -> Result<(), AppError>,
) -> Result<(), AppError> {
    let (_repo, dir) = require_repo_dir(pool, id).await?;
    reveal(&dir)
}

#[tauri::command]
pub async fn open_file_manager(
    app: tauri::AppHandle,
    pool: State<'_, SqlitePool>,
    id: String,
) -> Result<(), AppError> {
    open_file_manager_inner(&pool, &id, |p| {
        app.opener()
            .reveal_item_in_dir(p)
            .map_err(|e| AppError::new("IO", e.to_string()))
    })
    .await
}

pub async fn list_editors_inner(
    pool: &SqlitePool,
    catalog: Vec<EditorInfo>,
    fs: &impl editors::ProbeFs,
) -> Result<Vec<EditorInfo>, AppError> {
    let custom = db::load_custom_editors(pool).await?;
    Ok(editors::merge_for_menu(catalog, &custom, fs))
}

#[tauri::command]
pub async fn list_editors(pool: State<'_, SqlitePool>) -> Result<Vec<EditorInfo>, AppError> {
    list_editors_inner(&pool, editors::detect_installed(), &RealFs).await
}

pub async fn list_custom_editors_inner(
    pool: &SqlitePool,
    fs: &impl editors::ProbeFs,
) -> Result<Vec<CustomEditorView>, AppError> {
    let custom = db::load_custom_editors(pool).await?;
    Ok(editors::custom_views(&custom, fs))
}

#[tauri::command]
pub async fn list_custom_editors(
    pool: State<'_, SqlitePool>,
) -> Result<Vec<CustomEditorView>, AppError> {
    list_custom_editors_inner(&pool, &RealFs).await
}

pub async fn add_custom_editor_inner(
    pool: &SqlitePool,
    path: &str,
    name: Option<&str>,
    fs: &impl editors::ProbeFs,
) -> Result<CustomEditorView, AppError> {
    let existing = db::load_custom_editors(pool).await?;
    let next = editors::add_custom(&existing, Path::new(path), name, fs)?;
    db::save_custom_editors(pool, &next).await?;
    editors::invalidate_detect_cache();
    let added = next.last().expect("added");
    Ok(editors::custom_views(&[added.clone()], fs)
        .into_iter()
        .next()
        .expect("view"))
}

#[tauri::command]
pub async fn add_custom_editor(
    pool: State<'_, SqlitePool>,
    path: String,
    name: Option<String>,
) -> Result<CustomEditorView, AppError> {
    add_custom_editor_inner(&pool, &path, name.as_deref(), &RealFs).await
}

pub async fn remove_custom_editor_inner(pool: &SqlitePool, id: &str) -> Result<(), AppError> {
    let existing = db::load_custom_editors(pool).await?;
    let next = editors::remove_custom(&existing, id)?;
    db::save_custom_editors(pool, &next).await?;
    editors::invalidate_detect_cache();
    Ok(())
}

#[tauri::command]
pub async fn remove_custom_editor(pool: State<'_, SqlitePool>, id: String) -> Result<(), AppError> {
    remove_custom_editor_inner(&pool, &id).await
}

pub async fn open_editor_inner(
    pool: &SqlitePool,
    id: &str,
    editor_id: &str,
    catalog: Vec<EditorInfo>,
    fs: &impl editors::ProbeFs,
    spawn: impl Fn(&Path, &Path) -> Result<(), AppError>,
) -> Result<(), AppError> {
    let (_repo, dir) = require_repo_dir(pool, id).await?;
    let custom = db::load_custom_editors(pool).await?;
    let menu = editors::merge_for_menu(catalog, &custom, fs);
    let program = editors::resolve_launch_path(editor_id, &menu, &custom, fs)?;
    spawn(&program, &dir)
}

#[tauri::command]
pub async fn open_editor(
    pool: State<'_, SqlitePool>,
    id: String,
    editor_id: String,
) -> Result<(), AppError> {
    open_editor_inner(
        &pool,
        &id,
        &editor_id,
        editors::detect_installed(),
        &RealFs,
        editors::spawn_editor,
    )
    .await
}

pub async fn open_remote_inner(
    pool: &SqlitePool,
    id: &str,
    open_url: impl Fn(&str) -> Result<(), AppError>,
) -> Result<(), AppError> {
    let repo = db::get_repository(pool, id).await?;
    if repo.remote_url.trim().is_empty() {
        return Err(AppError::new("NO_REMOTE", "Repository has no remote URL"));
    }
    open_url(&repo.remote_url)
}

#[tauri::command]
pub async fn open_remote(
    app: tauri::AppHandle,
    pool: State<'_, SqlitePool>,
    id: String,
) -> Result<(), AppError> {
    open_remote_inner(&pool, &id, |url| {
        app.opener()
            .open_url(url, None::<&str>)
            .map_err(|e| AppError::new("IO", e.to_string()))
    })
    .await
}

#[tauri::command]
pub async fn open_terminal(pool: State<'_, SqlitePool>, id: String) -> Result<(), AppError> {
    #[cfg(not(windows))]
    {
        let _ = pool;
        let _ = id;
        return Err(AppError::new(
            "UNSUPPORTED",
            "Opening a terminal is only implemented on Windows",
        ));
    }
    #[cfg(windows)]
    {
        open_terminal_inner(
            &pool,
            &id,
            terminal::program_on_path,
            terminal::spawn_detached,
        )
        .await
    }
}

#[tauri::command]
pub async fn record_opened(
    pool: State<'_, SqlitePool>,
    id: String,
) -> Result<Repository, AppError> {
    db::record_opened(&pool, &id).await
}

#[tauri::command]
pub async fn set_bookmarked(
    pool: State<'_, SqlitePool>,
    id: String,
    bookmarked: bool,
) -> Result<Repository, AppError> {
    db::set_bookmarked(&pool, &id, bookmarked).await
}

fn repo_folder_name(repo: &Repository) -> String {
    Path::new(&repo.local_path)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| paths::is_safe_clone_name(n))
        .map(str::to_string)
        .unwrap_or_else(|| repo.name.clone())
}

pub async fn move_repository_inner(
    pool: &SqlitePool,
    id: &str,
    category_id: Option<&str>,
) -> Result<Repository, AppError> {
    let repo = db::get_repository(pool, id).await?;
    if let Some(cid) = category_id {
        db::get_category(pool, cid).await?;
    }
    if repo.category_id.as_deref() == category_id {
        return Ok(repo);
    }
    let settings = db::load_settings(pool).await?;
    let workspace = settings.workspace_root.ok_or_else(|| {
        AppError::new(
            "NO_WORKSPACE",
            "Choose a workspace folder in settings before moving",
        )
    })?;
    let folder_name = repo_folder_name(&repo);
    let dest = paths::workspace_dest(pool, &workspace, category_id, &folder_name).await?;
    let src = PathBuf::from(&repo.local_path);
    if dest.exists() && !paths::paths_equal(&src, &dest) {
        return Err(AppError::new(
            "exists",
            format!("Destination already exists: {}", dest.display()),
        ));
    }
    let moved = paths::rename_repo_dir(&src, &dest)?;
    let path_exists = dest.is_dir();
    match db::update_repository_location(
        pool,
        id,
        category_id,
        &dest.to_string_lossy(),
        path_exists,
    )
    .await
    {
        Ok(updated) => Ok(updated),
        Err(db_err) => {
            if moved {
                if let Err(rb) = paths::rename_repo_dir(&dest, &src) {
                    return Err(AppError::new(
                        "IO",
                        format!(
                            "Folder moved but database update failed ({db_err}); restore also failed: {rb}"
                        ),
                    ));
                }
            }
            Err(db_err)
        }
    }
}

pub async fn move_repository_locked(
    pool: &SqlitePool,
    lock: &MoveLock,
    id: &str,
    category_id: Option<&str>,
) -> Result<Repository, AppError> {
    let _guard = lock.lock().await;
    move_repository_inner(pool, id, category_id).await
}

#[tauri::command]
pub async fn move_repository(
    pool: State<'_, SqlitePool>,
    move_lock: State<'_, MoveLock>,
    id: String,
    category_id: Option<String>,
) -> Result<Repository, AppError> {
    move_repository_locked(&pool, &move_lock, &id, category_id.as_deref()).await
}

#[tauri::command]
pub async fn remove_from_library(
    pool: State<'_, SqlitePool>,
    move_lock: State<'_, MoveLock>,
    ids: Vec<String>,
) -> Result<Vec<String>, AppError> {
    crate::trash_ops::remove_from_library_locked(&pool, &move_lock, &ids).await
}

#[tauri::command]
pub async fn delete_from_disk(
    pool: State<'_, SqlitePool>,
    move_lock: State<'_, MoveLock>,
    ids: Vec<String>,
) -> Result<Vec<String>, AppError> {
    crate::trash_ops::delete_from_disk_locked(
        &pool,
        &move_lock,
        &ids,
        &crate::trash_ops::SystemTrash,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn resolve_workspace_dir_rejects_missing() {
        let err =
            resolve_workspace_dir("C:\\this-path-should-not-exist-repoorganizer").unwrap_err();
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

    #[tokio::test]
    async fn resolve_clone_plan_rejects_dot_and_dotdot_repo_names() {
        let pool = db::init_in_memory().await;
        let dir = unique_temp_dir("repoorganizer-clone-dot");
        db::set_workspace(&pool, dir.to_str().unwrap())
            .await
            .unwrap();
        for input in ["octocat/.", "octocat/.."] {
            let err = resolve_clone_plan(&pool, input, None).await.unwrap_err();
            assert_eq!(err.code, "INVALID_REPO", "{input}");
        }
        assert!(
            !dir.join("Uncategorized").exists(),
            "must not create or recycle a workspace parent"
        );
    }

    #[test]
    fn clone_failed_with_recycle_keeps_clone_failed_code() {
        let err = clone_failed_with_recycle("git died", Some("access denied".into()));
        assert_eq!(err.code, "clone_failed");
        assert!(err.message.contains("git died"));
        assert!(err.message.contains("access denied"));
    }

    #[test]
    fn recycle_created_dest_refuses_workspace_parent() {
        let dir = unique_temp_dir("repoorganizer-no-recycle-parent");
        let err = recycle_created_dest(&dir, &dir, "git died");
        assert_eq!(err.code, "clone_failed");
        assert!(err.message.contains("refusing"));
        assert!(dir.is_dir());
    }

    #[test]
    fn cancel_during_pending_is_honored_before_spawn() {
        let slot = new_clone_slot();
        reserve_clone(&slot).unwrap();
        request_cancel(&slot).unwrap();
        let dest = unique_temp_dir("repoorganizer-cancel-pending");
        let err = spawn_into_slot(
            &slot,
            "https://github.com/octocat/Hello-World.git",
            &dest.join("Hello-World"),
        )
        .unwrap_err();
        assert_eq!(err.code, "clone_failed");
        assert!(err.message.contains("canceled"));
        assert!(matches!(*slot.lock().unwrap(), CloneJob::Idle));
    }

    #[test]
    fn reserve_clone_rejects_second_job() {
        let slot = new_clone_slot();
        reserve_clone(&slot).unwrap();
        let err = reserve_clone(&slot).unwrap_err();
        assert_eq!(err.code, "BUSY");
    }

    #[test]
    fn read_readme_file_returns_none_if_dir_missing() {
        let dir = unique_temp_dir("repoorganizer-readme-missing-dir");
        let gone = dir.join("no-such-repo");
        assert!(read_readme_file(&gone).is_none());
    }

    #[test]
    fn read_readme_file_reads_readme_md() {
        let dir = unique_temp_dir("repoorganizer-readme-ok");
        std::fs::write(dir.join("README.md"), "# Hello\n").unwrap();
        assert_eq!(read_readme_file(&dir).as_deref(), Some("# Hello\n"));
    }

    #[test]
    fn read_readme_file_returns_none_if_no_readme() {
        let dir = unique_temp_dir("repoorganizer-readme-empty");
        assert!(read_readme_file(&dir).is_none());
    }

    #[tokio::test]
    async fn read_readme_marks_path_missing() {
        let pool = db::init_in_memory().await;
        let repo = db::insert_repository(
            &pool,
            None,
            "Gone",
            "o",
            "https://github.com/o/Gone.git",
            "C:\\this-repoorganizer-path-should-not-exist\\Gone",
            None,
        )
        .await
        .unwrap();
        assert!(repo.path_exists);
        let text = read_readme_inner(&pool, &repo.id).await.unwrap();
        assert!(text.is_none());
        let again = db::get_repository(&pool, &repo.id).await.unwrap();
        assert!(!again.path_exists);
    }

    #[tokio::test]
    async fn read_readme_inner_returns_file() {
        let pool = db::init_in_memory().await;
        let dir = unique_temp_dir("repoorganizer-readme-cmd");
        std::fs::write(dir.join("README.md"), "preview").unwrap();
        let repo = db::insert_repository(
            &pool,
            None,
            "HasReadme",
            "o",
            "https://github.com/o/HasReadme.git",
            dir.to_str().unwrap(),
            None,
        )
        .await
        .unwrap();
        let text = read_readme_inner(&pool, &repo.id).await.unwrap();
        assert_eq!(text.as_deref(), Some("preview"));
        let again = db::get_repository(&pool, &repo.id).await.unwrap();
        assert!(again.path_exists);
    }

    #[tokio::test]
    async fn read_readme_restores_path_exists_when_dir_returns() {
        let pool = db::init_in_memory().await;
        let dir = unique_temp_dir("repoorganizer-readme-restore");
        std::fs::write(dir.join("README.md"), "back").unwrap();
        let repo = db::insert_repository(
            &pool,
            None,
            "Restored",
            "o",
            "https://github.com/o/Restored.git",
            dir.to_str().unwrap(),
            None,
        )
        .await
        .unwrap();
        db::set_path_exists(&pool, &repo.id, false).await.unwrap();
        let text = read_readme_inner(&pool, &repo.id).await.unwrap();
        assert_eq!(text.as_deref(), Some("back"));
        let again = db::get_repository(&pool, &repo.id).await.unwrap();
        assert!(again.path_exists);
    }

    #[tokio::test]
    async fn git_status_inner_unknown_without_git_dir() {
        let pool = db::init_in_memory().await;
        let dir = unique_temp_dir("repoorganizer-git-status-unknown");
        let repo = db::insert_repository(
            &pool,
            None,
            "Local",
            "o",
            "https://github.com/o/Local.git",
            dir.to_str().unwrap(),
            None,
        )
        .await
        .unwrap();
        let st = git_status_inner(&pool, &repo.id).await.unwrap();
        assert_eq!(st, GitStatus::Unknown);
    }

    #[tokio::test]
    async fn check_for_update_inner_missing_path() {
        let pool = db::init_in_memory().await;
        let repo = db::insert_repository(
            &pool,
            None,
            "Gone",
            "o",
            "https://github.com/o/Gone.git",
            "C:\\this-repoorganizer-path-should-not-exist\\GoneUpdate",
            None,
        )
        .await
        .unwrap();
        let err = check_for_update_inner(&pool, &repo.id).await.unwrap_err();
        assert_eq!(err.code, "missing_path");
    }

    #[tokio::test]
    async fn check_for_update_inner_not_a_repo() {
        let pool = db::init_in_memory().await;
        let dir = unique_temp_dir("repoorganizer-update-not-git");
        let repo = db::insert_repository(
            &pool,
            None,
            "Local",
            "o",
            "https://github.com/o/Local.git",
            dir.to_str().unwrap(),
            None,
        )
        .await
        .unwrap();
        let err = check_for_update_inner(&pool, &repo.id).await.unwrap_err();
        assert_eq!(err.code, "not_a_repo");
    }

    #[tokio::test]
    async fn refresh_path_existence_marks_missing_and_restores() {
        let pool = db::init_in_memory().await;
        let dir = unique_temp_dir("repoorganizer-refresh-path");
        let present = db::insert_repository(
            &pool,
            None,
            "Present",
            "o",
            "https://github.com/o/Present.git",
            dir.to_str().unwrap(),
            None,
        )
        .await
        .unwrap();
        let missing = db::insert_repository(
            &pool,
            None,
            "Missing",
            "o",
            "https://github.com/o/Missing.git",
            "C:\\this-repoorganizer-path-should-not-exist\\Missing",
            None,
        )
        .await
        .unwrap();
        assert!(present.path_exists);
        assert!(missing.path_exists);
        db::set_path_exists(&pool, &present.id, false)
            .await
            .unwrap();

        let list = refresh_path_existence_inner(&pool).await.unwrap();
        let present_again = list.iter().find(|r| r.id == present.id).unwrap();
        let missing_again = list.iter().find(|r| r.id == missing.id).unwrap();
        assert!(present_again.path_exists);
        assert!(!missing_again.path_exists);
    }

    #[tokio::test]
    async fn refresh_path_existence_empty_library() {
        let pool = db::init_in_memory().await;
        let list = refresh_path_existence_inner(&pool).await.unwrap();
        assert!(list.is_empty());
    }

    #[tokio::test]
    async fn open_file_manager_inner_missing_path() {
        let pool = db::init_in_memory().await;
        let repo = db::insert_repository(
            &pool,
            None,
            "Gone",
            "o",
            "https://github.com/o/Gone.git",
            "C:\\this-repoorganizer-path-should-not-exist\\Gone",
            None,
        )
        .await
        .unwrap();
        let revealed = std::sync::Mutex::new(false);
        let err = open_file_manager_inner(&pool, &repo.id, |_| {
            *revealed.lock().unwrap() = true;
            Ok(())
        })
        .await
        .unwrap_err();
        assert_eq!(err.code, "missing_path");
        assert!(!*revealed.lock().unwrap());
    }

    #[tokio::test]
    async fn open_file_manager_inner_reveals() {
        let pool = db::init_in_memory().await;
        let dir = unique_temp_dir("repoorganizer-open-fm");
        let repo = db::insert_repository(
            &pool,
            None,
            "Local",
            "o",
            "https://github.com/o/Local.git",
            dir.to_str().unwrap(),
            None,
        )
        .await
        .unwrap();
        let revealed = std::sync::Mutex::new(None);
        open_file_manager_inner(&pool, &repo.id, |p| {
            *revealed.lock().unwrap() = Some(p.to_path_buf());
            Ok(())
        })
        .await
        .unwrap();
        assert_eq!(revealed.lock().unwrap().as_deref(), Some(dir.as_path()));
    }

    #[tokio::test]
    async fn open_editor_inner_missing_editor() {
        let pool = db::init_in_memory().await;
        let dir = unique_temp_dir("repoorganizer-open-editor-miss");
        let repo = db::insert_repository(
            &pool,
            None,
            "Local",
            "o",
            "https://github.com/o/Local.git",
            dir.to_str().unwrap(),
            None,
        )
        .await
        .unwrap();
        let spawned = std::sync::Mutex::new(false);
        let err = open_editor_inner(
            &pool,
            &repo.id,
            "catalog:vscode",
            vec![],
            &editors::RealFs,
            |_, _| {
                *spawned.lock().unwrap() = true;
                Ok(())
            },
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, "editor_missing");
        assert!(!*spawned.lock().unwrap());
    }

    #[tokio::test]
    async fn open_editor_inner_spawns_selected_editor() {
        let pool = db::init_in_memory().await;
        let dir = unique_temp_dir("repoorganizer-open-editor-ok");
        let exe_dir = unique_temp_dir("repoorganizer-fake-code");
        let exe = exe_dir.join("Code.exe");
        std::fs::write(&exe, b"fake").unwrap();
        let repo = db::insert_repository(
            &pool,
            None,
            "Local",
            "o",
            "https://github.com/o/Local.git",
            dir.to_str().unwrap(),
            None,
        )
        .await
        .unwrap();
        let catalog = vec![EditorInfo {
            id: "catalog:vscode".into(),
            name: "Visual Studio Code".into(),
            path: exe.to_string_lossy().into_owned(),
            source: editors::EditorSource::Catalog,
        }];
        let spawned = std::sync::Mutex::new(None);
        open_editor_inner(
            &pool,
            &repo.id,
            "catalog:vscode",
            catalog,
            &editors::RealFs,
            |program, path| {
                *spawned.lock().unwrap() = Some((program.to_path_buf(), path.to_path_buf()));
                Ok(())
            },
        )
        .await
        .unwrap();
        let (program, path) = spawned.lock().unwrap().clone().expect("spawned");
        assert_eq!(program, exe);
        assert_eq!(path, dir);
    }

    #[tokio::test]
    async fn open_remote_inner_opens_url() {
        let pool = db::init_in_memory().await;
        let dir = unique_temp_dir("repoorganizer-open-remote");
        let repo = db::insert_repository(
            &pool,
            None,
            "Local",
            "o",
            "https://github.com/o/Local.git",
            dir.to_str().unwrap(),
            None,
        )
        .await
        .unwrap();
        let opened = std::sync::Mutex::new(None);
        open_remote_inner(&pool, &repo.id, |url| {
            *opened.lock().unwrap() = Some(url.to_string());
            Ok(())
        })
        .await
        .unwrap();
        assert_eq!(
            opened.lock().unwrap().as_deref(),
            Some("https://github.com/o/Local.git")
        );
    }

    #[tokio::test]
    async fn open_terminal_inner_missing_path() {
        let pool = db::init_in_memory().await;
        let repo = db::insert_repository(
            &pool,
            None,
            "Gone",
            "o",
            "https://github.com/o/Gone.git",
            "C:\\this-repoorganizer-path-should-not-exist\\Gone",
            None,
        )
        .await
        .unwrap();
        let spawned = std::sync::Mutex::new(false);
        let err = open_terminal_inner(
            &pool,
            &repo.id,
            |_| true,
            |_| {
                *spawned.lock().unwrap() = true;
                Ok(())
            },
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, "missing_path");
        assert!(!*spawned.lock().unwrap());
        let again = db::get_repository(&pool, &repo.id).await.unwrap();
        assert!(!again.path_exists);
        assert!(again.last_opened.is_none());
    }

    #[tokio::test]
    async fn open_terminal_inner_spawns_and_records() {
        let pool = db::init_in_memory().await;
        let dir = unique_temp_dir("repoorganizer-open-term");
        let repo = db::insert_repository(
            &pool,
            None,
            "Local",
            "o",
            "https://github.com/o/Local.git",
            dir.to_str().unwrap(),
            None,
        )
        .await
        .unwrap();
        let spawned = std::sync::Mutex::new(None);
        open_terminal_inner(
            &pool,
            &repo.id,
            |n| n.eq_ignore_ascii_case("wt"),
            |spec| {
                *spawned.lock().unwrap() = Some(spec.clone());
                Ok(())
            },
        )
        .await
        .unwrap();
        let spec = spawned.lock().unwrap().clone().expect("spawned");
        assert_eq!(spec.program, "wt.exe");
        assert_eq!(spec.args, vec!["-d", dir.to_str().unwrap()]);
        let again = db::get_repository(&pool, &repo.id).await.unwrap();
        assert!(again.last_opened.is_some());
    }

    #[tokio::test]
    async fn open_terminal_inner_does_not_record_if_spawn_fails() {
        let pool = db::init_in_memory().await;
        let dir = unique_temp_dir("repoorganizer-open-term-fail");
        let repo = db::insert_repository(
            &pool,
            None,
            "Local",
            "o",
            "https://github.com/o/Local.git",
            dir.to_str().unwrap(),
            None,
        )
        .await
        .unwrap();
        let err = open_terminal_inner(
            &pool,
            &repo.id,
            |_| false,
            |_| Err(AppError::new("IO", "spawn failed")),
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, "IO");
        let again = db::get_repository(&pool, &repo.id).await.unwrap();
        assert!(again.last_opened.is_none());
    }

    #[tokio::test]
    async fn move_repository_renames_folder_and_updates_row() {
        let pool = db::init_in_memory().await;
        let dir = unique_temp_dir("repoorganizer-move-ok");
        db::set_workspace(&pool, dir.to_str().unwrap())
            .await
            .unwrap();
        let cat = db::create_category(&pool, None, "Tools", None, None)
            .await
            .unwrap();
        let src = dir.join("Uncategorized").join("Hello-World");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("marker.txt"), "x").unwrap();
        let repo = db::insert_repository(
            &pool,
            None,
            "Hello-World",
            "o",
            "https://github.com/o/Hello-World.git",
            src.to_str().unwrap(),
            None,
        )
        .await
        .unwrap();
        let updated = move_repository_inner(&pool, &repo.id, Some(&cat.id))
            .await
            .unwrap();
        let dest = dir.join("Tools").join("Hello-World");
        assert_eq!(updated.category_id.as_deref(), Some(cat.id.as_str()));
        assert!(paths::paths_equal(Path::new(&updated.local_path), &dest));
        assert!(updated.path_exists);
        assert!(!src.exists());
        assert!(dest.join("marker.txt").is_file());
    }

    #[tokio::test]
    async fn move_repository_errors_if_dest_exists() {
        let pool = db::init_in_memory().await;
        let dir = unique_temp_dir("repoorganizer-move-exists");
        db::set_workspace(&pool, dir.to_str().unwrap())
            .await
            .unwrap();
        let cat = db::create_category(&pool, None, "Tools", None, None)
            .await
            .unwrap();
        let src = dir.join("Uncategorized").join("Hello-World");
        let dest = dir.join("Tools").join("Hello-World");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&dest).unwrap();
        let repo = db::insert_repository(
            &pool,
            None,
            "Hello-World",
            "o",
            "https://github.com/o/Hello-World.git",
            src.to_str().unwrap(),
            None,
        )
        .await
        .unwrap();
        let err = move_repository_inner(&pool, &repo.id, Some(&cat.id))
            .await
            .unwrap_err();
        assert_eq!(err.code, "exists");
        let still = db::get_repository(&pool, &repo.id).await.unwrap();
        assert!(still.category_id.is_none());
        assert!(paths::paths_equal(Path::new(&still.local_path), &src));
        assert!(src.is_dir());
        assert!(dest.is_dir());
    }

    #[tokio::test]
    async fn move_repository_missing_folder_updates_metadata_only() {
        let pool = db::init_in_memory().await;
        let dir = unique_temp_dir("repoorganizer-move-missing");
        db::set_workspace(&pool, dir.to_str().unwrap())
            .await
            .unwrap();
        let cat = db::create_category(&pool, None, "Tools", None, None)
            .await
            .unwrap();
        let src = dir.join("Uncategorized").join("Hello-World");
        let repo = db::insert_repository(
            &pool,
            None,
            "Hello-World",
            "o",
            "https://github.com/o/Hello-World.git",
            src.to_str().unwrap(),
            None,
        )
        .await
        .unwrap();
        let updated = move_repository_inner(&pool, &repo.id, Some(&cat.id))
            .await
            .unwrap();
        let dest = dir.join("Tools").join("Hello-World");
        assert_eq!(updated.category_id.as_deref(), Some(cat.id.as_str()));
        assert!(paths::paths_equal(Path::new(&updated.local_path), &dest));
        assert!(!updated.path_exists);
        assert!(!dest.exists());
        assert!(!dir.join("Tools").exists());
    }

    #[tokio::test]
    async fn move_repository_same_category_is_noop() {
        let pool = db::init_in_memory().await;
        let dir = unique_temp_dir("repoorganizer-move-same");
        db::set_workspace(&pool, dir.to_str().unwrap())
            .await
            .unwrap();
        let src = dir.join("Uncategorized").join("Hello-World");
        std::fs::create_dir_all(&src).unwrap();
        let repo = db::insert_repository(
            &pool,
            None,
            "Hello-World",
            "o",
            "https://github.com/o/Hello-World.git",
            src.to_str().unwrap(),
            None,
        )
        .await
        .unwrap();
        let updated = move_repository_inner(&pool, &repo.id, None).await.unwrap();
        assert!(updated.category_id.is_none());
        assert!(paths::paths_equal(Path::new(&updated.local_path), &src));
        assert!(src.is_dir());
    }

    #[tokio::test]
    async fn move_repository_requires_workspace() {
        let pool = db::init_in_memory().await;
        let cat = db::create_category(&pool, None, "Tools", None, None)
            .await
            .unwrap();
        let repo = db::insert_repository(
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
        let err = move_repository_inner(&pool, &repo.id, Some(&cat.id))
            .await
            .unwrap_err();
        assert_eq!(err.code, "NO_WORKSPACE");
    }

    #[tokio::test]
    async fn move_repository_missing_category() {
        let pool = db::init_in_memory().await;
        let dir = unique_temp_dir("repoorganizer-move-nocate");
        db::set_workspace(&pool, dir.to_str().unwrap())
            .await
            .unwrap();
        let repo = db::insert_repository(
            &pool,
            None,
            "Hello-World",
            "o",
            "https://github.com/o/Hello-World.git",
            dir.join("Hello-World").to_str().unwrap(),
            None,
        )
        .await
        .unwrap();
        let err = move_repository_inner(&pool, &repo.id, Some("nope"))
            .await
            .unwrap_err();
        assert_eq!(err.code, "NOT_FOUND");
    }

    #[tokio::test]
    async fn move_repository_missing_repo() {
        let pool = db::init_in_memory().await;
        let err = move_repository_inner(&pool, "nope", None)
            .await
            .unwrap_err();
        assert_eq!(err.code, "NOT_FOUND");
    }

    #[tokio::test]
    async fn move_repository_serializes_overlapping_same_id() {
        let pool = db::init_in_memory().await;
        let lock = new_move_lock();
        let dir = unique_temp_dir("repoorganizer-move-overlap");
        db::set_workspace(&pool, dir.to_str().unwrap())
            .await
            .unwrap();
        let cat = db::create_category(&pool, None, "Tools", None, None)
            .await
            .unwrap();
        let src = dir.join("Uncategorized").join("Hello-World");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("marker.txt"), "x").unwrap();
        let repo = db::insert_repository(
            &pool,
            None,
            "Hello-World",
            "o",
            "https://github.com/o/Hello-World.git",
            src.to_str().unwrap(),
            None,
        )
        .await
        .unwrap();
        let (a, b) = tokio::join!(
            move_repository_locked(&pool, &lock, &repo.id, Some(&cat.id)),
            move_repository_locked(&pool, &lock, &repo.id, Some(&cat.id)),
        );
        assert!(a.is_ok(), "{a:?}");
        assert!(b.is_ok(), "{b:?}");
        let dest = dir.join("Tools").join("Hello-World");
        let updated = db::get_repository(&pool, &repo.id).await.unwrap();
        assert_eq!(updated.category_id.as_deref(), Some(cat.id.as_str()));
        assert!(paths::paths_equal(Path::new(&updated.local_path), &dest));
        assert!(updated.path_exists);
        assert!(!src.exists());
        assert!(dest.join("marker.txt").is_file());
    }
}
