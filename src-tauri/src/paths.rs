use std::path::{Path, PathBuf};

use sqlx::SqlitePool;

use crate::error::AppError;

const MAX_SLUG_LEN: usize = 80;
const ILLEGAL: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

/// Windows-safe folder slug: illegal chars, trailing dots/spaces, whitespace → `-`, max 80.
pub fn sanitize_slug(name: &str) -> String {
    let mut out = String::new();
    let mut pending_dash = false;
    for c in name.chars() {
        if ILLEGAL.contains(&c) || c.is_control() {
            continue;
        }
        if c.is_whitespace() {
            pending_dash = !out.is_empty();
            continue;
        }
        if pending_dash {
            out.push('-');
            pending_dash = false;
        }
        out.push(c);
    }

    trim_win_trailing(&mut out);

    if out.chars().count() > MAX_SLUG_LEN {
        out = out.chars().take(MAX_SLUG_LEN).collect();
        trim_win_trailing(&mut out);
    }

    if is_reserved_device(&out) {
        out.insert(0, '_');
    }
    out
}

fn trim_win_trailing(s: &mut String) {
    while s.ends_with('.') || s.ends_with(' ') {
        s.pop();
    }
}

fn is_reserved_device(slug: &str) -> bool {
    let stem = slug.split('.').next().unwrap_or(slug);
    matches!(
        stem.to_ascii_uppercase().as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM0"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT0"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// Relative path under the workspace for a category. `None` → `Uncategorized`.
pub async fn category_rel_path(
    pool: &SqlitePool,
    category_id: Option<&str>,
) -> Result<PathBuf, AppError> {
    let Some(mut id) = category_id.map(str::to_string) else {
        return Ok(PathBuf::from("Uncategorized"));
    };

    let mut slugs = Vec::new();
    for _ in 0..8 {
        let row: Option<(Option<String>, String)> =
            sqlx::query_as("SELECT parent_id, slug FROM categories WHERE id = ?")
                .bind(&id)
                .fetch_optional(pool)
                .await?;
        let Some((parent_id, slug)) = row else {
            return Err(AppError::new(
                "NOT_FOUND",
                format!("Category not found: {id}"),
            ));
        };
        slugs.push(slug);
        match parent_id {
            Some(pid) => id = pid,
            None => {
                slugs.reverse();
                let mut p = PathBuf::new();
                for s in slugs {
                    p.push(s);
                }
                return Ok(p);
            }
        }
    }
    Err(AppError::new("depth", "Category hierarchy is too deep"))
}

/// Single path segment safe to join as a clone folder (not `.` / `..` / separators).
pub fn is_safe_clone_name(name: &str) -> bool {
    if name.is_empty() || name == "." || name == ".." {
        return false;
    }
    if name.contains(['/', '\\', '\0']) {
        return false;
    }
    let mut comps = Path::new(name).components();
    match (comps.next(), comps.next()) {
        (Some(std::path::Component::Normal(seg)), None) => {
            seg.as_encoded_bytes() == name.as_bytes()
        }
        _ => false,
    }
}

/// True when `child` is under `parent` by path prefix, with only normal components after `parent`.
pub fn is_strict_child(parent: &Path, child: &Path) -> bool {
    if paths_equal(parent, child) {
        return false;
    }
    let p = parent.to_string_lossy();
    let c = child.to_string_lossy();
    #[cfg(windows)]
    let (p, c) = (p.to_ascii_lowercase(), c.to_ascii_lowercase());
    #[cfg(not(windows))]
    let (p, c) = (p.into_owned(), c.into_owned());
    let rest = c
        .strip_prefix(&p)
        .and_then(|r| r.strip_prefix('\\').or_else(|| r.strip_prefix('/')));
    let Some(rest) = rest else {
        return false;
    };
    !rest.is_empty()
        && rest
            .split(['/', '\\'])
            .all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

pub fn paths_equal(a: &Path, b: &Path) -> bool {
    #[cfg(windows)]
    {
        a.to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy())
    }
    #[cfg(not(windows))]
    {
        a == b
    }
}

/// Rename `{workspace}/{old_rel}` → `{workspace}/{new_rel}` when the source exists.
/// Returns whether a rename happened. No-op if the source is missing.
/// Error `exists` if the destination already exists.
pub fn rename_category_dir(
    workspace: &Path,
    old_rel: &Path,
    new_rel: &Path,
) -> Result<bool, AppError> {
    let src = workspace.join(old_rel);
    let dest = workspace.join(new_rel);
    if paths_equal(&src, &dest) {
        return Ok(false);
    }
    if !src.exists() {
        return Ok(false);
    }
    if dest.exists() {
        return Err(AppError::new(
            "exists",
            format!("Destination already exists: {}", dest.display()),
        ));
    }
    std::fs::rename(&src, &dest)?;
    Ok(true)
}

/// Rename a repository folder `src` → `dest`. Returns whether a rename happened.
/// No-op if the source is missing. Error `exists` if the destination already exists.
/// Recycle Bin is not used.
pub fn rename_repo_dir(src: &Path, dest: &Path) -> Result<bool, AppError> {
    if paths_equal(src, dest) {
        return Ok(false);
    }
    if !src.exists() {
        return Ok(false);
    }
    if dest.exists() {
        return Err(AppError::new(
            "exists",
            format!("Destination already exists: {}", dest.display()),
        ));
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::rename(src, dest)?;
    Ok(true)
}

/// `{workspace}/{category_rel}/{repo_name}`.
pub async fn workspace_dest(
    pool: &SqlitePool,
    workspace: impl AsRef<Path>,
    category_id: Option<&str>,
    repo_name: &str,
) -> Result<PathBuf, AppError> {
    if !is_safe_clone_name(repo_name) {
        return Err(AppError::new(
            "INVALID_REPO",
            format!("Repository name is not a valid clone folder: {repo_name}"),
        ));
    }
    let workspace = workspace.as_ref();
    let rel = category_rel_path(pool, category_id).await?;
    let dest = workspace.join(rel).join(repo_name);
    if !is_strict_child(workspace, &dest) {
        return Err(AppError::new(
            "INVALID_REPO",
            format!(
                "Clone destination is outside the workspace: {}",
                dest.display()
            ),
        ));
    }
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    #[test]
    fn is_safe_clone_name_rejects_dot_dotdot_and_separators() {
        assert!(is_safe_clone_name("Hello-World"));
        assert!(is_safe_clone_name("Hello.World"));
        assert!(!is_safe_clone_name("."));
        assert!(!is_safe_clone_name(".."));
        assert!(!is_safe_clone_name("foo/bar"));
        assert!(!is_safe_clone_name("foo\\bar"));
        assert!(!is_safe_clone_name(""));
    }

    #[test]
    fn is_strict_child_rejects_workspace_and_parent_traversal() {
        let ws = Path::new("C:\\ws");
        assert!(is_strict_child(
            ws,
            &PathBuf::from("C:\\ws")
                .join("Uncategorized")
                .join("Hello-World")
        ));
        assert!(!is_strict_child(ws, ws));
        assert!(!is_strict_child(ws, Path::new("C:\\ws\\..")));
        assert!(!is_strict_child(ws, Path::new("C:\\ws\\Uncategorized\\..")));
        assert!(!is_strict_child(ws, Path::new("C:\\other\\Hello-World")));
    }

    #[test]
    fn sanitize_slug_game_development() {
        assert_eq!(sanitize_slug("Game Development"), "Game-Development");
    }

    #[test]
    fn sanitize_slug_reserved_con() {
        assert_eq!(sanitize_slug("CON"), "_CON");
    }

    #[test]
    fn sanitize_slug_trailing_dot() {
        assert_eq!(sanitize_slug("foo."), "foo");
    }

    #[tokio::test]
    async fn category_rel_path_null_is_uncategorized() {
        let pool = db::init_in_memory().await;
        let p = category_rel_path(&pool, None).await.unwrap();
        assert_eq!(p, PathBuf::from("Uncategorized"));
    }

    #[tokio::test]
    async fn category_rel_path_walks_parents() {
        let pool = db::init_in_memory().await;
        sqlx::query(
            "INSERT INTO categories (id, parent_id, name, slug, sort_order) VALUES (?, NULL, ?, ?, 0)",
        )
        .bind("p1")
        .bind("Game Development")
        .bind("Game-Development")
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO categories (id, parent_id, name, slug, sort_order) VALUES (?, ?, ?, ?, 0)",
        )
        .bind("c1")
        .bind("p1")
        .bind("Tools")
        .bind("Tools")
        .execute(&pool)
        .await
        .unwrap();
        let p = category_rel_path(&pool, Some("c1")).await.unwrap();
        assert_eq!(p, PathBuf::from("Game-Development").join("Tools"));
    }

    #[tokio::test]
    async fn workspace_dest_joins_uncategorized() {
        let pool = db::init_in_memory().await;
        let dest = workspace_dest(&pool, Path::new("C:\\ws"), None, "Hello-World")
            .await
            .unwrap();
        assert_eq!(
            dest,
            PathBuf::from("C:\\ws")
                .join("Uncategorized")
                .join("Hello-World")
        );
    }

    #[tokio::test]
    async fn workspace_dest_rejects_dot_and_dotdot_repo_names() {
        let pool = db::init_in_memory().await;
        for name in [".", "..", "foo/bar", "foo\\bar"] {
            let err = workspace_dest(&pool, Path::new("C:\\ws"), None, name)
                .await
                .unwrap_err();
            assert_eq!(err.code, "INVALID_REPO", "{name}");
        }
    }

    fn unique_temp_dir(prefix: &str) -> PathBuf {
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

    #[test]
    fn rename_repo_dir_moves_folder() {
        let dir = unique_temp_dir("repoorganizer-rename-repo");
        let src = dir.join("Uncategorized").join("Hello-World");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("marker.txt"), "x").unwrap();
        let dest = dir.join("Tools").join("Hello-World");
        assert!(rename_repo_dir(&src, &dest).unwrap());
        assert!(!src.exists());
        assert!(dest.join("marker.txt").is_file());
    }

    #[test]
    fn rename_repo_dir_errors_if_dest_exists() {
        let dir = unique_temp_dir("repoorganizer-rename-repo-exists");
        let src = dir.join("Uncategorized").join("Hello-World");
        let dest = dir.join("Tools").join("Hello-World");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&dest).unwrap();
        let err = rename_repo_dir(&src, &dest).unwrap_err();
        assert_eq!(err.code, "exists");
        assert!(src.is_dir());
        assert!(dest.is_dir());
    }

    #[test]
    fn rename_repo_dir_missing_src_is_noop() {
        let dir = unique_temp_dir("repoorganizer-rename-repo-missing");
        let src = dir.join("gone").join("Hello-World");
        let dest = dir.join("Tools").join("Hello-World");
        assert!(!rename_repo_dir(&src, &dest).unwrap());
        assert!(!dest.exists());
        assert!(!dir.join("Tools").exists());
    }
}
