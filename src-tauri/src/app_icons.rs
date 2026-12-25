//! Real program icons for open_app actions.
//!
//! The Windows shell renders the icon of the program an action launches and it
//! is cached as a PNG next to the site previews (see link_preview). This runs on
//! the background refresh thread only; the overlay just looks at the disk.

use std::ffi::c_void;
use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
use std::path::{Path, PathBuf};

use image::RgbaImage;
use tracing::{info, warn};
use windows::core::{Owned, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HANDLE, SIZE};
use windows::Win32::Graphics::Gdi::{
    GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HBITMAP,
};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAGS_AND_ATTRIBUTES, FILE_FLAG_OPEN_REPARSE_POINT, MAXIMUM_REPARSE_DATA_BUFFER_SIZE,
};
use windows::Win32::System::Com::{
    CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
};
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::System::Ioctl::FSCTL_GET_REPARSE_POINT;
use windows::Win32::System::Registry::{
    RegGetValueW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ,
};
use windows::Win32::System::SystemServices::IO_REPARSE_TAG_APPEXECLINK;
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SHGetFileInfoW, SHGetStockIconInfo,
    SHFILEINFOW, SHGFI_SYSICONINDEX, SHGSI_SYSICONINDEX, SHSTOCKICONINFO, SIID_APPLICATION,
    SIIGBF_ICONONLY,
};

use crate::link_preview::{cache_stem, store_asset};

const ICON_SIZE: i32 = 64;
const APP_PATHS_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\App Paths";

/// The prefix keeps apps apart from sites, whose stems hash an http(s) URL.
fn icon_stem(value: &str) -> String {
    cache_stem(&format!("app:{}", value.to_lowercase()))
}

pub fn cached_icon(dir: &Path, value: &str) -> Option<PathBuf> {
    let path = dir.join(format!("{}-icon.png", icon_stem(value)));
    path.exists().then_some(path)
}

/// Cache the icon of every open_app value that has none yet. Values without a
/// real icon store nothing, so their glyph stays.
pub fn extract_missing(dir: &Path, values: &[String]) {
    let missing: Vec<&String> = values.iter().filter(|v| cached_icon(dir, v).is_none()).collect();
    if missing.is_empty() {
        return;
    }
    let _com = ComApartment::enter();
    for value in missing {
        let Some(icon) = resolve_target(value).and_then(|target| extract_icon(&target)) else {
            info!("no icon found for {value}");
            continue;
        };
        if let Err(e) = store_icon(dir, value, &icon) {
            warn!("app icon for {value} failed: {e}");
        }
    }
}

fn store_icon(dir: &Path, value: &str, icon: &RgbaImage) -> Result<(), String> {
    let mut png = std::io::Cursor::new(Vec::new());
    icon.write_to(&mut png, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    store_asset(dir, &icon_stem(value), "icon", "png", png.get_ref())
}

/// COM for the current thread, released on drop.
struct ComApartment(bool);

impl ComApartment {
    fn enter() -> Self {
        Self(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.is_ok())
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

/// The file the runner would launch for an open_app value: environment
/// variables expanded, bare names looked up in PATH and then App Paths.
fn resolve_target(value: &str) -> Option<PathBuf> {
    // The shell only parses paths with backslashes.
    let target = expand_env_vars(value).replace('/', "\\");
    if target.contains('\\') {
        let path = Path::new(&target);
        return if path.is_absolute() { find_program(path) } else { None };
    }
    if target.is_empty() {
        return None;
    }
    let search_path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&search_path)
        .find_map(|dir| find_program(&dir.join(&target)))
        .or_else(|| app_paths_entry(&target))
}

fn expand_env_vars(value: &str) -> String {
    let source = HSTRING::from(value);
    let size = unsafe { ExpandEnvironmentStringsW(&source, None) };
    let mut buffer = vec![0u16; size as usize];
    let written = unsafe { ExpandEnvironmentStringsW(&source, Some(&mut buffer)) };
    if written == 0 || written > size {
        return value.to_string();
    }
    String::from_utf16_lossy(&buffer[..written as usize - 1])
}

/// The path itself, or with the first PATHEXT extension that exists.
fn find_program(path: &Path) -> Option<PathBuf> {
    // Not `exists()`: that follows links and fails on app execution aliases.
    let exists = |p: &Path| std::fs::symlink_metadata(p).is_ok_and(|meta| !meta.is_dir());
    if exists(path) {
        return Some(path.to_path_buf());
    }
    let extensions = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
    extensions.split(';').filter(|ext| !ext.is_empty()).find_map(|ext| {
        let mut name = path.as_os_str().to_owned();
        name.push(ext);
        let candidate = PathBuf::from(name);
        exists(&candidate).then_some(candidate)
    })
}

fn app_paths_entry(name: &str) -> Option<PathBuf> {
    let name = if Path::new(name).extension().is_some() { name.to_string() } else { format!("{name}.exe") };
    let key = HSTRING::from(format!("{APP_PATHS_KEY}\\{name}"));
    [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
        .into_iter()
        .filter_map(|root| registry_default_string(root, &key))
        .find_map(|path| find_program(Path::new(path.trim_matches('"'))))
}

fn registry_default_string(root: HKEY, key: &HSTRING) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut bytes = std::mem::size_of_val(&buffer) as u32;
    // REG_EXPAND_SZ values are expanded and returned as REG_SZ.
    let status = unsafe {
        RegGetValueW(
            root,
            key,
            PCWSTR::null(),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr() as *mut c_void),
            Some(&mut bytes),
        )
    };
    status.ok().ok()?;
    let text = String::from_utf16_lossy(&buffer[..bytes as usize / 2]);
    Some(text.trim_end_matches('\0').to_string())
}

/// None when the shell only has the generic program icon for the file.
fn extract_icon(target: &Path) -> Option<RgbaImage> {
    // The shell shows the generic icon for an app execution alias (wt.exe), so
    // the icon comes from the packaged app the alias starts.
    let source = match alias_app_id(target) {
        Some(app_id) => HSTRING::from(format!("shell:AppsFolder\\{app_id}")),
        None => {
            let file = HSTRING::from(target.as_os_str());
            if has_generic_icon(&file) {
                return None;
            }
            file
        }
    };
    let size = SIZE { cx: ICON_SIZE, cy: ICON_SIZE };
    let bitmap = unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&source, None).ok()?;
        Owned::new(item.GetImage(size, SIIGBF_ICONONLY).ok()?)
    };
    bitmap_to_rgba(*bitmap)
}

