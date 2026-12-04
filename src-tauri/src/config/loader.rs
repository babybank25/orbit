use super::defaults::default_config;
use super::model::AppConfig;
use super::validate::validate_config;
use crate::app;
use std::fs;
use std::path::Path;
use tracing::{error, info};

fn persist_config(path: &Path, config: &AppConfig) {
    if let Some(parent) = path.parent() {
        if let Err(e) = fs::create_dir_all(parent) {
            error!("Failed to create config directory {:?}: {}", parent, e);
            return;
        }
    }

    match serde_json::to_string_pretty(config) {
        Ok(json) => {
            let temp_path = path.with_extension("tmp");
            if let Err(e) = fs::write(&temp_path, &json) {
                error!("Failed to write config to {:?}: {}", temp_path, e);
                return;
            }
            if let Err(e) = fs::rename(&temp_path, path) {
                error!("Failed to rename config {:?} to {:?}: {}", temp_path, path, e);
            }
        }
        Err(e) => error!("Failed to serialize config for {:?}: {}", path, e),
    }
}

fn load_config_from_path(config_path: &Path) -> AppConfig {
    if config_path.exists() {
        match fs::read_to_string(config_path) {
            Ok(content) => match serde_json::from_str::<AppConfig>(&content) {
                Ok(config) => {
                    if let Err(e) = validate_config(&config) {
                        error!(
                            "Config validation failed: {}. Preserving corrupt file and loading default config.",
                            e
                        );
                        let corrupt_path = config_path.with_extension("corrupt.json");
                        let _ = fs::copy(config_path, &corrupt_path);
                        let default_cfg = default_config();
                        persist_config(config_path, &default_cfg);
                        default_cfg
                    } else {
                        info!("Loaded config from {:?}", config_path);
                        config
                    }
                }
                Err(e) => {
                    error!(
                        "Failed to parse config: {}. Preserving corrupt file and loading default config.",
                        e
                    );
                    let corrupt_path = config_path.with_extension("corrupt.json");
                    let _ = fs::copy(config_path, &corrupt_path);
                    let default_cfg = default_config();
                    persist_config(config_path, &default_cfg);
                    default_cfg
                }
            },
            Err(e) => {
                error!(
                    "Failed to read config file: {}. Rewriting default config.",
                    e
                );
                let default_cfg = default_config();
                persist_config(config_path, &default_cfg);
                default_cfg
            }
        }
    } else {
        let default_cfg = default_config();
        persist_config(config_path, &default_cfg);
        info!("Created default config at {:?}", config_path);
        default_cfg
    }
}

