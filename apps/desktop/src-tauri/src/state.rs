//! Shared application state managed by Tauri (`app.manage(AppState)`).
//!
//! [`AppState`] is `Send + Sync` and holds:
//! - a cloneable handle to the SQLite storage (`subtitle-storage`),
//! - a cloneable handle to the core runtime (`subtitle-core`),
//! - a cached copy of [`AppSettings`] for lock-cheap reads,
//! - cancellation tokens for in-flight remote model downloads,
//! - the last detected language (mirrored from the core event bus),
//! - resolved app directories.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard};

use subtitle_protocol::{AppSettings, DetectedLang};
use tokio_util::sync::CancellationToken;

use crate::bridge::{CoreHandle, StorageHandle};
use crate::errors::ApiResult;

/// Directories resolved once at startup from Tauri's path resolver.
#[derive(Debug, Clone)]
pub struct AppPaths {
    /// Roaming app data (`%APPDATA%\com.echosub.app` on Windows).
    pub app_data: PathBuf,
    /// Local app data (`%LOCALAPPDATA%\com.echosub.app` on Windows) — models & logs.
    pub app_local: PathBuf,
    /// SQLite database file.
    pub db: PathBuf,
    /// Model cache directory.
    pub models: PathBuf,
    /// Default subtitle export directory.
    pub exports: PathBuf,
    /// Log directory.
    pub logs: PathBuf,
    /// Tauri bundled resource directory (native runtimes under `runtime/`).
    pub resources: PathBuf,
}

pub struct AppState {
    pub storage: StorageHandle,
    pub core: CoreHandle,
    settings: RwLock<AppSettings>,
    /// Cancellation tokens for running downloads, keyed by model id.
    downloads: Mutex<HashMap<String, CancellationToken>>,
    last_detected_lang: RwLock<Option<DetectedLang>>,
    hotkey_errors: Mutex<Vec<String>>,
    pub paths: AppPaths,
    /// Startup timestamp (unix ms).
    pub started_at_ms: i64,
}

/// Lock helpers that tolerate poisoned locks (a panic in one command must not
/// brick the whole shell).
pub fn lock_mutex<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn read_rw<T>(lock: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    lock.read().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn write_rw<T>(lock: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    lock.write().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl AppState {
    pub fn new(
        paths: AppPaths,
        storage: StorageHandle,
        core: CoreHandle,
        settings: AppSettings,
        started_at_ms: i64,
    ) -> Self {
        Self {
            storage,
            core,
            settings: RwLock::new(settings),
            downloads: Mutex::new(HashMap::new()),
            last_detected_lang: RwLock::new(None),
            hotkey_errors: Mutex::new(Vec::new()),
            paths,
            started_at_ms,
        }
    }

    /// Cheap snapshot of the cached settings.
    pub fn settings_snapshot(&self) -> AppSettings {
        read_rw(&self.settings).clone()
    }

    /// Replace the cached settings without touching the database.
    pub fn set_settings_cache(&self, settings: AppSettings) {
        *write_rw(&self.settings) = settings;
    }

    /// Mutate a copy of the settings, persist it through storage, then update
    /// the cache. Does not hold the settings lock across the database write.
    pub fn update_settings<F>(&self, mutate: F) -> ApiResult<AppSettings>
    where
        F: FnOnce(&mut AppSettings),
    {
        let mut next = self.settings_snapshot();
        mutate(&mut next);
        self.storage.save_settings(&next)?;
        self.set_settings_cache(next.clone());
        Ok(next)
    }

    pub fn detected_lang(&self) -> Option<DetectedLang> {
        read_rw(&self.last_detected_lang).clone()
    }

    pub fn set_detected_lang(&self, detected: DetectedLang) {
        *write_rw(&self.last_detected_lang) = Some(detected);
    }

    pub fn hotkey_errors(&self) -> Vec<String> {
        lock_mutex(&self.hotkey_errors).clone()
    }

    pub fn set_hotkey_errors(&self, errors: Vec<String>) {
        *lock_mutex(&self.hotkey_errors) = errors;
    }

    /// Access the in-flight downloads map.
    pub fn downloads(&self) -> MutexGuard<'_, HashMap<String, CancellationToken>> {
        lock_mutex(&self.downloads)
    }
}

/// Current unix time in milliseconds.
pub fn now_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn now_ms_is_plausible() {
        // After 2024-01-01 and before year 2100.
        let now = now_ms();
        assert!(now > 1_704_067_200_000);
        assert!(now < 4_102_444_800_000);
    }
}
