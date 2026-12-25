use sqlx::SqlitePool;
use tauri::State;

use crate::db;
use crate::error::AppError;
use crate::models::{GitCheck, Settings};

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
}