/// Application id of the packaged app behind an app execution alias.
fn alias_app_id(path: &Path) -> Option<String> {
    let alias = std::fs::OpenOptions::new()
        .access_mode(0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)
        .ok()?;
    let mut data = vec![0u8; MAXIMUM_REPARSE_DATA_BUFFER_SIZE as usize];
    let mut read = 0u32;
    // Fails for every file that is not a reparse point.
    unsafe {
        DeviceIoControl(
            HANDLE(alias.as_raw_handle()),
            FSCTL_GET_REPARSE_POINT,
            None,
            0,
            Some(data.as_mut_ptr() as *mut c_void),
            data.len() as u32,
            Some(&mut read),
            None,
        )
    }
    .ok()?;
    parse_alias_app_id(&data[..read as usize])
}

/// Alias data: tag (u32), length and reserved (u16 each), version (u32), then
/// NUL-terminated UTF-16 strings: package family, application id, executable.
fn parse_alias_app_id(data: &[u8]) -> Option<String> {
    let tag = u32::from_le_bytes(data.get(..4)?.try_into().ok()?);
    if tag != IO_REPARSE_TAG_APPEXECLINK as u32 {
        return None;
    }
    let text: Vec<u16> = data.get(12..)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let app_id = String::from_utf16(text.split(|unit| *unit == 0).nth(1)?).ok()?;
    app_id.contains('!').then_some(app_id)
}

/// Also true when the shell cannot tell: a generic icon stored by mistake would
/// stay, while a skipped one is tried again on the next refresh.
fn has_generic_icon(file: &HSTRING) -> bool {
    match (system_icon_index(file), generic_icon_index()) {
        (Some(own), Some(generic)) => own == generic,
        _ => true,
    }
}

/// Position in the shell's shared image list; equal positions are equal icons.
fn system_icon_index(file: &HSTRING) -> Option<i32> {
    let mut info = SHFILEINFOW::default();
    let size = std::mem::size_of::<SHFILEINFOW>() as u32;
    let no_attributes = FILE_FLAGS_AND_ATTRIBUTES(0);
    let found = unsafe { SHGetFileInfoW(file, no_attributes, Some(&mut info), size, SHGFI_SYSICONINDEX) };
    (found != 0).then_some(info.iIcon)
}

fn generic_icon_index() -> Option<i32> {
    let mut info = SHSTOCKICONINFO {
        cbSize: std::mem::size_of::<SHSTOCKICONINFO>() as u32,
        ..Default::default()
    };
    unsafe { SHGetStockIconInfo(SIID_APPLICATION, SHGSI_SYSICONINDEX, &mut info) }.ok()?;
    Some(info.iSysImageIndex)
}

