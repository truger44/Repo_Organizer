use std::path::{Path, PathBuf};

use sqlx::SqlitePool;

use crate::db;
use crate::error::AppError;
use crate::paths;

pub trait TrashBackend: Send + Sync {
    fn delete(&self, path: &Path) -> Result<(), AppError>;
}

pub struct SystemTrash;

impl TrashBackend for SystemTrash {
    fn delete(&self, path: &Path) -> Result<(), AppError> {
        trash::delete(path).map_err(|e| AppError::new("TRASH", e.to_string()))
    }
}

pub async fn remove_from_library(
    pool: &SqlitePool,
    ids: &[String],
) -> Result<Vec<String>, AppError> {
    let mut succeeded = Vec::new();
    for id in ids {
        if db::delete_repository(pool, id).await? {
            succeeded.push(id.clone());
        }
    }
    Ok(succeeded)
}

pub async fn remove_from_library_locked(
    pool: &SqlitePool,
    lock: &tokio::sync::Mutex<()>,
    ids: &[String],
) -> Result<Vec<String>, AppError> {
    let _guard = lock.lock().await;
    remove_from_library(pool, ids).await
}

/// For each id: if the folder exists and is a strict child of the workspace,
/// Recycle Bin it, then delete the row. Missing workspace refuses the whole op.
/// Outside-workspace or trash failure aborts remaining ids and reports succeeded.
pub async fn delete_from_disk(
    pool: &SqlitePool,
    ids: &[String],
    backend: &dyn TrashBackend,
) -> Result<Vec<String>, AppError> {
    let settings = db::load_settings(pool).await?;
    let workspace = settings.workspace_root.ok_or_else(|| {
        AppError::new(
            "NO_WORKSPACE",
            "Choose a workspace folder in settings before deleting folders",
        )
    })?;
    let workspace = PathBuf::from(workspace);

    let mut succeeded = Vec::new();
    for id in ids {
        let repo = match db::get_repository(pool, id).await {
            Ok(r) => r,
            Err(e) if e.code == "NOT_FOUND" => continue,
            Err(e) => return Err(e.with_succeeded(succeeded)),
        };
        let path = PathBuf::from(&repo.local_path);
        if path.exists() {
            if !paths::is_strict_child(&workspace, &path) {
                return Err(AppError::new(
                    "OUTSIDE_WORKSPACE",
                    format!(
                        "Refusing to Recycle Bin path outside the workspace: {}",
                        path.display()
                    ),
                )
                .with_succeeded(succeeded));
            }
            if let Err(e) = backend.delete(&path) {
                return Err(e.with_succeeded(succeeded));
            }
        }
        match db::delete_repository(pool, id).await {
            Ok(true) => succeeded.push(id.clone()),
            Ok(false) => {}
            Err(e) => return Err(e.with_succeeded(succeeded)),
        }
    }
    Ok(succeeded)
}

