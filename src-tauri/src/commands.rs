// AppConfig is Serialize+Deserialize via its own derive; no extra imports needed here
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State};
use tracing::info;

use crate::app::get_orbit_dir;
use crate::config::AppConfig;

fn serialize_validated_config(config: &AppConfig) -> Result<String, String> {
    crate::config::validate::validate_config(config)
        .map_err(|e| format!("Validation error: {}", e))?;
    serde_json::to_string_pretty(config).map_err(|e| format!("Serialization error: {}", e))
}

fn write_validated_config(path: &std::path::Path, config: &AppConfig) -> Result<(), String> {
    let json = serialize_validated_config(config)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Create dir error: {}", e))?;
    }
    let temp_path = path.with_extension("tmp");
    std::fs::write(&temp_path, &json).map_err(|e| format!("Write error: {}", e))?;
    std::fs::rename(&temp_path, path).map_err(|e| format!("Rename error: {}", e))
}

#[tauri::command]
pub fn get_config(state: State<Mutex<AppConfig>>) -> AppConfig {
    match state.lock() {
        Ok(config) => config.clone(),
        Err(_) => {
            tracing::error!("Failed to lock app config state in get_config");
            crate::config::defaults::default_config()
        }
    }
}

/// Raw open_url or open_app value -> cached real icon path (may be empty while fetching).
#[tauri::command]
pub fn get_site_icons(
    state: State<Mutex<AppConfig>>,
) -> std::collections::HashMap<String, String> {
    let (Ok(config), Some(dir)) = (state.lock(), crate::link_preview::previews_dir()) else {
        return Default::default();
    };
    crate::link_preview::icon_paths(&config, &dir)
}

#[tauri::command]
pub fn save_config(
    new_config: AppConfig,
    state: State<Mutex<AppConfig>>,
    app: AppHandle,
) -> Result<(), String> {
    // Write to disk
    if let Some(orbit_dir) = get_orbit_dir() {
        let config_path = orbit_dir.join("config.json");
        write_validated_config(&config_path, &new_config)?;
        info!("Config saved to {:?}", config_path);
    } else {
        return Err("Could not determine Orbit config directory".to_string());
    }

    // Update in-memory state
    let mut lock = state.lock().map_err(|_| "Lock poisoned".to_string())?;
    *lock = new_config;
    crate::hook::apply_trigger_config(&lock);
    crate::link_preview::refresh_in_background(&lock);
    if let Some(overlay_window) = app.get_webview_window("overlay") {
        crate::overlay::reload_overlay_config(&overlay_window, &lock);
    }
    info!("Config updated in state");
    Ok(())
}

#[tauri::command]
pub fn open_config_path() -> Result<(), String> {
    if let Some(orbit_dir) = get_orbit_dir() {
        open::that(orbit_dir).map_err(|e| format!("Open error: {}", e))?;
    }
    Ok(())
}

/// Read-only: list currently-running apps that have a visible window, for the
/// settings "pick app" UI. Does not affect any trigger/overlay behavior.
#[tauri::command]
pub fn list_running_apps() -> Vec<crate::apps::RunningApp> {
    crate::apps::list_running_apps()
}

#[derive(serde::Serialize, Clone)]
pub struct SystemStatus {
    pub hook_active: bool,
    pub hook_enabled: bool,
    pub action_count: usize,
    pub activation_summary: String,
    pub overlay_items: u8,
    pub radius_px: f64,
    pub show_labels: bool,
    pub animation_speed: String,
    pub hover_effects: bool,
}

fn build_system_status(config: &crate::config::AppConfig, hook_active: bool) -> SystemStatus {
    SystemStatus {
        hook_active,
        hook_enabled: crate::hook::is_hook_enabled(),
        action_count: config.actions.len(),
        activation_summary: format_activation_summary(config),
        overlay_items: config.overlay.items,
        radius_px: config.overlay.radius_px,
        show_labels: config.overlay.show_labels,
        animation_speed: config.overlay.animation_speed.clone(),
        hover_effects: config.overlay.hover_effects,
    }
}

