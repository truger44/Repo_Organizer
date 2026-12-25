use serde::{Deserialize, Serialize};

use crate::winpos::AppearingPosition;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub workspace_root: Option<String>,
    pub preferred_terminal: String,
    pub markdown_font_size: u32,
    pub appearing_position: AppearingPosition,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitCheck {
    pub present: bool,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GitStatus {
    Clean,
    Dirty,
    Ahead,
    Behind,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateOutcome {
    UpToDate,
    Updated,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoUpdate {
    pub outcome: UpdateOutcome,
    pub behind: u32,
    pub files: Vec<String>,
    pub status: GitStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, sqlx::FromRow)]
pub struct Category {
    pub id: String,
    pub parent_id: Option<String>,
    pub name: String,
    pub slug: String,
    pub color: Option<String>,
    pub icon: Option<String>,
    pub sort_order: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, sqlx::FromRow)]
pub struct Repository {
    pub id: String,
    pub category_id: Option<String>,
    pub name: String,
    pub owner: String,
    pub remote_url: String,
    pub local_path: String,
    pub notes: String,
    pub is_bookmarked: bool,
    pub date_added: String,
    pub last_opened: Option<String>,
    pub last_modified: Option<String>,
    pub path_exists: bool,
}

pub fn new_id() -> String {
    ulid::Ulid::new().to_string()
}

pub fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339()
}
