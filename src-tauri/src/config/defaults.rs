use super::model::{
    ActionConfig, ActivationModifierKey, ActivationModifierMouse, ActivationMouseButton,
    ActivationMouseCombo, ActivationTriggerType, AppConfig, Direction, OverlayConfig,
    TriggerConfig, TriggerType,
};
use std::collections::HashMap;

pub fn default_config() -> AppConfig {
    let mut actions = HashMap::new();
    actions.insert(
        Direction::Up,
        ActionConfig::OpenUrl {
            label: "ChatGPT".to_string(),
            value: "https://chatgpt.com".to_string(),
        },
    );
    actions.insert(
        Direction::Right,
        ActionConfig::Hotkey {
            label: "Copy".to_string(),
            value: "ctrl+c".to_string(),
        },
    );
    actions.insert(
        Direction::Down,
        ActionConfig::PasteText {
            label: "Email".to_string(),
            value: "name@example.com".to_string(),
        },
    );
    actions.insert(
        Direction::Left,
        ActionConfig::OpenApp {
            label: "Terminal".to_string(),
            value: "wt.exe".to_string(),
        },
    );

    AppConfig {
        schema_version: 1,
        trigger: TriggerConfig {
            trigger_type: TriggerType::HoldToOpen,
            hold_ms: 180,
            deadzone_px: 24.0,
        },
        activation_trigger_type: ActivationTriggerType::MouseCombo,
        activation_shortcut: "ctrl+space".to_string(),
        activation_mouse_combo: ActivationMouseCombo::LeftRightClick,
        activation_modifier_mouse: ActivationModifierMouse {
            modifier: ActivationModifierKey::Ctrl,
            mouse_button: ActivationMouseButton::RightClick,
        },
        overlay: OverlayConfig {
            items: 8,
            radius_px: 96.0,
            show_labels: true,
            theme: "dark".to_string(),
            animation_speed: "fast".to_string(),
            hover_effects: true,
        },
        actions,
        disabled_apps: vec![
            "valorant.exe".to_string(),
            "cs2.exe".to_string(),
            "blender.exe".to_string(),
        ],
        profiles: Vec::new(),
    }
}
