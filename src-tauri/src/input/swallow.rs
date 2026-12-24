use super::mouse_event::MouseButton;

/// Remembers which presses the hook hid from other apps, so that a release is
/// hidden exactly when its press was. Hiding only one half leaves a key stuck
/// or hands the app behind Orbit a release it never saw pressed.
pub struct SwallowedInputs {
    buttons: u8,
    keys: [u64; 4],
}

impl SwallowedInputs {
    pub const fn new() -> Self {
        Self { buttons: 0, keys: [0; 4] }
    }

    pub fn is_key_swallowed(&self, vk: u32) -> bool {
        let (word, bit) = key_slot(vk);
        self.keys[word] & bit != 0
    }

    /// Returns whether to hide this button event. `block` is what the trigger
    /// logic wants for a press.
    pub fn on_button(&mut self, button: MouseButton, is_down: bool, block: bool) -> bool {
        let bit = 1 << button as u8;
        let was_swallowed = self.buttons & bit != 0;
        self.buttons &= !bit;
        if is_down && block {
            self.buttons |= bit;
        }
        if is_down { block } else { was_swallowed }
    }

    /// Returns whether to hide this key event. `known_down` means the system
    /// already saw the key pressed, so this down is an auto-repeat.
    pub fn on_key(&mut self, vk: u32, is_down: bool, known_down: bool, block: bool) -> bool {
        let (word, bit) = key_slot(vk);
        let was_swallowed = self.keys[word] & bit != 0;
        if !is_down {
            self.keys[word] &= !bit;
            return was_swallowed;
        }
        if block && !known_down {
            self.keys[word] |= bit;
        }
        block || was_swallowed
    }
}

/// Virtual-key codes are 1-254.
fn key_slot(vk: u32) -> (usize, u64) {
    let vk = (vk & 0xFF) as usize;
    (vk / 64, 1 << (vk % 64))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALT: u32 = 0xA4;
    const SPACE: u32 = 0x20;

    #[test]
    fn button_release_is_hidden_only_when_its_press_was() {
        let mut s = SwallowedInputs::new();
        assert!(s.on_button(MouseButton::Right, true, true));
        assert!(s.on_button(MouseButton::Right, false, false));

        assert!(!s.on_button(MouseButton::Right, true, false));
        assert!(!s.on_button(MouseButton::Right, false, false));
    }

    #[test]
    fn buttons_are_tracked_separately() {
        let mut s = SwallowedInputs::new();
        // Left+Right combo: the first press reached the app, the second did not.
        assert!(!s.on_button(MouseButton::Left, true, false));
        assert!(s.on_button(MouseButton::Right, true, true));
        assert!(!s.on_button(MouseButton::Left, false, false));
        assert!(s.on_button(MouseButton::Right, false, false));
    }

    #[test]
    fn swallowed_key_stays_hidden_through_repeats_until_release() {
        let mut s = SwallowedInputs::new();
        assert!(s.on_key(SPACE, true, false, true));
        assert!(s.is_key_swallowed(SPACE));
        // The trigger logic no longer cares, but the key is still held.
        assert!(s.on_key(SPACE, true, false, false));
        assert!(s.on_key(SPACE, false, false, false));
        assert!(!s.is_key_swallowed(SPACE));
        // The next press is an ordinary one.
        assert!(!s.on_key(SPACE, true, false, false));
        assert!(!s.on_key(SPACE, false, true, false));
    }

    #[test]
    fn hiding_a_repeat_never_hides_the_release_of_a_key_the_app_saw() {
        let mut s = SwallowedInputs::new();
        assert!(!s.on_key(ALT, true, false, false));
        assert!(s.on_key(ALT, true, true, true));
        assert!(!s.on_key(ALT, false, true, false));
    }

    #[test]
    fn key_release_is_never_hidden_on_request_alone() {
        let mut s = SwallowedInputs::new();
        assert!(!s.on_key(ALT, false, true, true));
    }
}
