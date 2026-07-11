use crate::config::Direction;

pub fn calculate_direction(dx: i32, dy: i32, items: u8) -> Direction {
    let angle = (dy as f64).atan2(dx as f64).to_degrees();
    // atan2 returns angle from -180 to 180, where 0 is right, 90 is down (if y grows downwards), etc.
    // Assuming screen coordinates: +x is right, +y is down.
    // 0 degrees = right
    // 90 degrees = down
    // 180 / -180 degrees = left
    // -90 degrees = up

    // Normalize angle to 0..360
    let mut normalized = angle;
    if normalized < 0.0 {
        normalized += 360.0;
    }

    if items == 4 {
        // 4 sectors: right, down, left, up
        // Right: 315 - 45
        // Down: 45 - 135
        // Left: 135 - 225
        // Up: 225 - 315
        if (45.0..135.0).contains(&normalized) {
            Direction::Down
        } else if (135.0..225.0).contains(&normalized) {
            Direction::Left
        } else if (225.0..315.0).contains(&normalized) {
            Direction::Up
        } else {
            Direction::Right
        }
    } else {
        // 8 sectors: right, down-right, down, down-left, left, up-left, up, up-right
        // Right: 337.5 - 22.5
        // Down-Right: 22.5 - 67.5
        // Down: 67.5 - 112.5
        // Down-Left: 112.5 - 157.5
        // Left: 157.5 - 202.5
        // Up-Left: 202.5 - 247.5
        // Up: 247.5 - 292.5
        // Up-Right: 292.5 - 337.5
        if (22.5..67.5).contains(&normalized) {
            Direction::DownRight
        } else if (67.5..112.5).contains(&normalized) {
            Direction::Down
        } else if (112.5..157.5).contains(&normalized) {
            Direction::DownLeft
        } else if (157.5..202.5).contains(&normalized) {
            Direction::Left
        } else if (202.5..247.5).contains(&normalized) {
            Direction::UpLeft
        } else if (247.5..292.5).contains(&normalized) {
            Direction::Up
        } else if (292.5..337.5).contains(&normalized) {
            Direction::UpRight
        } else {
            Direction::Right
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_calculate_direction_4_items() {
        // Up is -y in screen coordinates
        assert_eq!(calculate_direction(0, -10, 4), Direction::Up);
        // Down is +y
        assert_eq!(calculate_direction(0, 10, 4), Direction::Down);
        // Left is -x
        assert_eq!(calculate_direction(-10, 0, 4), Direction::Left);
        // Right is +x
        assert_eq!(calculate_direction(10, 0, 4), Direction::Right);

        // Near 45 degrees boundary (e.g. down vs right)
        // 44 degrees -> Right
        assert_eq!(calculate_direction(10, 9, 4), Direction::Right);
        // 46 degrees -> Down
        assert_eq!(calculate_direction(9, 10, 4), Direction::Down);
    }

    #[test]
    fn test_calculate_direction_8_items() {
        assert_eq!(calculate_direction(0, -10, 8), Direction::Up);
        assert_eq!(calculate_direction(10, -10, 8), Direction::UpRight);
        assert_eq!(calculate_direction(10, 0, 8), Direction::Right);
        assert_eq!(calculate_direction(10, 10, 8), Direction::DownRight);
        assert_eq!(calculate_direction(0, 10, 8), Direction::Down);
        assert_eq!(calculate_direction(-10, 10, 8), Direction::DownLeft);
        assert_eq!(calculate_direction(-10, 0, 8), Direction::Left);
        assert_eq!(calculate_direction(-10, -10, 8), Direction::UpLeft);
    }

    #[test]
    fn test_calculate_direction_zero_coordinates() {
        // 0, 0 should safely fall back to Right
        assert_eq!(calculate_direction(0, 0, 4), Direction::Right);
        assert_eq!(calculate_direction(0, 0, 8), Direction::Right);
    }

    use proptest::prelude::*;

    // Independent reference transcription of the sector mapping, used to lock the
    // baseline behavior of `calculate_direction` against accidental future changes.
    fn reference_direction(dx: i32, dy: i32, items: u8) -> Direction {
        let mut deg = (dy as f64).atan2(dx as f64).to_degrees();
        if deg < 0.0 {
            deg += 360.0;
        }
        if items == 4 {
            if (45.0..135.0).contains(&deg) {
                Direction::Down
            } else if (135.0..225.0).contains(&deg) {
                Direction::Left
            } else if (225.0..315.0).contains(&deg) {
                Direction::Up
            } else {
                Direction::Right
            }
        } else if (22.5..67.5).contains(&deg) {
            Direction::DownRight
        } else if (67.5..112.5).contains(&deg) {
            Direction::Down
        } else if (112.5..157.5).contains(&deg) {
            Direction::DownLeft
        } else if (157.5..202.5).contains(&deg) {
            Direction::Left
        } else if (202.5..247.5).contains(&deg) {
            Direction::UpLeft
        } else if (247.5..292.5).contains(&deg) {
            Direction::Up
        } else if (292.5..337.5).contains(&deg) {
            Direction::UpRight
        } else {
            Direction::Right
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(300))]

        // Feature: orbit-stabilization, Property 15 Sector selection equivalence
        #[test]
        fn prop_sector_selection_equivalence(
            dx in -2_000i32..2_000,
            dy in -2_000i32..2_000,
            four in any::<bool>(),
        ) {
            let items = if four { 4 } else { 8 };
            prop_assert_eq!(
                calculate_direction(dx, dy, items),
                reference_direction(dx, dy, items)
            );
        }
    }
}
