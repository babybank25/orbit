use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AppConfig {
    pub schema_version: u32,
    pub trigger: TriggerConfig,
    pub activation_trigger_type: ActivationTriggerType,
    pub activation_shortcut: String,
    pub activation_mouse_combo: ActivationMouseCombo,
    pub activation_modifier_mouse: ActivationModifierMouse,
    pub overlay: OverlayConfig,
    pub actions: HashMap<Direction, ActionConfig>,
    pub disabled_apps: Vec<String>,
    /// Optional per-application action overrides. When the foreground executable
    /// matches a profile's `match_apps`, that profile's actions replace the global
    /// `actions` for that activation. Defaults to empty for backward compatibility.
    #[serde(default)]
    pub profiles: Vec<AppProfile>,
}

/// An application-specific action set. If the foreground executable matches any
/// entry in `match_apps` (case-insensitive), `actions` is used instead of the
/// global action set for that activation.
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct AppProfile {
    pub name: String,
    pub match_apps: Vec<String>,
    pub actions: HashMap<Direction, ActionConfig>,
}

impl AppConfig {
    /// Resolve which action set applies for the given foreground executable.
    /// Returns the first matching profile's actions, otherwise the global actions.
    /// Behavior is identical to the pre-profiles build whenever no profile matches.
    pub fn resolve_actions(&self, foreground_exe: Option<&str>) -> HashMap<Direction, ActionConfig> {
        if let Some(exe) = foreground_exe {
            for profile in &self.profiles {
                if profile
                    .match_apps
                    .iter()
                    .any(|app| app.eq_ignore_ascii_case(exe))
                {
                    return profile.actions.clone();
                }
            }
        }
        self.actions.clone()
    }

