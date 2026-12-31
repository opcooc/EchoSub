//! Error plumbing for the Tauri shell.
//!
//! Every command returns `Result<T, ApiError>` where [`ApiError`] is the
//! serializable tagged enum from `subtitle-protocol` (`{ kind, message }`).
//! This module provides:
//! - constructors per `ApiError` variant,
//! - [`ResultExt`] to turn any `Display` error into an `ApiError` with context,
//! - [`ShellError`], a local error type with `From` impls for the error types
//!   used inside the shell (including `From<ApiError>`), convertible back into
//!   `ApiError`.

use std::fmt::Display;

pub use subtitle_protocol::ApiError;

/// Shorthand used across command implementations.
pub type ApiResult<T> = Result<T, ApiError>;

pub fn invalid(msg: impl Into<String>) -> ApiError {
    ApiError::Invalid(msg.into())
}
pub fn not_found(msg: impl Into<String>) -> ApiError {
    ApiError::NotFound(msg.into())
}
pub fn permission(msg: impl Into<String>) -> ApiError {
    ApiError::Permission(msg.into())
}
pub fn io(msg: impl Into<String>) -> ApiError {
    ApiError::Io(msg.into())
}
pub fn engine(msg: impl Into<String>) -> ApiError {
    ApiError::Engine(msg.into())
}
pub fn network(msg: impl Into<String>) -> ApiError {
    ApiError::Network(msg.into())
}

/// Contextual error mapping for any `Result<T, E>` whose error implements
/// `Display` (io, serde_json, tauri, rusqlite, keyring, reqwest, ...).
pub trait ResultExt<T> {
    /// Map the error to `ApiError::Io` with a `context: detail` message.
    fn io_ctx(self, context: &str) -> ApiResult<T>;
    /// Map the error to `ApiError::Invalid`.
    fn invalid_ctx(self, context: &str) -> ApiResult<T>;
    /// Map the error to `ApiError::NotFound`.
    fn not_found_ctx(self, context: &str) -> ApiResult<T>;
    /// Map the error to `ApiError::Engine`.
    fn engine_ctx(self, context: &str) -> ApiResult<T>;
    /// Map the error to `ApiError::Network`.
    fn network_ctx(self, context: &str) -> ApiResult<T>;
    /// Map the error to `ApiError::Permission`.
    fn permission_ctx(self, context: &str) -> ApiResult<T>;
}

impl<T, E: Display> ResultExt<T> for Result<T, E> {
    fn io_ctx(self, context: &str) -> ApiResult<T> {
        self.map_err(|e| ApiError::Io(format!("{context}: {e}")))
    }
    fn invalid_ctx(self, context: &str) -> ApiResult<T> {
        self.map_err(|e| ApiError::Invalid(format!("{context}: {e}")))
    }
    fn not_found_ctx(self, context: &str) -> ApiResult<T> {
        self.map_err(|e| ApiError::NotFound(format!("{context}: {e}")))
    }
    fn engine_ctx(self, context: &str) -> ApiResult<T> {
        self.map_err(|e| ApiError::Engine(format!("{context}: {e}")))
    }
    fn network_ctx(self, context: &str) -> ApiResult<T> {
        self.map_err(|e| ApiError::Network(format!("{context}: {e}")))
    }
    fn permission_ctx(self, context: &str) -> ApiResult<T> {
        self.map_err(|e| ApiError::Permission(format!("{context}: {e}")))
    }
}

/// Local error type for internal helpers that want `?` across mixed error
/// sources. Convert it to [`ApiError`] at the command boundary.
#[derive(Debug, thiserror::Error)]
pub enum ShellError {
    #[error(transparent)]
    Api(#[from] ApiError),
    #[error("io: {0}")]
    Io(String),
    #[error("storage: {0}")]
    Storage(String),
    #[error("core: {0}")]
    Core(String),
    #[error("keyring: {0}")]
    Keyring(String),
    #[error("network: {0}")]
    Network(String),
    #[error("tauri: {0}")]
    Tauri(String),
    #[error("serialization: {0}")]
    Serde(String),
}

impl From<std::io::Error> for ShellError {
    fn from(e: std::io::Error) -> Self {
        ShellError::Io(e.to_string())
    }
}

impl From<serde_json::Error> for ShellError {
    fn from(e: serde_json::Error) -> Self {
        ShellError::Serde(e.to_string())
    }
}

impl From<tauri::Error> for ShellError {
    fn from(e: tauri::Error) -> Self {
        ShellError::Tauri(e.to_string())
    }
}

impl From<keyring::Error> for ShellError {
    fn from(e: keyring::Error) -> Self {
        ShellError::Keyring(e.to_string())
    }
}

impl From<reqwest::Error> for ShellError {
    fn from(e: reqwest::Error) -> Self {
        ShellError::Network(e.to_string())
    }
}

impl From<ShellError> for ApiError {
    fn from(e: ShellError) -> Self {
        match e {
            ShellError::Api(a) => a,
            ShellError::Io(m) => ApiError::Io(m),
            ShellError::Storage(m) => ApiError::Io(m),
            ShellError::Core(m) => ApiError::Engine(m),
            ShellError::Keyring(m) => ApiError::Permission(format!("keyring: {m}")),
            ShellError::Network(m) => ApiError::Network(m),
            ShellError::Tauri(m) => ApiError::Io(m),
            ShellError::Serde(m) => ApiError::Io(format!("serialization: {m}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn result_ext_maps_to_expected_kinds() {
        let r: Result<(), std::io::Error> = Err(std::io::Error::new(std::io::ErrorKind::Other, "boom"));
        assert_eq!(r.io_ctx("read").unwrap_err().kind(), "io");

        let r: Result<(), &str> = Err("nope");
        assert_eq!(r.invalid_ctx("cfg").unwrap_err().kind(), "invalid");
        assert_eq!(r.not_found_ctx("cfg").unwrap_err().kind(), "notFound");
        assert_eq!(r.engine_ctx("cfg").unwrap_err().kind(), "engine");
        assert_eq!(r.network_ctx("cfg").unwrap_err().kind(), "network");
        assert_eq!(r.permission_ctx("cfg").unwrap_err().kind(), "permission");
    }

    #[test]
    fn shell_error_roundtrips_to_api_error() {
        let e: ApiError = ShellError::Api(ApiError::Invalid("x".into())).into();
        assert_eq!(e, ApiError::Invalid("x".into()));
        let e: ApiError = ShellError::Core("boom".into()).into();
        assert_eq!(e.kind(), "engine");
        let e: ApiError = ShellError::from(std::io::Error::new(std::io::ErrorKind::NotFound, "x")).into();
        assert_eq!(e.kind(), "io");
        let e: ApiError = ShellError::Network("timeout".into()).into();
        assert_eq!(e.kind(), "network");
        let e: ApiError = ShellError::Keyring("locked".into()).into();
        assert_eq!(e.kind(), "permission");
    }
}
