//! `player::geometry`.

pub fn face_offset(face: i32) -> (i32, i32, i32) {
    match face {
        0 => (0, -1, 0),
        1 => (0, 1, 0),
        2 => (0, 0, -1),
        3 => (0, 0, 1),
        4 => (-1, 0, 0),
        5 => (1, 0, 0),
        _ => (0, 1, 0),
    }
}

/// Repair hotbar links loaded from older saves: the legacy default was all
/// `-1`, and malformed saves may contain duplicates. Missing/unlinked slots
/// fall back to the identity link so the held item is defined after login.
pub fn normalize_hotbar(mut hotbar: [i32; 9]) -> [i32; 9] {
    if hotbar.iter().all(|&mapped| mapped < 0) {
        return std::array::from_fn(|i| i as i32);
    }
    let mut used = [false; 36];
    for (hotbar_slot, mapped) in hotbar.iter_mut().enumerate() {
        if *mapped < -1 || *mapped >= 36 {
            *mapped = -1;
        }
        if *mapped >= 0 {
            if used[*mapped as usize] {
                *mapped = -1;
            } else {
                used[*mapped as usize] = true;
            }
        }
        if *mapped == -1 && !used[hotbar_slot] {
            *mapped = hotbar_slot as i32;
            used[hotbar_slot] = true;
        }
    }
    hotbar
}
