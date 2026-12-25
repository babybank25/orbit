use super::model::{ActionConfig, AppConfig};
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ConfigError {
    #[error("Invalid schema version, expected 1")]
    InvalidSchemaVersion,
    #[error("Invalid hold_ms, must be between 50 and 2000")]
    InvalidHoldMs,
    #[error("Invalid deadzone_px, must be between 0 and 200")]
    InvalidDeadzonePx,
    #[error("Invalid radius_px, must be between 40 and 300")]
    InvalidRadiusPx,
    #[error("Invalid items count, must be 4 or 8")]
    InvalidItemsCount,
    #[error("Action label cannot be empty")]
    EmptyActionLabel,
    #[error("Action value cannot be empty")]
    EmptyActionValue,
    #[error("Shortcut cannot be empty")]
    EmptyShortcut,
    #[error("Shortcut must include a modifier")]
    ShortcutMissingModifier,
    #[error("Shortcut uses a reserved system combination")]
    ReservedShortcut,
    #[error("Shortcut key is not supported")]
    UnsupportedShortcutKey,
    #[error("Hotkey action value is not supported")]
    InvalidActionHotkey,
    #[error("Invalid animation_speed, must be off, fast, normal, or slow")]
    InvalidAnimationSpeed,
    #[error("Profile name cannot be empty")]
    EmptyProfileName,
    #[error("A group cannot contain another group")]
    NestedGroup,
    #[error("A multi-step action needs 1 to 10 steps")]
    InvalidStepCount,
    #[error("A step cannot be a group or another multi-step action")]
    InvalidStep,
}

pub const MAX_SEQUENCE_STEPS: usize = 10;

const RESERVED_SHORTCUTS: &[&str] = &["ctrl+alt+delete", "alt+tab", "win+l", "ctrl+shift+esc"];
const DISALLOWED_PLAIN_KEYS: &[&str] = &["a", "space", "enter", "tab"];

fn validate_activation_shortcut(raw: &str) -> Result<(), ConfigError> {
    let normalized = raw
        .split('+')
        .map(|part| part.trim().to_ascii_lowercase())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>();
    if normalized.is_empty() {
        return Err(ConfigError::EmptyShortcut);
    }

    let joined = normalized.join("+");
    if RESERVED_SHORTCUTS.contains(&joined.as_str()) {
        return Err(ConfigError::ReservedShortcut);
    }

    let mut has_modifier = false;
    let mut key: Option<&str> = None;
    for token in &normalized {
        match token.as_str() {
            "ctrl" | "alt" | "shift" => has_modifier = true,
            "win" | "meta" => return Err(ConfigError::ReservedShortcut),
            other => {
                if key.is_some() {
                    return Err(ConfigError::UnsupportedShortcutKey);
                }
                key = Some(other);
            }
        }
    }

    let key = key.ok_or(ConfigError::UnsupportedShortcutKey)?;
    if !has_modifier {
        if DISALLOWED_PLAIN_KEYS.contains(&key) {
            return Err(ConfigError::ShortcutMissingModifier);
        }
        return Err(ConfigError::ShortcutMissingModifier);
    }

    if key.len() == 1 && key.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Ok(());
    }

    match key {
        "space" | "tab" | "enter" | "escape" | "esc" | "backspace" | "delete" | "left"
        | "right" | "up" | "down" | "home" | "end" | "pageup" | "pagedown" | "insert" | "f1"
        | "f2" | "f3" | "f4" | "f5" | "f6" | "f7" | "f8" | "f9" | "f10" | "f11" | "f12" => Ok(()),
        _ => Err(ConfigError::UnsupportedShortcutKey),
    }
}

/// An action placed on a wheel slot.
fn validate_action(action: &ActionConfig) -> Result<(), ConfigError> {
    if action.label().trim().is_empty() {
        return Err(ConfigError::EmptyActionLabel);
    }
    match action {
        ActionConfig::Group { actions, .. } => {
            for nested in actions.values() {
                if matches!(nested, ActionConfig::Group { .. }) {
                    return Err(ConfigError::NestedGroup);
                }
                validate_action(nested)?;
            }
            Ok(())
        }
        ActionConfig::Sequence { steps, .. } => {
            if steps.is_empty() || steps.len() > MAX_SEQUENCE_STEPS {
                return Err(ConfigError::InvalidStepCount);
            }
            steps.iter().try_for_each(validate_step)
        }
        single => validate_step(single),
    }
}