fn format_activation_summary(config: &crate::config::AppConfig) -> String {
    match config.activation_trigger_type {
        crate::config::ActivationTriggerType::MouseCombo => match config.activation_mouse_combo {
            crate::config::ActivationMouseCombo::LeftRightClick => {
                "Left Click + Right Click".to_string()
            }
            crate::config::ActivationMouseCombo::MiddleMouse => "Middle Mouse".to_string(),
            crate::config::ActivationMouseCombo::MouseButton4 => "Mouse Button 4".to_string(),
            crate::config::ActivationMouseCombo::MouseButton5 => "Mouse Button 5".to_string(),
            crate::config::ActivationMouseCombo::DoubleRightClick => {
                "Double Right Click".to_string()
            }
        },
        crate::config::ActivationTriggerType::KeyboardShortcut => {
            config.activation_shortcut.clone()
        }
        crate::config::ActivationTriggerType::ModifierMouse => {
            let modifier = match config.activation_modifier_mouse.modifier {
                crate::config::ActivationModifierKey::Ctrl => "Ctrl",
                crate::config::ActivationModifierKey::Alt => "Alt",
                crate::config::ActivationModifierKey::Shift => "Shift",
            };
            let button = match config.activation_modifier_mouse.mouse_button {
                crate::config::ActivationMouseButton::LeftClick => "Left Click",
                crate::config::ActivationMouseButton::RightClick => "Right Click",
                crate::config::ActivationMouseButton::MiddleClick => "Middle Click",
                crate::config::ActivationMouseButton::MouseButton4 => "Mouse Button 4",
                crate::config::ActivationMouseButton::MouseButton5 => "Mouse Button 5",
            };
            format!("{} + {}", modifier, button)
        }
    }
}

#[tauri::command]
pub fn get_system_status(state: State<Mutex<AppConfig>>) -> SystemStatus {
    match state.lock() {
        Ok(config) => build_system_status(&config, crate::hook::is_hook_active()),
        Err(_) => SystemStatus {
            hook_active: false,
            hook_enabled: true,
            action_count: 0,
            activation_summary: "Unknown".to_string(),
            overlay_items: 0,
            radius_px: 0.0,
            show_labels: false,
            animation_speed: "fast".to_string(),
            hover_effects: true,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_config_path() -> PathBuf {
        let unique = format!(
            "orbit-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system time before unix epoch")
                .as_nanos()
        );
        std::env::temp_dir()
            .join(unique)
            .join("nested")
            .join("config.json")
    }

    #[test]
    fn rejects_invalid_config_before_serializing() {
        let mut config = crate::config::defaults::default_config();
        config.trigger.hold_ms = 10;

        let error = serialize_validated_config(&config).unwrap_err();

        assert!(error.contains("Validation error"));
    }

    #[test]
    fn write_validated_config_creates_parent_directory() {
        let config = crate::config::defaults::default_config();
        let config_path = temp_config_path();
        if let Some(root) = config_path.parent().and_then(|p| p.parent()) {
            let _ = std::fs::remove_dir_all(root);
        }

        write_validated_config(&config_path, &config).expect("config write should succeed");

        let written = std::fs::read_to_string(&config_path).expect("config file should exist");
        assert!(written.contains("\"schema_version\": 1"));

        if let Some(root) = config_path.parent().and_then(|p| p.parent()) {
            let _ = std::fs::remove_dir_all(root);
        }
    }

    #[test]
    fn system_status_uses_runtime_hook_state() {
        let config = crate::config::defaults::default_config();

        let active = build_system_status(&config, true);
        let inactive = build_system_status(&config, false);

        assert!(active.hook_active);
        assert!(!inactive.hook_active);
        assert_eq!(active.action_count, config.actions.len());
        assert_eq!(inactive.action_count, config.actions.len());
    }
}