fn bitmap_to_rgba(bitmap: HBITMAP) -> Option<RgbaImage> {
    let mut info = BITMAP::default();
    let info_size = std::mem::size_of::<BITMAP>() as i32;
    if unsafe { GetObjectW(bitmap, info_size, Some(&mut info as *mut _ as *mut c_void)) } == 0 {
        return None;
    }
    let (width, height) = (info.bmWidth, info.bmHeight);
    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            // Negative height: rows come top-down.
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    let rows = unsafe {
        let screen = GetDC(None);
        let rows = GetDIBits(
            screen,
            bitmap,
            0,
            height as u32,
            Some(pixels.as_mut_ptr() as *mut c_void),
            &mut header,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, screen);
        rows
    };
    if rows != height {
        return None;
    }
    pixels.chunks_exact_mut(4).for_each(bgra_to_straight_rgba);
    RgbaImage::from_raw(width as u32, height as u32, pixels)
}

/// Shell bitmaps are BGRA with colours premultiplied by alpha; PNG is neither.
fn bgra_to_straight_rgba(pixel: &mut [u8]) {
    pixel.swap(0, 2);
    let alpha = u32::from(pixel[3]);
    if alpha != 0 {
        for channel in &mut pixel[..3] {
            *channel = (u32::from(*channel) * 255 / alpha).min(255) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("orbit-{name}-{}", std::process::id()));
        // A failed run leaves its folder behind and process ids are reused.
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn system32(name: &str) -> PathBuf {
        PathBuf::from(std::env::var("SystemRoot").unwrap()).join("System32").join(name)
    }

    fn same_file(found: Option<PathBuf>, expected: &Path) -> bool {
        found.is_some_and(|p| p.as_os_str().eq_ignore_ascii_case(expected.as_os_str()))
    }

    #[test]
    fn resolves_paths_variables_and_bare_names() {
        let cmd = system32("cmd.exe");
        assert!(same_file(resolve_target("%SystemRoot%/System32/cmd.exe"), &cmd));
        assert!(same_file(resolve_target("cmd.exe"), &cmd));
        assert!(same_file(resolve_target("cmd"), &cmd));
        assert_eq!(resolve_target("C:\\no\\such\\program.exe"), None);
        assert_eq!(resolve_target("orbit-no-such-program.exe"), None);
        assert_eq!(resolve_target("%ORBIT_UNKNOWN%\\x.exe"), None);
        assert_eq!(resolve_target(""), None);
    }

    #[test]
    fn resolves_app_paths_registrations() {
        // Edge ships with Windows and is registered there but is not in PATH.
        if let Some(edge) = app_paths_entry("msedge.exe") {
            assert!(edge.is_file());
            assert_eq!(app_paths_entry("msedge"), Some(edge));
        }
        assert_eq!(app_paths_entry("orbit-no-such-program.exe"), None);
    }

    #[test]
    fn extracts_a_png_with_transparency_once() {
        let dir = temp_dir("app-icon");
        let value = system32("cmd.exe").to_string_lossy().into_owned();
        extract_missing(&dir, &[value.clone()]);

        let path = cached_icon(&dir, &value.to_uppercase()).expect("icon is cached, ignoring case");
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(image::guess_format(&bytes).unwrap(), image::ImageFormat::Png);
        let icon = image::load_from_memory(&bytes).unwrap().to_rgba8();
        assert_eq!(icon.dimensions(), (ICON_SIZE as u32, ICON_SIZE as u32));
        assert!(icon.pixels().any(|p| p[3] == 255));
        assert!(icon.pixels().any(|p| p[3] == 0));

        std::fs::write(&path, "kept").unwrap();
        extract_missing(&dir, &[value]);
        assert_eq!(std::fs::read(&path).unwrap(), b"kept");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn generic_program_icon_is_not_stored() {
        let dir = temp_dir("generic-icon");
        // Not a real program, so the shell can only show its generic icon.
        let exe = dir.join("plain.exe");
        std::fs::write(&exe, "x").unwrap();
        let value = exe.to_string_lossy().into_owned();
        extract_missing(&dir, &[value.clone()]);
        assert_eq!(cached_icon(&dir, &value), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn alias_data_names_the_packaged_app() {
        let mut data = IO_REPARSE_TAG_APPEXECLINK.to_le_bytes().to_vec();
        data.extend([0; 8]);
        data.extend("Pkg_1\0Pkg_1!App\0C:\\app.exe\0".encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(parse_alias_app_id(&data).as_deref(), Some("Pkg_1!App"));
        // Any other link, such as a symlink.
        data[0] = 0x0C;
        assert_eq!(parse_alias_app_id(&data), None);
        assert_eq!(parse_alias_app_id(&[]), None);
        assert_eq!(alias_app_id(&system32("cmd.exe")), None);
    }

    #[test]
    fn premultiplied_colours_become_straight() {
        let mut pixel = [10, 20, 64, 128];
        bgra_to_straight_rgba(&mut pixel);
        assert_eq!(pixel, [127, 39, 19, 128]);
    }
}