    /// Every action of the default set and all profiles, nested ones included.
    pub fn all_actions(&self) -> impl Iterator<Item = &ActionConfig> {
        self.actions
            .values()
            .chain(self.profiles.iter().flat_map(|p| p.actions.values()))
            .flat_map(ActionConfig::flatten)
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct TriggerConfig {
    pub trigger_type: TriggerType,
    pub hold_ms: u64,
    pub deadzone_px: f64,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum TriggerType {
    HoldToOpen,
    /// Press opens and keeps the overlay; a left click on a slot executes it.
    Toggle,
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ActivationTriggerType {
    MouseCombo,
    KeyboardShortcut,
    ModifierMouse,
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ActivationMouseCombo {
    LeftRightClick,
    MiddleMouse,
    MouseButton4,
    MouseButton5,
    DoubleRightClick,
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ActivationModifierKey {
    Ctrl,
    Alt,
    Shift,
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ActivationMouseButton {
    LeftClick,
    RightClick,
    MiddleClick,
    MouseButton4,
    MouseButton5,
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
pub struct ActivationModifierMouse {
    pub modifier: ActivationModifierKey,
    pub mouse_button: ActivationMouseButton,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct OverlayConfig {
    pub items: u8, // usually 4 or 8
    pub radius_px: f64,
    pub show_labels: bool,
    pub theme: String,
    /// Controls animation timing: "off" | "fast" | "normal" | "slow"
    #[serde(default = "default_animation_speed")]
    pub animation_speed: String,
    /// Whether to show the circular disc hover effect on radial items
    #[serde(default = "default_hover_effects")]
    pub hover_effects: bool,
}

fn default_animation_speed() -> String {
    "fast".to_string()
}

fn default_hover_effects() -> bool {
    true
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Up,
    UpRight,
    Right,
    DownRight,
    Down,
    DownLeft,
    Left,
    UpLeft,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ActionConfig {
    // Labels default to empty because the steps of a Sequence have none;
    // validation still requires one on every wheel slot.
    OpenUrl {
        #[serde(default)]
        label: String,
        value: String,
    },
    OpenApp {
        #[serde(default)]
        label: String,
        value: String,
    },
    OpenFolder {
        #[serde(default)]
        label: String,
        value: String,
    },
    Hotkey {
        #[serde(default)]
        label: String,
        value: String,
    },
    PasteText {
        #[serde(default)]
        label: String,
        value: String,
    },
    System {
        #[serde(default)]
        label: String,
        value: SystemCommand,
    },
    /// Runs its steps in order.
    Sequence {
        label: String,
        steps: Vec<ActionConfig>,
    },
    /// Opens a second wheel with its own actions.
    Group {
        label: String,
        actions: HashMap<Direction, ActionConfig>,
    },
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SystemCommand {
    VolumeUp,
    VolumeDown,
    VolumeMute,
    MediaPlayPause,
    MediaNext,
    MediaPrevious,
    Screenshot,
    LockScreen,
}

impl SystemCommand {
    pub fn is_volume_step(self) -> bool {
        matches!(self, SystemCommand::VolumeUp | SystemCommand::VolumeDown)
    }

    /// Commands people press several times in a row.
    pub fn is_repeatable(self) -> bool {
        self.is_volume_step() || matches!(self, SystemCommand::MediaNext | SystemCommand::MediaPrevious)
    }
}

impl ActionConfig {
    pub fn label(&self) -> &str {
        match self {
            ActionConfig::OpenUrl { label, .. }
            | ActionConfig::OpenApp { label, .. }
            | ActionConfig::OpenFolder { label, .. }
            | ActionConfig::Hotkey { label, .. }
            | ActionConfig::PasteText { label, .. }
            | ActionConfig::System { label, .. }
            | ActionConfig::Sequence { label, .. }
            | ActionConfig::Group { label, .. } => label,
        }
    }

    /// This action, the steps of a sequence and the actions inside a group.
    pub fn flatten(&self) -> Vec<&ActionConfig> {
        let nested: Vec<&ActionConfig> = match self {
            ActionConfig::Sequence { steps, .. } => steps.iter().collect(),
            ActionConfig::Group { actions, .. } => actions.values().collect(),
            _ => Vec::new(),
        };
        std::iter::once(self)
            .chain(nested.into_iter().flat_map(ActionConfig::flatten))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::defaults::default_config;

    fn profile_with(name: &str, apps: &[&str], dir: Direction, label: &str) -> AppProfile {
        let mut actions = HashMap::new();
        actions.insert(
            dir,
            ActionConfig::OpenUrl {
                label: label.to_string(),
                value: "https://example.com".to_string(),
            },
        );
        AppProfile {
            name: name.to_string(),
            match_apps: apps.iter().map(|a| a.to_string()).collect(),
            actions,
        }
    }

    #[test]
    fn resolve_returns_global_when_no_profiles() {
        let config = default_config();
        let resolved = config.resolve_actions(Some("code.exe"));
        assert_eq!(resolved.len(), config.actions.len());
    }

    #[test]
    fn resolve_returns_global_when_exe_is_none() {
        let mut config = default_config();
        config
            .profiles
            .push(profile_with("Editor", &["code.exe"], Direction::Up, "Docs"));
        let resolved = config.resolve_actions(None);
        // No foreground exe → global actions.
        assert_eq!(resolved.len(), config.actions.len());
    }

    #[test]
    fn resolve_picks_matching_profile_case_insensitively() {
        let mut config = default_config();
        config
            .profiles
            .push(profile_with("Editor", &["Code.exe"], Direction::UpLeft, "Docs"));

        let resolved = config.resolve_actions(Some("code.exe"));
        assert_eq!(resolved.len(), 1);
        assert!(matches!(
            resolved.get(&Direction::UpLeft),
            Some(ActionConfig::OpenUrl { .. })
        ));
    }

    #[test]
    fn resolve_falls_back_to_global_for_unmatched_app() {
        let mut config = default_config();
        config
            .profiles
            .push(profile_with("Editor", &["code.exe"], Direction::Up, "Docs"));
        let resolved = config.resolve_actions(Some("notepad.exe"));
        assert_eq!(resolved.len(), config.actions.len());
    }

    #[test]
    fn resolve_uses_first_matching_profile() {
        let mut config = default_config();
        config
            .profiles
            .push(profile_with("First", &["app.exe"], Direction::Up, "First"));
        config
            .profiles
            .push(profile_with("Second", &["app.exe"], Direction::Down, "Second"));
        let resolved = config.resolve_actions(Some("app.exe"));
        assert!(resolved.contains_key(&Direction::Up));
        assert!(!resolved.contains_key(&Direction::Down));
    }
}
