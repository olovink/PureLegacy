//! `player::fall`.

use super::MAX_HEALTH;

pub fn fall_damage(distance: f32) -> i32 {
    if distance <= 3.0 {
        0
    } else {
        (distance.floor() as i32 - 3).clamp(0, MAX_HEALTH)
    }
}
