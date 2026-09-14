use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem},
    tray::TrayIconBuilder,
    Manager, Runtime,
};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_opener::OpenerExt;
use tracing::{error, info};

/// Decode the embedded tray PNG (32×32 RGBA) into a `tauri::image::Image`.
fn load_tray_icon() -> tauri::image::Image<'static> {
    const BYTES: &[u8] = include_bytes!("../icons/tray-icon.png");
    let img = image::load_from_memory_with_format(BYTES, image::ImageFormat::Png)
        .expect("tray-icon.png is invalid")
        .into_rgba8();
    let (w, h) = img.dimensions();
    tauri::image::Image::new_owned(img.into_raw(), w, h)
}

fn show_main_window<R: Runtime>(app: &tauri::AppHandle<R>) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

pub fn create_tray<R: Runtime>(app: &tauri::AppHandle<R>) -> tauri::Result<()> {
    let autostart_enabled = match app.autolaunch().is_enabled() {
        Ok(enabled) => enabled,
        Err(e) => {
            error!("Failed to read autostart state: {}", e);
            false
        }
    };

    let show_i = MenuItem::with_id(app, "show", "Open Orbit", true, None::<&str>)?;
    let enabled_i = CheckMenuItem::with_id(
        app,
        "toggle_enabled",
        "Enabled",
        true,
        crate::hook::is_hook_enabled(),
        None::<&str>,
    )?;
    let autostart_i = CheckMenuItem::with_id(
        app,
        "autostart",
        "Start with Windows",
        true,
        autostart_enabled,
        None::<&str>,
    )?;
    let reload_i = MenuItem::with_id(app, "reload", "Reload config", true, None::<&str>)?;
    let open_config_i =
        MenuItem::with_id(app, "open_config", "Open config folder", true, None::<&str>)?;
    let quit_i = MenuItem::with_id(app, "quit", "Quit Orbit", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &show_i,
            &enabled_i,
            &autostart_i,
            &reload_i,
            &open_config_i,
            &quit_i,
        ],
    )?;
    let autostart_i = autostart_i.clone();
    let enabled_i = enabled_i.clone();

    let _tray = TrayIconBuilder::new()
        .icon(load_tray_icon())
        .icon_as_template(false)
        .tooltip("Orbit — Radial Command Wheel")
        .show_menu_on_left_click(false)
        .menu(&menu)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "show" => {
                show_main_window(app);
            }
            "toggle_enabled" => {
                let next = crate::hook::toggle_hook_enabled();
                let _ = enabled_i.set_checked(next);
                info!("Orbit {}", if next { "enabled" } else { "paused" });
            }
            "autostart" => {
                let autolaunch = app.autolaunch();
                match autolaunch.is_enabled() {
                    Ok(enabled) => {
                        let next_state = !enabled;
                        let result = if next_state {
                            autolaunch.enable()
                        } else {
                            autolaunch.disable()
                        };

                        match result {
                            Ok(()) => {
                                let _ = autostart_i.set_checked(next_state);
                                info!(
                                    "Autostart {}",
                                    if next_state { "enabled" } else { "disabled" }
                                );
                            }
                            Err(e) => {
                                error!("Failed to toggle autostart: {}", e);
                            }
                        }
                    }
                    Err(e) => {
                        error!("Failed to read autostart state: {}", e);
                    }
                }
            }
            "reload" => {
                info!("Reload config requested from tray");
                let new_config = crate::config::load_or_create_config();
                // Apply trigger config BEFORE updating state so hook uses new settings
                crate::hook::apply_trigger_config(&new_config);
                let state = app.state::<std::sync::Mutex<crate::config::AppConfig>>();
                match state.lock() {
                    Ok(mut lock) => {
                        *lock = new_config;
                        if let Some(overlay_window) = app.get_webview_window("overlay") {
                            crate::overlay::reload_overlay_config(&overlay_window, &lock);
                        }
                        info!("Config reloaded and trigger config applied successfully");
                    }
                    Err(_) => {
                        error!("Failed to acquire config state lock");
                    }
                };
            }
            "open_config" => {
                info!("Open config folder requested from tray");
                if let Some(config_path) = crate::app::get_orbit_dir() {
                    if let Err(e) = app
                        .opener()
                        .open_path(config_path.to_string_lossy(), None::<&str>)
                    {
                        error!("Failed to open config folder: {}", e);
                    }
                }
            }
            "quit" => {
                info!("Quit requested from tray");
                crate::hook::stop_hook();
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| match event {
            tauri::tray::TrayIconEvent::Click {
                button: tauri::tray::MouseButton::Left,
                button_state: tauri::tray::MouseButtonState::Up,
                ..
            } => {
                show_main_window(tray.app_handle());
            }
            tauri::tray::TrayIconEvent::DoubleClick {
                button: tauri::tray::MouseButton::Left,
                ..
            } => {
                show_main_window(tray.app_handle());
            }
            _ => {}
        })
        .build(app)?;

    Ok(())
}