pub fn load_or_create_config() -> AppConfig {
    let config_path = match app::get_config_path() {
        Some(path) => path,
        None => {
            error!("Could not determine config path, using default config");
            return default_config();
        }
    };
    info!("Config path: {:?}", config_path);
    load_config_from_path(&config_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn trigger_type_toggle_round_trips() {
        let trigger: crate::config::TriggerConfig = serde_json::from_str(
            r#"{ "trigger_type": "toggle", "hold_ms": 180, "deadzone_px": 24.0 }"#,
        )
        .expect("toggle must parse");
        assert_eq!(trigger.trigger_type, crate::config::TriggerType::Toggle);
        assert!(serde_json::to_string(&trigger).unwrap().contains(r#""trigger_type":"toggle""#));
    }

    fn temp_config_path() -> PathBuf {
        let unique = format!(
            "orbit-loader-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system time before unix epoch")
                .as_nanos()
        );
        std::env::temp_dir()
            .join(unique)
            .join("config")
            .join("config.json")
    }

    fn cleanup(config_path: &Path) {
        if let Some(root) = config_path.parent().and_then(|p| p.parent()) {
            let _ = fs::remove_dir_all(root);
        }
    }

    #[test]
    fn creates_default_config_when_missing() {
        let config_path = temp_config_path();
        cleanup(&config_path);

        let config = load_config_from_path(&config_path);
        let written = fs::read_to_string(&config_path).expect("config should be written");

        assert_eq!(config.schema_version, 1);
        assert!(written.contains("\"schema_version\": 1"));

        cleanup(&config_path);
    }

    #[test]
    fn rewrites_invalid_json_with_default_config() {
        let config_path = temp_config_path();
        cleanup(&config_path);
        if let Some(parent) = config_path.parent() {
            fs::create_dir_all(parent).expect("config dir should be created");
        }
        fs::write(&config_path, "{ invalid json").expect("invalid config should be written");

        let config = load_config_from_path(&config_path);
        let written = fs::read_to_string(&config_path).expect("default config should be written");

        assert_eq!(config.schema_version, 1);
        assert!(written.contains("\"schema_version\": 1"));

        let corrupt_path = config_path.with_extension("corrupt.json");
        assert!(corrupt_path.exists(), "corrupt backup should be created");
        let corrupt_content = fs::read_to_string(&corrupt_path).expect("corrupt content");
        assert_eq!(corrupt_content, "{ invalid json");

        cleanup(&config_path);
    }

    #[test]
    fn rewrites_invalid_schema_config_with_default_config() {
        let config_path = temp_config_path();
        cleanup(&config_path);
        let mut invalid = default_config();
        invalid.schema_version = 99;
        persist_config(&config_path, &invalid);

        let config = load_config_from_path(&config_path);
        let written = fs::read_to_string(&config_path).expect("rewritten config should exist");

        assert_eq!(config.schema_version, 1);
        assert!(written.contains("\"schema_version\": 1"));

        let corrupt_path = config_path.with_extension("corrupt.json");
        assert!(corrupt_path.exists(), "corrupt backup should be created on schema validation failure");
        let corrupt_content = fs::read_to_string(&corrupt_path).expect("corrupt content");
        assert!(corrupt_content.contains("\"schema_version\": 99"));

        cleanup(&config_path);
    }

    #[test]
    fn preserves_user_actions_when_migrating_missing_overlay_fields() {
        let config_path = temp_config_path();
        cleanup(&config_path);
        if let Some(parent) = config_path.parent() {
            fs::create_dir_all(parent).expect("config dir should be created");
        }
        fs::write(
            &config_path,
            r#"{
  "schema_version": 1,
  "trigger": {
    "trigger_type": "hold_to_open",
    "hold_ms": 180,
    "deadzone_px": 24.0
  },
  "activation_trigger_type": "mouse_combo",
  "activation_shortcut": "ctrl+space",
  "activation_mouse_combo": "left_right_click",
  "activation_modifier_mouse": {
    "modifier": "ctrl",
    "mouse_button": "right_click"
  },
  "overlay": {
    "items": 8,
    "radius_px": 96.0,
    "show_labels": true,
    "theme": "dark"
  },
  "actions": {},
  "disabled_apps": []
}"#,
        )
        .expect("legacy config should be written");

        let config = load_config_from_path(&config_path);

        assert!(config.actions.is_empty());
        assert_eq!(config.overlay.animation_speed, "fast");
        assert!(config.overlay.hover_effects);
        // Legacy config without a `profiles` field must load with empty profiles,
        // never crash, and never inject default profiles.
        assert!(config.profiles.is_empty());

        cleanup(&config_path);
    }

    #[test]
    fn preserves_user_profiles_when_present() {
        let config_path = temp_config_path();
        cleanup(&config_path);
        if let Some(parent) = config_path.parent() {
            fs::create_dir_all(parent).expect("config dir should be created");
        }
        fs::write(
            &config_path,
            r#"{
  "schema_version": 1,
  "trigger": { "trigger_type": "hold_to_open", "hold_ms": 180, "deadzone_px": 24.0 },
  "activation_trigger_type": "mouse_combo",
  "activation_shortcut": "ctrl+space",
  "activation_mouse_combo": "left_right_click",
  "activation_modifier_mouse": { "modifier": "ctrl", "mouse_button": "right_click" },
  "overlay": { "items": 8, "radius_px": 96.0, "show_labels": true, "theme": "dark", "animation_speed": "fast", "hover_effects": true },
  "actions": {},
  "disabled_apps": [],
  "profiles": [
    { "name": "Editor", "match_apps": ["code.exe"], "actions": { "up": { "type": "open_url", "label": "Docs", "value": "https://docs.rs" } } }
  ]
}"#,
        )
        .expect("config with profile should be written");

        let config = load_config_from_path(&config_path);
        assert_eq!(config.profiles.len(), 1);
        assert_eq!(config.profiles[0].name, "Editor");
        assert_eq!(config.profiles[0].match_apps, vec!["code.exe".to_string()]);
        assert!(config.profiles[0].actions.contains_key(&crate::config::Direction::Up));

        cleanup(&config_path);
    }

    use proptest::prelude::*;

    #[test]
    fn tolerates_unknown_fields_without_crashing() {
        // A config that is valid but carries an extra field not present in the schema.
        let json = r#"{
  "schema_version": 1,
  "trigger": { "trigger_type": "hold_to_open", "hold_ms": 180, "deadzone_px": 24.0 },
  "activation_trigger_type": "mouse_combo",
  "activation_shortcut": "ctrl+space",
  "activation_mouse_combo": "left_right_click",
  "activation_modifier_mouse": { "modifier": "ctrl", "mouse_button": "right_click" },
  "overlay": { "items": 8, "radius_px": 96.0, "show_labels": true, "theme": "dark" },
  "actions": {},
  "disabled_apps": [],
  "some_future_field": { "nested": 123 }
}"#;

        let parsed: AppConfig =
            serde_json::from_str(json).expect("unknown fields must be tolerated");
        assert_eq!(parsed.schema_version, 1);
        assert_eq!(parsed.overlay.items, 8);
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(200))]

        // Feature: orbit-stabilization, Property 6 Configuration round-trip equality
        #[test]
        fn prop_config_round_trip(
            hold in 50u64..2_000,
            deadzone in 0.0f64..200.0,
            radius in 40.0f64..300.0,
            four in any::<bool>(),
            show_labels in any::<bool>(),
            hover in any::<bool>(),
            empty_actions in any::<bool>(),
        ) {
            let mut config = default_config();
            config.trigger.hold_ms = hold;
            config.trigger.deadzone_px = deadzone;
            config.overlay.radius_px = radius;
            config.overlay.items = if four { 4 } else { 8 };
            config.overlay.show_labels = show_labels;
            config.overlay.hover_effects = hover;
            if empty_actions {
                config.actions.clear();
            }

            let json1 = serde_json::to_string(&config).expect("serialize");
            let parsed: AppConfig = serde_json::from_str(&json1).expect("deserialize");
            let json2 = serde_json::to_string(&parsed).expect("reserialize");

            // Compare as JSON Values so HashMap key ordering does not affect equality.
            let v1: serde_json::Value = serde_json::from_str(&json1).unwrap();
            let v2: serde_json::Value = serde_json::from_str(&json2).unwrap();
            prop_assert_eq!(v1, v2);
        }
    }
}
