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

/// `{workspace}/{category_rel}/{repo_name}`.
#[allow(dead_code)]
pub async fn workspace_dest(
    pool: &SqlitePool,
    workspace: impl AsRef<Path>,
    category_id: Option<&str>,
    repo_name: &str,
) -> Result<PathBuf, AppError> {
    let rel = category_rel_path(pool, category_id).await?;
    Ok(workspace.as_ref().join(rel).join(repo_name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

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
}