pub async fn delete_from_disk_locked(
    pool: &SqlitePool,
    lock: &tokio::sync::Mutex<()>,
    ids: &[String],
    backend: &dyn TrashBackend,
) -> Result<Vec<String>, AppError> {
    let _guard = lock.lock().await;
    delete_from_disk(pool, ids, backend).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct FakeTrash {
        deleted: Mutex<Vec<PathBuf>>,
        fail_on: Option<PathBuf>,
    }

    impl FakeTrash {
        fn new() -> Self {
            Self {
                deleted: Mutex::new(Vec::new()),
                fail_on: None,
            }
        }

        fn fail_on(path: PathBuf) -> Self {
            Self {
                deleted: Mutex::new(Vec::new()),
                fail_on: Some(path),
            }
        }

        fn deleted_paths(&self) -> Vec<PathBuf> {
            self.deleted.lock().unwrap().clone()
        }
    }

    impl TrashBackend for FakeTrash {
        fn delete(&self, path: &Path) -> Result<(), AppError> {
            if self.fail_on.as_ref().is_some_and(|p| p == path) {
                return Err(AppError::new("TRASH", "fake Recycle Bin failure"));
            }
            self.deleted.lock().unwrap().push(path.to_path_buf());
            Ok(())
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

    async fn pool_with_workspace() -> (sqlx::SqlitePool, PathBuf) {
        let pool = db::init_in_memory().await;
        let ws = unique_temp_dir("repoorganizer-trash-ws");
        db::set_workspace(&pool, ws.to_str().unwrap())
            .await
            .unwrap();
        (pool, ws)
    }

    fn child_repo(ws: &Path, name: &str) -> PathBuf {
        ws.join("Uncategorized").join(name)
    }

    async fn insert_at(
        pool: &sqlx::SqlitePool,
        name: &str,
        path: &Path,
    ) -> crate::models::Repository {
        db::insert_repository(
            pool,
            None,
            name,
            "o",
            &format!("https://github.com/o/{name}.git"),
            path.to_str().unwrap(),
            None,
        )
        .await
        .unwrap()
    }

    fn system_trash_is_backend() {
        fn assert_backend<T: TrashBackend>(_: &T) {}
        assert_backend(&SystemTrash);
    }

    #[test]
    fn production_backend_is_system_trash() {
        system_trash_is_backend();
    }

    #[tokio::test]
    async fn remove_from_library_deletes_rows_only() {
        let pool = db::init_in_memory().await;
        let dir = unique_temp_dir("repoorganizer-lib-del");
        let marker = dir.join("keep.txt");
        std::fs::write(&marker, "x").unwrap();
        let a = db::insert_repository(
            &pool,
            None,
            "A",
            "o",
            "https://github.com/o/A.git",
            dir.to_str().unwrap(),
            None,
        )
        .await
        .unwrap();
        let b = db::insert_repository(
            &pool,
            None,
            "B",
            "o",
            "https://github.com/o/B.git",
            "C:\\this-repoorganizer-path-should-not-exist\\B",
            None,
        )
        .await
        .unwrap();
        let succeeded = remove_from_library(&pool, &[a.id.clone(), b.id.clone()])
            .await
            .unwrap();
        assert_eq!(succeeded, vec![a.id.clone(), b.id.clone()]);
        assert_eq!(
            db::get_repository(&pool, &a.id).await.unwrap_err().code,
            "NOT_FOUND"
        );
        assert!(marker.is_file());
        assert!(dir.is_dir());
    }

    #[tokio::test]
    async fn delete_from_disk_calls_backend_then_deletes_row() {
        let (pool, ws) = pool_with_workspace().await;
        let dir = child_repo(&ws, "KeepOnDisk");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("marker.txt"), "x").unwrap();
        let repo = insert_at(&pool, "KeepOnDisk", &dir).await;
        let fake = FakeTrash::new();
        let succeeded = delete_from_disk(&pool, &[repo.id.clone()], &fake)
            .await
            .unwrap();
        assert_eq!(succeeded, vec![repo.id.clone()]);
        assert_eq!(fake.deleted_paths(), vec![dir.clone()]);
        assert!(dir.join("marker.txt").is_file(), "fake must not unlink");
        assert_eq!(
            db::get_repository(&pool, &repo.id).await.unwrap_err().code,
            "NOT_FOUND"
        );
    }

    #[tokio::test]
    async fn delete_from_disk_skips_trash_when_path_missing() {
        let (pool, ws) = pool_with_workspace().await;
        let gone = child_repo(&ws, "Gone");
        let repo = insert_at(&pool, "Gone", &gone).await;
        let fake = FakeTrash::new();
        let succeeded = delete_from_disk(&pool, &[repo.id.clone()], &fake)
            .await
            .unwrap();
        assert_eq!(succeeded, vec![repo.id.clone()]);
        assert!(fake.deleted_paths().is_empty());
        assert_eq!(
            db::get_repository(&pool, &repo.id).await.unwrap_err().code,
            "NOT_FOUND"
        );
    }

    #[tokio::test]
    async fn delete_from_disk_requires_workspace() {
        let pool = db::init_in_memory().await;
        let dir = unique_temp_dir("repoorganizer-trash-nows");
        std::fs::write(dir.join("marker.txt"), "x").unwrap();
        let repo = insert_at(&pool, "NoWs", &dir).await;
        let fake = FakeTrash::new();
        let err = delete_from_disk(&pool, &[repo.id.clone()], &fake)
            .await
            .unwrap_err();
        assert_eq!(err.code, "NO_WORKSPACE");
        assert!(fake.deleted_paths().is_empty());
        assert!(db::get_repository(&pool, &repo.id).await.is_ok());
        assert!(dir.join("marker.txt").is_file());
    }

    #[tokio::test]
    async fn delete_from_disk_refuses_path_outside_workspace() {
        let (pool, ws) = pool_with_workspace().await;
        let inside = child_repo(&ws, "Inside");
        std::fs::create_dir_all(&inside).unwrap();
        std::fs::write(inside.join("ok.txt"), "ok").unwrap();
        let outside = unique_temp_dir("repoorganizer-trash-outside");
        std::fs::write(outside.join("secret.txt"), "no").unwrap();
        let a = insert_at(&pool, "Inside", &inside).await;
        let b = insert_at(&pool, "Outside", &outside).await;
        let c_dir = child_repo(&ws, "Later");
        std::fs::create_dir_all(&c_dir).unwrap();
        let c = insert_at(&pool, "Later", &c_dir).await;
        let fake = FakeTrash::new();
        let err = delete_from_disk(
            &pool,
            &[a.id.clone(), b.id.clone(), c.id.clone()],
            &fake,
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, "OUTSIDE_WORKSPACE");
        assert_eq!(err.succeeded, vec![a.id.clone()]);
        assert_eq!(fake.deleted_paths(), vec![inside.clone()]);
        assert_eq!(
            db::get_repository(&pool, &a.id).await.unwrap_err().code,
            "NOT_FOUND"
        );
        assert!(db::get_repository(&pool, &b.id).await.is_ok());
        assert!(db::get_repository(&pool, &c.id).await.is_ok());
        assert!(outside.join("secret.txt").is_file());
        assert!(c_dir.is_dir());
    }

    #[tokio::test]
    async fn delete_from_disk_refuses_workspace_root() {
        let (pool, ws) = pool_with_workspace().await;
        std::fs::write(ws.join("root.txt"), "x").unwrap();
        let repo = insert_at(&pool, "Root", &ws).await;
        let fake = FakeTrash::new();
        let err = delete_from_disk(&pool, &[repo.id.clone()], &fake)
            .await
            .unwrap_err();
        assert_eq!(err.code, "OUTSIDE_WORKSPACE");
        assert!(err.succeeded.is_empty());
        assert!(fake.deleted_paths().is_empty());
        assert!(db::get_repository(&pool, &repo.id).await.is_ok());
        assert!(ws.join("root.txt").is_file());
    }

    #[tokio::test]
    async fn delete_from_disk_aborts_on_trash_failure() {
        let (pool, ws) = pool_with_workspace().await;
        let a_dir = child_repo(&ws, "A");
        let b_dir = child_repo(&ws, "B");
        let c_dir = child_repo(&ws, "C");
        std::fs::create_dir_all(&a_dir).unwrap();
        std::fs::create_dir_all(&b_dir).unwrap();
        std::fs::create_dir_all(&c_dir).unwrap();
        std::fs::write(a_dir.join("a.txt"), "a").unwrap();
        std::fs::write(b_dir.join("b.txt"), "b").unwrap();
        std::fs::write(c_dir.join("c.txt"), "c").unwrap();
        let a = insert_at(&pool, "A", &a_dir).await;
        let b = insert_at(&pool, "B", &b_dir).await;
        let c = insert_at(&pool, "C", &c_dir).await;
        let fake = FakeTrash::fail_on(b_dir.clone());
        let err = delete_from_disk(
            &pool,
            &[a.id.clone(), b.id.clone(), c.id.clone()],
            &fake,
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, "TRASH");
        assert_eq!(err.succeeded, vec![a.id.clone()]);
        assert_eq!(fake.deleted_paths(), vec![a_dir.clone()]);
        assert_eq!(
            db::get_repository(&pool, &a.id).await.unwrap_err().code,
            "NOT_FOUND"
        );
        assert!(db::get_repository(&pool, &b.id).await.is_ok());
        assert!(db::get_repository(&pool, &c.id).await.is_ok());
        assert!(a_dir.join("a.txt").is_file());
        assert!(b_dir.join("b.txt").is_file());
        assert!(c_dir.join("c.txt").is_file());
    }

    #[tokio::test]
    async fn delete_from_disk_serializes_overlapping_same_id() {
        let (pool, ws) = pool_with_workspace().await;
        let dir = child_repo(&ws, "Hello-World");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("marker.txt"), "x").unwrap();
        let repo = insert_at(&pool, "Hello-World", &dir).await;
        let lock = tokio::sync::Mutex::new(());
        let fake = FakeTrash::new();
        let ids = [repo.id.clone()];
        let (a, b) = tokio::join!(
            delete_from_disk_locked(&pool, &lock, &ids, &fake),
            delete_from_disk_locked(&pool, &lock, &ids, &fake),
        );
        assert!(a.is_ok(), "{a:?}");
        assert!(b.is_ok(), "{b:?}");
        assert_eq!(fake.deleted_paths(), vec![dir.clone()]);
        assert_eq!(
            db::get_repository(&pool, &repo.id).await.unwrap_err().code,
            "NOT_FOUND"
        );
        assert!(dir.join("marker.txt").is_file());
    }
}
