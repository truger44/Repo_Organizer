use serde::{Deserialize, Serialize};

/// Command error serialized to the frontend as `{ message, code }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
pub struct AppError {
    pub message: String,
    pub code: String,
    /// Ids already completed in a bulk op before this error (e.g. Recycle Bin abort).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub succeeded: Vec<String>,
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl AppError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            succeeded: Vec::new(),
        }
    }

    pub fn with_succeeded(mut self, succeeded: Vec<String>) -> Self {
        self.succeeded = succeeded;
        self
    }
}

impl From<sqlx::Error> for AppError {
    fn from(err: sqlx::Error) -> Self {
        Self::new("DB", err.to_string())
    }
}

impl From<std::io::Error> for AppError {
    fn from(err: std::io::Error) -> Self {
        Self::new("IO", err.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_error_serializes_message_and_code() {
        let err = AppError::new("NOT_FOUND", "nope");
        let v = serde_json::to_value(&err).unwrap();
        assert_eq!(v["message"], "nope");
        assert_eq!(v["code"], "NOT_FOUND");
        assert!(v.get("succeeded").is_none());
    }

    #[test]
    fn app_error_serializes_succeeded_when_set() {
        let err = AppError::new("TRASH", "denied").with_succeeded(vec!["a".into()]);
        let v = serde_json::to_value(&err).unwrap();
        assert_eq!(v["succeeded"], serde_json::json!(["a"]));
    }
}
