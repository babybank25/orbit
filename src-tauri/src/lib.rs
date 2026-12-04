pub mod app;
pub mod apps;
pub mod commands;
pub mod config;
pub mod foreground;
pub mod hook;
pub mod input;
pub mod logging;
pub mod link_preview;
mod overlay;
pub mod runner;
pub mod tray;
pub mod trigger_loop;

use fs2::FileExt;
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use tauri::{Manager, WindowEvent};
use tracing::{error, info};
use windows::core::PWSTR;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, TerminateProcess, PROCESS_NAME_FORMAT,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
};

#[cfg(desktop)]
use tauri_plugin_autostart::MacosLauncher;

static APP_INSTANCE_LOCK: once_cell::sync::OnceCell<File> = once_cell::sync::OnceCell::new();
const AUTOSTART_ARG: &str = "--orbit-autostart";

fn launched_from_autostart_args(args: &[String]) -> bool {
    args.iter().any(|arg| arg == AUTOSTART_ARG)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MainWindowCloseAction {
    HideToTray,
    Ignore,
}

fn main_window_close_action(window_label: &str) -> MainWindowCloseAction {
    if window_label == "main" {
        MainWindowCloseAction::HideToTray
    } else {
        MainWindowCloseAction::Ignore
    }
}

fn normalized_path(path: &Path) -> String {
    path.to_string_lossy().to_ascii_lowercase()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GuardDecision {
    Acquired,
    NoLockPath,
    LockError,
}

/// Pure, testable formatter for the single-instance guard trace record.
/// Records the resolved decision, the process identifier, and the executable path.
fn format_guard_trace(decision: GuardDecision, pid: u32, exe: &Path) -> String {
    let decision_token = match decision {
        GuardDecision::Acquired => "acquired",
        GuardDecision::NoLockPath => "no_lock_path",
        GuardDecision::LockError => "lock_error",
    };
    format!(
        "instance_guard.decision={} pid={} exe={}",
        decision_token,
        pid,
        exe.to_string_lossy()
    )
}

/// Normalized executable paths that identify a stale Orbit instance to terminate.
struct StalePathSet {
    self_path: String,
    debug_path: Option<String>,
    legacy_path: Option<String>,
}

/// Pure predicate: decide whether a normalized candidate process path is a stale
/// Orbit instance (current release exe, debug exe, or legacy debug exe).
fn is_stale_orbit_path(candidate: &str, paths: &StalePathSet) -> bool {
    candidate == paths.self_path
        || paths.debug_path.as_deref() == Some(candidate)
        || paths.legacy_path.as_deref() == Some(candidate)
}

fn process_image_path(process_id: u32) -> Option<PathBuf> {
    let process =
        unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id) }.ok()?;
    let mut buffer = vec![0u16; 1024];
    let mut size = buffer.len() as u32;
    let result = unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buffer.as_mut_ptr()),
            &mut size,
        )
    };
    let _ = unsafe { CloseHandle(process) };
    if result.is_err() {
        return None;
    }

    Some(PathBuf::from(String::from_utf16_lossy(
        &buffer[..size as usize],
    )))
}

fn terminate_process_by_id(process_id: u32) {
    if let Ok(process) = unsafe { OpenProcess(PROCESS_TERMINATE, false, process_id) } {
        let _ = unsafe { TerminateProcess(process, 0) };
        let _ = unsafe { CloseHandle(process) };
    }
}

fn cleanup_stale_instances() {
    let current_pid = std::process::id();
    let current_exe = match std::env::current_exe() {
        Ok(path) => path,
        Err(e) => {
            app::append_runtime_trace(&format!("cleanup.current_exe.err {}", e));
            return;
        }
    };
    let current_exe_normalized = normalized_path(&current_exe);
    let debug_exe = current_exe
        .parent()
        .and_then(|dir| dir.parent())
        .map(|target_dir| target_dir.join("debug").join("orbit.exe"));
    let legacy_debug_exe = current_exe
        .parent()
        .and_then(|dir| dir.parent())
        .map(|target_dir| target_dir.join("debug").join("tauri-app.exe"));
    let stale_paths = StalePathSet {
        self_path: current_exe_normalized,
        debug_path: debug_exe.as_ref().map(|path| normalized_path(path)),
        legacy_path: legacy_debug_exe.as_ref().map(|path| normalized_path(path)),
    };

    let snapshot = match unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) } {
        Ok(snapshot) => snapshot,
        Err(e) => {
            app::append_runtime_trace(&format!("cleanup.snapshot.err {:?}", e));
            return;
        }
    };

    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };

    let mut killed: u32 = 0;
    let mut scanned: u32 = 0;
    let mut has_entry = unsafe { Process32FirstW(snapshot, &mut entry).is_ok() };
    while has_entry {
        let pid = entry.th32ProcessID;
        if pid != current_pid {
            if let Some(image_path) = process_image_path(pid) {
                let image_path_normalized = normalized_path(&image_path);
                scanned += 1;

                if is_stale_orbit_path(&image_path_normalized, &stale_paths) {
                    app::append_runtime_trace(&format!(
                        "cleanup.kill pid={} path={}",
                        pid, image_path_normalized
                    ));
                    terminate_process_by_id(pid);
                    killed += 1;
                }
            }
        }

        has_entry = unsafe { Process32NextW(snapshot, &mut entry).is_ok() };
    }

    app::append_runtime_trace(&format!("cleanup.done killed={} scanned={}", killed, scanned));
}