/// An action that does one thing: a plain slot or a step of a sequence.
fn validate_step(action: &ActionConfig) -> Result<(), ConfigError> {
    match action {
        ActionConfig::OpenUrl { value, .. }
        | ActionConfig::OpenApp { value, .. }
        | ActionConfig::OpenFolder { value, .. }
        | ActionConfig::PasteText { value, .. } => {
            if value.trim().is_empty() {
                return Err(ConfigError::EmptyActionValue);
            }
        }
        ActionConfig::Hotkey { value, .. } => {
            if value.trim().is_empty() {
                return Err(ConfigError::EmptyActionValue);
            }
            crate::runner::validate_hotkey_value(value)
                .map_err(|_| ConfigError::InvalidActionHotkey)?;
        }
        ActionConfig::System { .. } => {}
        ActionConfig::Sequence { .. } | ActionConfig::Group { .. } => {
            return Err(ConfigError::InvalidStep);
        }
    }
    Ok(())
}

pub fn validate_config(config: &AppConfig) -> Result<(), ConfigError> {
    if config.schema_version != 1 {
        return Err(ConfigError::InvalidSchemaVersion);
    }
    if config.trigger.hold_ms < 50 || config.trigger.hold_ms > 2000 {
        return Err(ConfigError::InvalidHoldMs);
    }
    if config.trigger.deadzone_px < 0.0 || config.trigger.deadzone_px > 200.0 {
        return Err(ConfigError::InvalidDeadzonePx);
    }
    if config.overlay.radius_px < 40.0 || config.overlay.radius_px > 300.0 {
        return Err(ConfigError::InvalidRadiusPx);
    }
    if config.overlay.items != 4 && config.overlay.items != 8 {
        return Err(ConfigError::InvalidItemsCount);
    }
    let valid_speeds = ["off", "fast", "normal", "slow"];
    if !valid_speeds.contains(&config.overlay.animation_speed.as_str()) {
        return Err(ConfigError::InvalidAnimationSpeed);
    }
    validate_activation_shortcut(&config.activation_shortcut)?;

    for action in config.actions.values() {
        validate_action(action)?;
    }

    // Per-application profiles use the same action validation rules.
    for profile in &config.profiles {
        if profile.name.trim().is_empty() {
            return Err(ConfigError::EmptyProfileName);
        }
        for action in profile.actions.values() {
            validate_action(action)?;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::defaults::default_config;
    use crate::config::model::ActionConfig;

    fn config_with(json: &str) -> AppConfig {
        let mut config = default_config();
        config.actions.insert(
            crate::config::model::Direction::Up,
            serde_json::from_str(json).expect("valid action JSON"),
        );
        config
    }

    #[test]
    fn accepts_groups_sequences_and_system_commands() {
        for json in [
            r#"{"type":"system","label":"Louder","value":"volume_up"}"#,
            r#"{"type":"sequence","label":"Work","steps":[{"type":"open_app","value":"wt.exe"},{"type":"system","value":"volume_mute"}]}"#,
            r#"{"type":"group","label":"Dev","actions":{"left":{"type":"open_app","label":"Term","value":"wt.exe"}}}"#,
            r#"{"type":"group","label":"Empty","actions":{}}"#,
        ] {
            assert!(validate_config(&config_with(json)).is_ok(), "{json}");
        }
    }

    #[test]
    fn rejects_misplaced_or_invalid_nested_actions() {
        let step = r#"{"type":"open_app","value":"wt.exe"}"#;
        let eleven = vec![step; 11].join(",");
        for json in [
            r#"{"type":"group","label":"A","actions":{"up":{"type":"group","label":"B","actions":{}}}}"#.to_string(),
            r#"{"type":"group","label":"A","actions":{"up":{"type":"open_app","value":"wt.exe"}}}"#.to_string(),
            r#"{"type":"sequence","label":"S","steps":[]}"#.to_string(),
            r#"{"type":"sequence","label":"S","steps":[{"type":"group","label":"B","actions":{}}]}"#.to_string(),
            r#"{"type":"sequence","label":"S","steps":[{"type":"hotkey","value":"ctrl+nope"}]}"#.to_string(),
            format!(r#"{{"type":"sequence","label":"S","steps":[{eleven}]}}"#),
        ] {
            assert!(validate_config(&config_with(&json)).is_err(), "{json}");
        }
    }

    #[test]
    fn accepts_default_config() {
        let config = default_config();
        assert!(validate_config(&config).is_ok());
    }

    #[test]
    fn rejects_invalid_items_count() {
        let mut config = default_config();
        config.overlay.items = 6;

        let error = validate_config(&config).unwrap_err();

        assert!(matches!(error, ConfigError::InvalidItemsCount));
    }

    #[test]
    fn rejects_empty_action_label() {
        let mut config = default_config();
        config.actions.insert(
            crate::config::model::Direction::Up,
            ActionConfig::OpenUrl {
                label: "   ".to_string(),
                value: "https://chatgpt.com".to_string(),
            },
        );

        let error = validate_config(&config).unwrap_err();

        assert!(matches!(error, ConfigError::EmptyActionLabel));
    }

    #[test]
    fn rejects_empty_action_value() {
        let mut config = default_config();
        config.actions.insert(
            crate::config::model::Direction::Up,
            ActionConfig::OpenUrl {
                label: "ChatGPT".to_string(),
                value: "   ".to_string(),
            },
        );

        let error = validate_config(&config).unwrap_err();

        assert!(matches!(error, ConfigError::EmptyActionValue));
    }

    #[test]
    fn rejects_invalid_hotkey_action_value() {
        let mut config = default_config();
        config.actions.insert(
            crate::config::model::Direction::Up,
            ActionConfig::Hotkey {
                label: "Broken hotkey".to_string(),
                value: "ctrl+invalidkey".to_string(),
            },
        );

        assert!(matches!(
            validate_config(&config).unwrap_err(),
            ConfigError::InvalidActionHotkey
        ));
    }

    #[test]
    fn accepts_supported_navigation_hotkey_action_value() {
        let mut config = default_config();
        config.actions.insert(
            crate::config::model::Direction::Up,
            ActionConfig::Hotkey {
                label: "Jump home".to_string(),
                value: "ctrl+home".to_string(),
            },
        );

        assert!(validate_config(&config).is_ok());
    }

    #[test]
    fn rejects_profile_with_empty_name() {
        let mut config = default_config();
        config.profiles.push(crate::config::model::AppProfile {
            name: "  ".to_string(),
            match_apps: vec!["code.exe".to_string()],
            actions: std::collections::HashMap::new(),
        });

        assert!(matches!(
            validate_config(&config).unwrap_err(),
            ConfigError::EmptyProfileName
        ));
    }

    #[test]
    fn validates_profile_action_values() {
        let mut config = default_config();
        let mut actions = std::collections::HashMap::new();
        actions.insert(
            crate::config::model::Direction::Up,
            ActionConfig::Hotkey {
                label: "Broken".to_string(),
                value: "ctrl+invalidkey".to_string(),
            },
        );
        config.profiles.push(crate::config::model::AppProfile {
            name: "Editor".to_string(),
            match_apps: vec!["code.exe".to_string()],
            actions,
        });

        assert!(matches!(
            validate_config(&config).unwrap_err(),
            ConfigError::InvalidActionHotkey
        ));
    }

    #[test]
    fn accepts_valid_profile() {
        let mut config = default_config();
        let mut actions = std::collections::HashMap::new();
        actions.insert(
            crate::config::model::Direction::Up,
            ActionConfig::OpenUrl {
                label: "Docs".to_string(),
                value: "https://docs.rs".to_string(),
            },
        );
        config.profiles.push(crate::config::model::AppProfile {
            name: "Editor".to_string(),
            match_apps: vec!["code.exe".to_string()],
            actions,
        });

        assert!(validate_config(&config).is_ok());
    }

    #[test]
    fn test_shortcut_validation() {
        let mut config = default_config();

        // Valid shortcuts
        config.activation_shortcut = "ctrl+space".to_string();
        assert!(validate_config(&config).is_ok());

        config.activation_shortcut = "ctrl+shift+f12".to_string();
        assert!(validate_config(&config).is_ok());

        config.activation_shortcut = "ctrl+a".to_string();
        assert!(validate_config(&config).is_ok());

        // Empty shortcut
        config.activation_shortcut = "".to_string();
        assert!(matches!(
            validate_config(&config).unwrap_err(),
            ConfigError::EmptyShortcut
        ));

        // Reserved shortcuts
        config.activation_shortcut = "ctrl+alt+delete".to_string();
        assert!(matches!(
            validate_config(&config).unwrap_err(),
            ConfigError::ReservedShortcut
        ));

        config.activation_shortcut = "win+a".to_string();
        assert!(matches!(
            validate_config(&config).unwrap_err(),
            ConfigError::ReservedShortcut
        ));

        // Missing modifier
        config.activation_shortcut = "a".to_string();
        assert!(matches!(
            validate_config(&config).unwrap_err(),
            ConfigError::ShortcutMissingModifier
        ));

        // Unsupported shortcut key
        config.activation_shortcut = "ctrl+invalidkey".to_string();
        assert!(matches!(
            validate_config(&config).unwrap_err(),
            ConfigError::UnsupportedShortcutKey
        ));
    }
}
