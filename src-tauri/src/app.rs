use directories::BaseDirs;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;

pub const APP_NAME: &str = "Orbit";

pub fn get_orbit_dir() -> Option<PathBuf> {
    BaseDirs::new().map(|dirs| dirs.config_dir().join(APP_NAME))
}

pub fn get_config_path() -> Option<PathBuf> {
    get_orbit_dir().map(|d| d.join("config.json"))
}

pub fn get_log_path() -> Option<PathBuf> {
    get_orbit_dir().map(|d| d.join("logs").join("orbit.log"))
}

pub fn get_runtime_trace_path() -> Option<PathBuf> {
    get_orbit_dir().map(|d| d.join("logs").join("orbit-runtime-trace.log"))
}

pub fn get_instance_lock_path() -> Option<PathBuf> {
    get_orbit_dir().map(|d| d.join("orbit.instance.lock"))
}

/// Max size for the runtime trace file before it is rotated to a single backup.
const TRACE_MAX_BYTES: u64 = 2_000_000;

/// If `path` exists and exceeds `max_bytes`, rotate it to `backup` (replacing any
/// existing backup) so the file size stays bounded. Returns true if rotated.
/// Best-effort: any I/O error is ignored so logging never breaks the app.
pub(crate) fn rotate_if_too_large(path: &std::path::Path, max_bytes: u64, backup: &std::path::Path) -> bool {
    match std::fs::metadata(path) {
        Ok(meta) if meta.len() > max_bytes => {
            // Windows rename fails if the destination exists, so clear it first.
            let _ = std::fs::remove_file(backup);
            std::fs::rename(path, backup).is_ok()
        }
        _ => false,
    }
}

pub fn append_runtime_trace(message: &str) {
    let Some(log_path) = get_runtime_trace_path() else {
        return;
    };
    let Some(parent) = log_path.parent() else {
        return;
    };
    let _ = std::fs::create_dir_all(parent);

    // Keep the trace file bounded (rotate to a single .1 backup when too large).
    let backup = parent.join("orbit-runtime-trace.1.log");
    rotate_if_too_large(&log_path, TRACE_MAX_BYTES, &backup);

    let Ok(mut file) = OpenOptions::new().create(true).append(true).open(log_path) else {
        return;
    };

    let now = match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        Ok(duration) => duration.as_millis(),
        Err(_) => 0,
    };
    let _ = writeln!(file, "[{}] {}", now, message);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_orbit_directories() {
        let dir = get_orbit_dir().expect("should find orbit dir");
        assert!(dir.to_string_lossy().contains("Orbit"));

        let config = get_config_path().expect("should find config path");
        assert!(config.to_string_lossy().ends_with("config.json"));

        let log = get_log_path().expect("should find log path");
        assert!(log.to_string_lossy().ends_with("orbit.log"));

        let trace = get_runtime_trace_path().expect("should find trace path");
        assert!(trace.to_string_lossy().ends_with("orbit-runtime-trace.log"));

        let lock = get_instance_lock_path().expect("should find lock path");
        assert!(lock.to_string_lossy().ends_with("orbit.instance.lock"));
    }

    #[test]
    fn rotate_if_too_large_rotates_only_when_over_cap() {
        let root = std::env::temp_dir().join(format!(
            "orbit-rotate-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system time before unix epoch")
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).expect("temp dir");
        let path = root.join("trace.log");
        let backup = root.join("trace.1.log");

        // Under cap → no rotation.
        std::fs::write(&path, b"small").expect("write");
        assert!(!rotate_if_too_large(&path, 1_000, &backup));
        assert!(path.exists());
        assert!(!backup.exists());

        // Over cap → rotates to backup, original cleared.
        std::fs::write(&path, vec![b'x'; 2_048]).expect("write big");
        assert!(rotate_if_too_large(&path, 1_000, &backup));
        assert!(backup.exists());
        assert!(!path.exists());

        // Over cap again → replaces existing backup without error.
        std::fs::write(&path, vec![b'y'; 2_048]).expect("write big again");
        assert!(rotate_if_too_large(&path, 1_000, &backup));
        assert!(backup.exists());

        let _ = std::fs::remove_dir_all(&root);
    }
}
