use std::path::{Path, PathBuf};

use sqlx::SqlitePool;

use crate::db;
use crate::error::AppError;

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

/// For each id: if the folder exists, Recycle Bin it, then delete the row.
/// Trash failure aborts remaining ids and reports which ids already succeeded.
pub async fn delete_from_disk(
    pool: &SqlitePool,
    ids: &[String],
    backend: &dyn TrashBackend,
) -> Result<Vec<String>, AppError> {
    let mut succeeded = Vec::new();
    for id in ids {
        let repo = match db::get_repository(pool, id).await {
            Ok(r) => r,
            Err(e) if e.code == "NOT_FOUND" => continue,
            Err(e) => return Err(e.with_succeeded(succeeded)),
        };
        let path = PathBuf::from(&repo.local_path);
        if path.exists() {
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
        let pool = db::init_in_memory().await;
        let dir = unique_temp_dir("repoorganizer-trash-ok");
        std::fs::write(dir.join("marker.txt"), "x").unwrap();
        let repo = db::insert_repository(
            &pool,
            None,
            "KeepOnDisk",
            "o",
            "https://github.com/o/KeepOnDisk.git",
            dir.to_str().unwrap(),
            None,
        )
        .await
        .unwrap();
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
    async fn delete_from_disk_aborts_on_trash_failure() {
        let pool = db::init_in_memory().await;
        let a_dir = unique_temp_dir("repoorganizer-trash-a");
        let b_dir = unique_temp_dir("repoorganizer-trash-b");
        let c_dir = unique_temp_dir("repoorganizer-trash-c");
        std::fs::write(a_dir.join("a.txt"), "a").unwrap();
        std::fs::write(b_dir.join("b.txt"), "b").unwrap();
        std::fs::write(c_dir.join("c.txt"), "c").unwrap();
        let a = db::insert_repository(
            &pool,
            None,
            "A",
            "o",
            "https://github.com/o/A.git",
            a_dir.to_str().unwrap(),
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
            b_dir.to_str().unwrap(),
            None,
        )
        .await
        .unwrap();
        let c = db::insert_repository(
            &pool,
            None,
            "C",
            "o",
            "https://github.com/o/C.git",
            c_dir.to_str().unwrap(),
            None,
        )
        .await
        .unwrap();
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
}
