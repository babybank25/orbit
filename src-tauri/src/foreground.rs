use std::path::Path;
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

pub fn is_disabled_app(exe_name: &str, disabled_apps: &[String]) -> bool {
    disabled_apps
        .iter()
        .any(|item| item.eq_ignore_ascii_case(exe_name))
}

/// Identity of the window that has the focus; 0 while none has it.
pub fn foreground_window_id() -> isize {
    unsafe { GetForegroundWindow() }.0 as isize
}

pub fn get_foreground_executable_name() -> Option<String> {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd == HWND(std::ptr::null_mut()) {
        return None;
    }

    let mut process_id = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut process_id));
    }
    if process_id == 0 {
        return None;
    }

    let process =
        unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id).ok()? };

    let mut buffer = [0u16; 1024];
    let mut len = buffer.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        )
        .is_ok()
    };
    unsafe {
        let _ = CloseHandle(process);
    }

    if !ok || len == 0 {
        return None;
    }

    let path = String::from_utf16_lossy(&buffer[..len as usize]);
    Path::new(&path)
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_disabled_app_case_insensitively() {
        let disabled = vec!["VALORANT.EXE".to_string(), "blender.exe".to_string()];

        assert!(is_disabled_app("valorant.exe", &disabled));
        assert!(is_disabled_app("Blender.exe", &disabled));
        assert!(!is_disabled_app("code.exe", &disabled));
    }
}
