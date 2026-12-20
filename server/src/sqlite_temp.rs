use crate::ApiError;
use axum::http::StatusCode;
use std::{
    env,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};
use uuid::Uuid;

pub const SQLITE_IOERR_GETTEMPPATH_CODE: &str = "6410";
pub const DEFAULT_SUBDIR: &str = "sqlite-tmp";

/// Resolve the SQLite temporary directory from an explicit override or default under `data_dir`.
pub fn resolve_temp_dir(data_dir: &Path, explicit_override: Option<&Path>) -> PathBuf {
    match explicit_override {
        Some(path) if !path.as_os_str().is_empty() => path.to_path_buf(),
        _ => data_dir.join(DEFAULT_SUBDIR),
    }
}

/// Read explicit deployment override (`MEETILY_SQLITE_TMPDIR`, then `SQLITE_TMPDIR`).
pub fn env_temp_override() -> Option<PathBuf> {
    env::var_os("MEETILY_SQLITE_TMPDIR")
        .filter(|v| !v.is_empty())
        .or_else(|| env::var_os("SQLITE_TMPDIR").filter(|v| !v.is_empty()))
        .map(PathBuf::from)
}

/// Create and probe a writable SQLite temp directory using a unique probe file.
/// Cleans up only its own probe file and never deletes other files.
pub fn prepare_temp_dir(dir: &Path) -> Result<PathBuf, String> {
    if dir.as_os_str().is_empty() {
        return Err("SQLite temp directory path is empty".into());
    }
    if let Ok(meta) = fs::metadata(dir) {
        if !meta.is_dir() {
            return Err("SQLite temp directory path is not a directory".into());
        }
    } else {
        fs::create_dir_all(dir)
            .map_err(|_| "Cannot create SQLite temp directory".to_string())?;
    }

    let probe_name = format!(
        "meetily-sqlite-probe-{}-{}.tmp",
        std::process::id(),
        Uuid::new_v4()
    );
    let probe_path = dir.join(probe_name);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe_path)
        .map_err(|_| "SQLite temp directory is not writable".to_string())?;
    let write_res = file.write_all(b"ok").and_then(|_| file.flush());
    drop(file);
    let _ = fs::remove_file(&probe_path);
    write_res.map_err(|_| "SQLite temp directory write probe failed".to_string())?;

    Ok(dir.to_path_buf())
}

/// Prepare and configure the process SQLite temp directory.
/// MUST be called synchronously before starting Tokio worker threads or initializing SQLite.
///
/// Platform note:
/// - On Unix, SQLite honors `SQLITE_TMPDIR`.
/// - On Windows, SQLite calls `GetTempPath` (which reads `TMP`/`TEMP`/`USERPROFILE`) rather than `SQLITE_TMPDIR`.
pub fn configure_process_temp_dir(data_dir: &Path) -> Result<PathBuf, String> {
    let override_path = env_temp_override();
    let target = resolve_temp_dir(data_dir, override_path.as_deref());
    let prepared = prepare_temp_dir(&target)?;

    #[cfg(unix)]
    {
        #[allow(unused_unsafe)]
        unsafe {
            env::set_var("SQLITE_TMPDIR", &prepared);
        }
    }
    #[cfg(windows)]
    {
        #[allow(unused_unsafe)]
        unsafe {
            env::set_var("TMP", &prepared);
            env::set_var("TEMP", &prepared);
        }
    }

    Ok(prepared)
}

/// Detect SQLite extended error 6410 (`SQLITE_IOERR_GETTEMPPATH`).
pub fn is_temp_path_error(err: &sqlx::Error) -> bool {
    if let Some(db_err) = err.as_database_error() {
        if db_err.code().as_deref() == Some(SQLITE_IOERR_GETTEMPPATH_CODE) {
            return true;
        }
        let msg = db_err.message();
        if msg.contains("SQLITE_IOERR_GETTEMPPATH") || msg.contains("(code: 6410)") {
            return true;
        }
    }
    let text = err.to_string();
    text.contains("SQLITE_IOERR_GETTEMPPATH") || text.contains("(code: 6410)")
}

/// Classify a database error into a safe client-facing `ApiError` without exposing paths or secrets.
pub fn classify_db_error(err: &sqlx::Error) -> ApiError {
    if is_temp_path_error(err) {
        ApiError(StatusCode::SERVICE_UNAVAILABLE, "storage_temp_unavailable")
    } else {
        ApiError(StatusCode::INTERNAL_SERVER_ERROR, "internal_error")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_default_and_override_paths() {
        let data = Path::new("/var/lib/meetily");
        assert_eq!(
            resolve_temp_dir(data, None),
            PathBuf::from("/var/lib/meetily/sqlite-tmp")
        );
        assert_eq!(
            resolve_temp_dir(data, Some(Path::new(""))),
            PathBuf::from("/var/lib/meetily/sqlite-tmp")
        );
        assert_eq!(
            resolve_temp_dir(data, Some(Path::new("/custom/tmp"))),
            PathBuf::from("/custom/tmp")
        );
    }

    #[test]
    fn detects_sqlite_6410_message() {
        let err = sqlx::Error::Protocol("SQLITE_IOERR_GETTEMPPATH (code: 6410)".into());
        assert!(is_temp_path_error(&err));
        let api = classify_db_error(&err);
        assert_eq!(api.0, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(api.1, "storage_temp_unavailable");

        let other = sqlx::Error::Protocol("some other error".into());
        assert!(!is_temp_path_error(&other));
        let api_other = classify_db_error(&other);
        assert_eq!(api_other.0, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(api_other.1, "internal_error");
    }
}