fn acquire_instance_lock_file(lock_path: &Path) -> Result<File, String> {
    if let Some(parent) = lock_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create Orbit app dir for lock: {}", e))?;
    }

    let lock_file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(lock_path)
        .map_err(|e| format!("Failed to open instance lock file {:?}: {}", lock_path, e))?;

    lock_file
        .try_lock_exclusive()
        .map_err(|e| format!("Orbit instance lock already held: {}", e))?;

    Ok(lock_file)
}

fn acquire_single_instance_guard() -> bool {
    app::append_runtime_trace("instance_guard.begin");
    let pid = std::process::id();
    let current_exe = std::env::current_exe().unwrap_or_default();
    let Some(lock_path) = app::get_instance_lock_path() else {
        error!("Could not determine instance lock path");
        app::append_runtime_trace(&format_guard_trace(GuardDecision::NoLockPath, pid, &current_exe));
        return false;
    };
    let lock_file = match acquire_instance_lock_file(&lock_path) {
        Ok(file) => file,
        Err(e) => {
            info!("{}", e);
            app::append_runtime_trace(&format!("instance_guard.err {}", e));
            app::append_runtime_trace(&format_guard_trace(GuardDecision::LockError, pid, &current_exe));
            return false;
        }
    };

    app::append_runtime_trace(&format_guard_trace(GuardDecision::Acquired, pid, &current_exe));
    let _ = APP_INSTANCE_LOCK.set(lock_file);
    true
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    app::append_runtime_trace("run.enter");
    logging::setup();
    info!("Orbit application starting");

    let launched_from_autostart = launched_from_autostart_args(&std::env::args().collect::<Vec<_>>());

    let app_config = config::load_or_create_config();
    hook::apply_trigger_config(&app_config);
    // Fill in any missing site icons/og:images without delaying startup.
    link_preview::refresh_in_background(&app_config);

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            info!("Second Orbit instance blocked; focusing and unminimizing existing window");
            app::append_runtime_trace("single_instance.second_instance_received");

            if let Some(main_window) = app.get_webview_window("main") {
                let _ = main_window.unminimize();
                let _ = main_window.show();
                let _ = main_window.set_focus();
            }

            if let Some(overlay_window) = app.get_webview_window("overlay") {
                let _ = overlay_window.hide();
            }
        }));

    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_autostart::init(
        MacosLauncher::LaunchAgent,
        Some(vec![AUTOSTART_ARG]),
    ));

    builder
        .manage(std::sync::Mutex::new(app_config))
        .setup(move |app_handle| {
            if acquire_single_instance_guard() {
                cleanup_stale_instances();
            }

            tray::create_tray(app_handle.handle())?;

            if let Some(overlay_window) = app_handle.get_webview_window("overlay") {
                let _ = overlay_window.hide();
                overlay::setup_overlay(&overlay_window);
                app::append_runtime_trace("overlay.startup.hidden");
            } else {
                tracing::error!("Overlay window not found during setup");
            }

            trigger_loop::start(app_handle.handle().clone());

            if !launched_from_autostart {
                if let Some(main_window) = app_handle.get_webview_window("main") {
                    let _ = main_window.show();
                    let _ = main_window.set_focus();
                }
            } else {
                app::append_runtime_trace("run.autostart.hidden_start");
            }

            info!("Orbit startup complete");
            app::append_runtime_trace("run.startup.complete");
            Ok(())
        })
        .on_window_event(|window, event| {
            if main_window_close_action(window.label()) == MainWindowCloseAction::Ignore {
                return;
            }

            if let WindowEvent::CloseRequested { api, .. } = event {
                info!("Main window close requested — hiding Orbit to tray");
                app::append_runtime_trace("run.close_requested.hide_to_tray");
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_config,
            commands::save_config,
            commands::open_config_path,
            commands::get_system_status,
            commands::list_running_apps,
            commands::get_site_icons,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_lock_path() -> PathBuf {
        let unique = format!(
            "orbit-lock-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system time before unix epoch")
                .as_nanos()
        );
        std::env::temp_dir()
            .join(unique)
            .join("orbit.instance.lock")
    }

    fn cleanup_test_root(path: &Path) {
        if let Some(root) = path.parent() {
            let _ = std::fs::remove_dir_all(root);
        }
    }

    #[test]
    fn acquires_instance_lock_for_fresh_path() {
        let lock_path = temp_lock_path();
        cleanup_test_root(&lock_path);

        let lock = acquire_instance_lock_file(&lock_path).expect("fresh lock should succeed");

        assert!(lock_path.exists());

        drop(lock);
        cleanup_test_root(&lock_path);
    }

    #[test]
    fn rejects_second_instance_lock_on_same_path() {
        let lock_path = temp_lock_path();
        cleanup_test_root(&lock_path);

        let first_lock = acquire_instance_lock_file(&lock_path).expect("first lock should work");
        let second_lock = acquire_instance_lock_file(&lock_path);

        assert!(second_lock.is_err());

        drop(first_lock);
        cleanup_test_root(&lock_path);
    }

    #[test]
    fn fails_when_lock_parent_is_a_file() {
        let root = std::env::temp_dir().join(format!(
            "orbit-lock-parent-file-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system time before unix epoch")
                .as_nanos()
        ));
        let parent_as_file = root.join("not-a-directory");
        std::fs::create_dir_all(&root).expect("root dir should be created");
        std::fs::write(&parent_as_file, "x").expect("sentinel file should be created");
        let lock_path = parent_as_file.join("orbit.instance.lock");

        let result = acquire_instance_lock_file(&lock_path);

        assert!(result.is_err());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn detects_autostart_launch_argument() {
        let args = vec![
            "orbit.exe".to_string(),
            "--orbit-autostart".to_string(),
        ];

        assert!(launched_from_autostart_args(&args));
    }

    #[test]
    fn ignores_manual_launch_arguments() {
        let args = vec!["orbit.exe".to_string(), "--something-else".to_string()];

        assert!(!launched_from_autostart_args(&args));
    }

    #[test]
    fn hides_main_window_to_tray_on_close_request() {
        assert_eq!(
            main_window_close_action("main"),
            MainWindowCloseAction::HideToTray
        );
    }

    #[test]
    fn ignores_close_handling_for_non_main_windows() {
        assert_eq!(
            main_window_close_action("overlay"),
            MainWindowCloseAction::Ignore
        );
    }

    #[test]
    fn guard_trace_contains_decision_pid_and_exe() {
        let exe = PathBuf::from("C:/Orbit/Orbit.exe");
        let trace = format_guard_trace(GuardDecision::Acquired, 4321, &exe);
        assert!(trace.contains("acquired"));
        assert!(trace.contains("4321"));
        assert!(trace.contains("Orbit.exe"));
    }

    #[test]
    fn stale_path_predicate_matches_only_known_paths() {
        let paths = StalePathSet {
            self_path: "c:/orbit/orbit.exe".to_string(),
            debug_path: Some("c:/orbit/target/debug/orbit.exe".to_string()),
            legacy_path: Some("c:/orbit/target/debug/tauri-app.exe".to_string()),
        };
        assert!(is_stale_orbit_path("c:/orbit/orbit.exe", &paths));
        assert!(is_stale_orbit_path("c:/orbit/target/debug/orbit.exe", &paths));
        assert!(is_stale_orbit_path("c:/orbit/target/debug/tauri-app.exe", &paths));
        assert!(!is_stale_orbit_path("c:/windows/explorer.exe", &paths));
    }

    use proptest::prelude::*;

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(200))]

        // Feature: orbit-stabilization, Property 5 Autostart argument detection
        #[test]
        fn prop_autostart_detection(
            extra in proptest::collection::vec("[a-z-]{1,12}", 0..6),
            include_flag in any::<bool>(),
            position in 0usize..7,
        ) {
            let mut args: Vec<String> =
                extra.into_iter().filter(|a| a != AUTOSTART_ARG).collect();
            if include_flag {
                let idx = position.min(args.len());
                args.insert(idx, AUTOSTART_ARG.to_string());
            }
            prop_assert_eq!(launched_from_autostart_args(&args), include_flag);
        }

        // Feature: orbit-stabilization, Property 7 Guard trace records decision, pid, and exe path
        #[test]
        fn prop_guard_trace_records_fields(pid in any::<u32>()) {
            let exe = PathBuf::from("C:/some/path/Orbit.exe");
            for decision in [
                GuardDecision::Acquired,
                GuardDecision::NoLockPath,
                GuardDecision::LockError,
            ] {
                let trace = format_guard_trace(decision, pid, &exe);
                prop_assert!(trace.contains(&pid.to_string()));
                prop_assert!(trace.contains("Orbit.exe"));
                let token = match decision {
                    GuardDecision::Acquired => "acquired",
                    GuardDecision::NoLockPath => "no_lock_path",
                    GuardDecision::LockError => "lock_error",
                };
                prop_assert!(trace.contains(token));
            }
        }

        // Feature: orbit-stabilization, Property 8 Stale-instance termination predicate
        #[test]
        fn prop_stale_path_predicate(candidate in "[a-z0-9:/._-]{1,40}") {
            let paths = StalePathSet {
                self_path: "c:/orbit/orbit.exe".to_string(),
                debug_path: Some("c:/orbit/target/debug/orbit.exe".to_string()),
                legacy_path: Some("c:/orbit/target/debug/tauri-app.exe".to_string()),
            };
            let expected = candidate == paths.self_path
                || paths.debug_path.as_deref() == Some(candidate.as_str())
                || paths.legacy_path.as_deref() == Some(candidate.as_str());
            prop_assert_eq!(is_stale_orbit_path(&candidate, &paths), expected);
        }
    }
}
