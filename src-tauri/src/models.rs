use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub workspace_root: Option<String>,
    pub preferred_terminal: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitCheck {
    pub present: bool,
    pub version: Option<String>,
}

#[allow(dead_code)]
pub fn new_id() -> String {
    ulid::Ulid::new().to_string()
}

#[allow(dead_code)]
pub fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339()
}
