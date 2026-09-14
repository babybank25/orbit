// Enumerates currently-running applications that own a visible top-level window,
// so the settings UI can let users pick an app instead of typing its .exe name.
// This is a read-only helper and does not affect any runtime trigger behavior.

use serde::Serialize;
use std::collections::HashMap;
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowLongW, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
    IsWindowVisible, GWL_EXSTYLE, WS_EX_TOOLWINDOW,
};

#[derive(Debug, Clone, Serialize)]
pub struct RunningApp {
    /// Lowercased executable file name, e.g. "chrome.exe" — the value matched
    /// against profile `match_apps` and `disabled_apps`.
    pub exe: String,
    /// A human-friendly label (the window title) to help users recognize the app.
    pub title: String,
}

/// Pure helper: extract the file-name component from a full executable path.
fn file_name_of(full_path: &str) -> Option<String> {
    std::path::Path::new(full_path)
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
}

fn exe_name_for_pid(pid: u32) -> Option<String> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buffer = [0u16; 1024];
    let mut len = buffer.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        )
        .is_ok()
    };
    unsafe {
        let _ = CloseHandle(handle);
    }
    if !ok || len == 0 {
        return None;
    }
    let full = String::from_utf16_lossy(&buffer[..len as usize]);
    file_name_of(&full)
}

fn window_title(hwnd: HWND) -> String {
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    if len <= 0 {
        return String::new();
    }
    let mut buffer = vec![0u16; (len + 1) as usize];
    let copied = unsafe { GetWindowTextW(hwnd, &mut buffer) };
    if copied <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buffer[..copied as usize])
}

unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let apps = &mut *(lparam.0 as *mut HashMap<String, RunningApp>);

    // Only consider visible, non-tool, titled top-level windows — this is the set
    // of "real" applications a user would recognize.
    if !IsWindowVisible(hwnd).as_bool() {
        return BOOL(1);
    }
    let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    if ex_style & WS_EX_TOOLWINDOW.0 != 0 {
        return BOOL(1);
    }
    let title = window_title(hwnd);
    if title.trim().is_empty() {
        return BOOL(1);
    }

    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 {
        return BOOL(1);
    }

    if let Some(exe) = exe_name_for_pid(pid) {
        let key = exe.to_ascii_lowercase();
        if key == "orbit.exe" {
            return BOOL(1); // never offer Orbit itself
        }
        apps.entry(key.clone()).or_insert(RunningApp { exe: key, title });
    }

    BOOL(1)
}

/// Enumerate running apps with a visible window, deduplicated by executable name
/// and sorted alphabetically for a stable, scannable list.
pub fn list_running_apps() -> Vec<RunningApp> {
    let mut map: HashMap<String, RunningApp> = HashMap::new();
    let ptr = &mut map as *mut HashMap<String, RunningApp> as isize;
    unsafe {
        let _ = EnumWindows(Some(enum_proc), LPARAM(ptr));
    }
    let mut apps: Vec<RunningApp> = map.into_values().collect();
    apps.sort_by(|a, b| a.exe.cmp(&b.exe));
    apps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_name_of_extracts_executable_name() {
        assert_eq!(
            file_name_of("C:\\Program Files\\Google\\Chrome\\chrome.exe").as_deref(),
            Some("chrome.exe")
        );
        assert_eq!(file_name_of("notepad.exe").as_deref(), Some("notepad.exe"));
    }

    #[test]
    fn file_name_of_handles_empty() {
        assert_eq!(file_name_of(""), None);
    }
}
