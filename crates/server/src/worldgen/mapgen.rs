//! Direct ports of `MapGenCaves` and `MapGenRavine` from Minecraft 1.12.2.
//!
//! Both generators use `java.util.Random`, including the 8-chunk neighbourhood
//! loop from `MapGenBase`, so neighbouring chunks carve consistent tunnels.

use super::biome::Biome;
use super::java_random::JavaRandom;
use super::primer::{ChunkPrimer, JAVA_HEIGHT};
use std::sync::OnceLock;

/// `MathHelper.SIN_TABLE`, built exactly like Java: a 65536-entry table of
/// `sin(i * 2*pi / 65536)` sampled by `(int)(value * 10430.378F) & 65535`.
fn sin_table() -> &'static [f32; 65536] {
    static TABLE: OnceLock<[f32; 65536]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = [0.0f32; 65536];
        for (i, value) in table.iter_mut().enumerate() {
            // Java evaluates `((double)i * Math.PI) * 2.0 / 65536.0`.
            *value = ((i as f64) * std::f64::consts::PI * 2.0 / 65536.0).sin() as f32;
        }
        table
    })
}

#[inline]
fn math_sin(value: f32) -> f32 {
    sin_table()[(value * 10430.378f32) as i32 as usize & 65535]
}

#[inline]
fn math_cos(value: f32) -> f32 {
    sin_table()[(value * 10430.378f32 + 16384.0f32) as i32 as usize & 65535]
}

const RANGE: i32 = 8;
const AIR: u8 = 0;
const STONE: u8 = 1;
const GRASS: u8 = 2;
const DIRT: u8 = 3;
const WATER: u8 = 9;
const LAVA: u8 = 11;
const FLOWING_LAVA: u8 = 10;
const SAND: u8 = 12;
const GRAVEL: u8 = 13;
const SANDSTONE: u8 = 24;
const SNOW_LAYER: u8 = 78;
const MYCELIUM: u8 = 110;
const STAINED_HARDENED_CLAY: u8 = 159;
const HARDENED_CLAY: u8 = 172;
const RED_SANDSTONE: u8 = 179;

#[inline]
fn floor(value: f64) -> i32 {
    let truncated = value as i32;
    if value < truncated as f64 {
        truncated - 1
    } else {
        truncated
    }
}

#[inline]
fn is_water(block: u8) -> bool {
    block == 8 || block == WATER
}

/// Java's water check in `MapGenCaves.addTunnel`/`MapGenRavine.addTunnel`.
///
/// The loops are deliberately x/z outer and y inner, and an interior column
/// jumps down to `y_start` after its first probe. This affects which caves are
/// rejected near oceans, so the order must match exactly.
fn has_water_near(
    primer: &ChunkPrimer,
    x_start: i32,
    x_end: i32,
    y_start: i32,
    y_end: i32,
    z_start: i32,
    z_end: i32,
) -> bool {
    for x in x_start..x_end {
        for z in z_start..z_end {
            let mut y = y_end + 1;
            while y >= y_start - 1 {
                if (0..JAVA_HEIGHT).contains(&y) {
                    if is_water(primer.get(x, y, z)) {
                        return true;
                    }
                    if y != y_start - 1
                        && x != x_start
                        && x != x_end - 1
                        && z != z_start
                        && z != z_end - 1
                    {
                        y = y_start;
                    }
                }
                y -= 1;
            }
        }
    }
    false
}

fn cave_can_replace(block: u8, above: u8) -> bool {
    match block {
        STONE
        | DIRT
        | GRASS
        | SANDSTONE
        | RED_SANDSTONE
        | STAINED_HARDENED_CLAY
        | HARDENED_CLAY
        | MYCELIUM
        | SNOW_LAYER => true,
        SAND | GRAVEL => above != WATER,
        _ => false,
    }
}

/// Port of `MapGenBase.generate` for caves.
pub fn generate_caves(
    seed: i64,
    chunk_x: i32,
    chunk_z: i32,
    primer: &mut ChunkPrimer,
    biomes: &[Biome],
) {
    let mut random = JavaRandom::new(seed);
    let x_seed = random.next_long();
    let z_seed = random.next_long();

    for cx in (chunk_x - RANGE)..=(chunk_x + RANGE) {
        for cz in (chunk_z - RANGE)..=(chunk_z + RANGE) {
            random.set_seed(
                (cx as i64).wrapping_mul(x_seed) ^ (cz as i64).wrapping_mul(z_seed) ^ seed,
            );
            caves_recursive(&mut random, cx, cz, chunk_x, chunk_z, primer, biomes);
        }
    }
}

fn caves_recursive(
    random: &mut JavaRandom,
    chunk_x: i32,
    chunk_z: i32,
    target_x: i32,
    target_z: i32,
    primer: &mut ChunkPrimer,
    biomes: &[Biome],
) {
    let inner = random.next_int_bounded(15);
    let middle = random.next_int_bounded(inner + 1);
    let mut count = random.next_int_bounded(middle + 1);
    if random.next_int_bounded(7) != 0 {
        count = 0;
    }

    for _ in 0..count {
        let x = (chunk_x * 16 + random.next_int_bounded(16)) as f64;
        let height = random.next_int_bounded(120);
        let y = random.next_int_bounded(height + 8) as f64;
        let z = (chunk_z * 16 + random.next_int_bounded(16)) as f64;
        let mut tunnels = 1;

        if random.next_int_bounded(4) == 0 {
            let room_seed = random.next_long();
            let radius = 1.0 + random.next_float() * 6.0;
            caves_add_tunnel(
                room_seed, target_x, target_z, x, y, z, radius, 0.0, 0.0, -1, -1, 0.5, primer,
                biomes,
            );
            tunnels += random.next_int_bounded(4);
        }

        for _ in 0..tunnels {
            let yaw = random.next_float() * (std::f32::consts::PI * 2.0);
            let pitch = (random.next_float() - 0.5) * 2.0 / 8.0;
            let mut radius = random.next_float() * 2.0 + random.next_float();
            if random.next_int_bounded(10) == 0 {
                radius *= random.next_float() * random.next_float() * 3.0 + 1.0;
            }
            let tunnel_seed = random.next_long();
            caves_add_tunnel(
                tunnel_seed,
                target_x,
                target_z,
                x,
                y,
                z,
                radius,
                yaw,
                pitch,
                0,
                0,
                1.0,
                primer,
                biomes,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn caves_add_tunnel(
    seed: i64,
    chunk_x: i32,
    chunk_z: i32,
    mut x: f64,
    mut y: f64,
    mut z: f64,
    radius_base: f32,
    mut yaw: f32,
    mut pitch: f32,
    start_step: i32,
    steps_arg: i32,
    scale: f64,
    primer: &mut ChunkPrimer,
    biomes: &[Biome],
) {
    let origin_x = (chunk_x * 16 + 8) as f64;
    let origin_z = (chunk_z * 16 + 8) as f64;
    let mut random = JavaRandom::new(seed);

    let mut steps = steps_arg;
    if steps <= 0 {
        steps = RANGE * 16 - 16;
        steps -= random.next_int_bounded(steps / 4);
    }

    let mut start = start_step;
    let is_room = start == -1;
    if is_room {
        start = steps / 2;
    }

    let branch_step = random.next_int_bounded(steps / 2) + steps / 4;
    let branch = random.next_int_bounded(6) == 0;
    let mut wobble = 0.0f32;
    let mut wobble_velocity = 0.0f32;

    for step in start..steps {
        let wave = math_sin(step as f32 * std::f32::consts::PI / steps as f32);
        let horizontal_radius = 1.5 + (wave * radius_base) as f64;
        let vertical_radius = horizontal_radius * scale;

        let cos_yaw = math_cos(yaw);
        let sin_yaw = math_sin(yaw);
        let cos_pitch = math_cos(pitch);
        let sin_pitch = math_sin(pitch);
        x += (cos_yaw * cos_pitch) as f64;
        y += sin_pitch as f64;
        z += (sin_yaw * cos_pitch) as f64;

        if branch {
            pitch *= 0.92;
        } else {
            pitch *= 0.7;
        }
        pitch += wobble * 0.1;
        yaw += wobble_velocity * 0.1;
        wobble *= 0.9;
        wobble_velocity *= 0.75;
        wobble += (random.next_float() - random.next_float()) * random.next_float() * 2.0;
        wobble_velocity += (random.next_float() - random.next_float()) * random.next_float() * 4.0;

        if !is_room && step == branch_step && radius_base > 1.0 && steps > 0 {
            let first_seed = random.next_long();
            let first_radius = random.next_float() * 0.5 + 0.5;
            caves_add_tunnel(
                first_seed,
                chunk_x,
                chunk_z,
                x,
                y,
                z,
                first_radius,
                yaw - std::f32::consts::FRAC_PI_2,
                pitch / 3.0,
                step,
                steps,
                1.0,
                primer,
                biomes,
            );
            let second_seed = random.next_long();
            let second_radius = random.next_float() * 0.5 + 0.5;
            caves_add_tunnel(
                second_seed,
                chunk_x,
                chunk_z,
                x,
                y,
                z,
                second_radius,
                yaw + std::f32::consts::FRAC_PI_2,
                pitch / 3.0,
                step,
                steps,
                1.0,
                primer,
                biomes,
            );
            return;
        }

        if !(is_room || random.next_int_bounded(4) != 0) {
            continue;
        }

        let dx = x - origin_x;
        let dz = z - origin_z;
        let remaining = (steps - step) as f64;
        let reach = (radius_base + 2.0 + 16.0) as f64;
        if dx * dx + dz * dz - remaining * remaining > reach * reach {
            return;
        }

        if !(x >= origin_x - 16.0 - horizontal_radius * 2.0
            && z >= origin_z - 16.0 - horizontal_radius * 2.0
            && x <= origin_x + 16.0 + horizontal_radius * 2.0
            && z <= origin_z + 16.0 + horizontal_radius * 2.0)
        {
            continue;
        }

        let mut x_start = floor(x - horizontal_radius) - chunk_x * 16 - 1;
        let mut x_end = floor(x + horizontal_radius) - chunk_x * 16 + 1;
        let mut y_start = floor(y - vertical_radius) - 1;
        let mut y_end = floor(y + vertical_radius) + 1;
        let mut z_start = floor(z - horizontal_radius) - chunk_z * 16 - 1;
        let mut z_end = floor(z + horizontal_radius) - chunk_z * 16 + 1;

        x_start = x_start.max(0);
        x_end = x_end.min(16);
        y_start = y_start.max(1);
        y_end = y_end.min(248);
        z_start = z_start.max(0);
        z_end = z_end.min(16);

        if x_start >= x_end || z_start >= z_end || y_start > y_end {
            continue;
        }

        if has_water_near(primer, x_start, x_end, y_start, y_end, z_start, z_end) {
            continue;
        }

        for sx in x_start..x_end {
            let dx = ((sx + chunk_x * 16) as f64 + 0.5 - x) / horizontal_radius;
            for sz in z_start..z_end {
                let dz = ((sz + chunk_z * 16) as f64 + 0.5 - z) / horizontal_radius;
                if dx * dx + dz * dz >= 1.0 {
                    continue;
                }

                let mut removed_grass = false;
                let mut carve_y = y_end;
                while carve_y > y_start {
                    let dy = ((carve_y - 1) as f64 + 0.5 - y) / vertical_radius;
                    if dy > -0.7 && dx * dx + dy * dy + dz * dz < 1.0 {
                        let block = primer.get(sx, carve_y, sz);
                        let above = primer.get(sx, carve_y + 1, sz);
                        if block == GRASS || block == MYCELIUM {
                            removed_grass = true;
                        }
                        if cave_can_replace(block, above) {
                            if carve_y - 1 < 10 {
                                primer.set(sx, carve_y, sz, LAVA);
                            } else {
                                primer.set(sx, carve_y, sz, AIR);
                                if removed_grass && primer.get(sx, carve_y - 1, sz) == DIRT {
                                    let biome = biomes[(sz * 16 + sx) as usize];
                                    primer.set(sx, carve_y - 1, sz, biome.top_block());
                                }
                            }
                        }
                    }
                    carve_y -= 1;
                }
            }
        }

        if is_room {
            break;
        }
    }
}

/// Port of `MapGenBase.generate` for ravines.
pub fn generate_ravines(
    seed: i64,
    chunk_x: i32,
    chunk_z: i32,
    primer: &mut ChunkPrimer,
    biomes: &[Biome],
) {
    let mut random = JavaRandom::new(seed);
    let x_seed = random.next_long();
    let z_seed = random.next_long();

    for cx in (chunk_x - RANGE)..=(chunk_x + RANGE) {
        for cz in (chunk_z - RANGE)..=(chunk_z + RANGE) {
            random.set_seed(
                (cx as i64).wrapping_mul(x_seed) ^ (cz as i64).wrapping_mul(z_seed) ^ seed,
            );
            ravine_recursive(&mut random, cx, cz, chunk_x, chunk_z, primer, biomes);
        }
    }
}

fn ravine_recursive(
    random: &mut JavaRandom,
    chunk_x: i32,
    chunk_z: i32,
    target_x: i32,
    target_z: i32,
    primer: &mut ChunkPrimer,
    biomes: &[Biome],
) {
    if random.next_int_bounded(50) != 0 {
        return;
    }

    let x = (chunk_x * 16 + random.next_int_bounded(16)) as f64;
    let height = random.next_int_bounded(40);
    let y = (random.next_int_bounded(height + 8) + 20) as f64;
    let z = (chunk_z * 16 + random.next_int_bounded(16)) as f64;
    let yaw = random.next_float() * (std::f32::consts::PI * 2.0);
    let pitch = (random.next_float() - 0.5) * 2.0 / 8.0;
    let radius = (random.next_float() * 2.0 + random.next_float()) * 2.0;
    let tunnel_seed = random.next_long();

    ravine_add_tunnel(
        tunnel_seed,
        target_x,
        target_z,
        x,
        y,
        z,
        radius,
        yaw,
        pitch,
        0,
        0,
        3.0,
        primer,
        biomes,
    );
}

#[allow(clippy::too_many_arguments)]
fn ravine_add_tunnel(
    seed: i64,
    chunk_x: i32,
    chunk_z: i32,
    mut x: f64,
    mut y: f64,
    mut z: f64,
    radius_base: f32,
    mut yaw: f32,
    mut pitch: f32,
    start_step: i32,
    steps_arg: i32,
    scale: f64,
    primer: &mut ChunkPrimer,
    biomes: &[Biome],
) {
    let origin_x = (chunk_x * 16 + 8) as f64;
    let origin_z = (chunk_z * 16 + 8) as f64;
    let mut random = JavaRandom::new(seed);
    let mut radii = [1.0f32; 1024];

    let mut steps = steps_arg;
    if steps <= 0 {
        steps = RANGE * 16 - 16;
        steps -= random.next_int_bounded(steps / 4);
    }

    let mut start = start_step;
    let is_center = start == -1;
    if is_center {
        start = steps / 2;
    }

    let mut wobble = 0.0f32;
    let mut wobble_velocity = 0.0f32;

    let mut stored_radius = 1.0f32;
    for (step, radius) in radii.iter_mut().take(256).enumerate() {
        if step == 0 || random.next_int_bounded(3) == 0 {
            stored_radius = 1.0 + random.next_float() * random.next_float();
        }
        *radius = stored_radius * stored_radius;
    }

    for step in start..steps {
        let wave = math_sin(step as f32 * std::f32::consts::PI / steps as f32);
        let mut horizontal_radius = 1.5 + (wave * radius_base) as f64;
        let vertical_radius = horizontal_radius * scale;
        horizontal_radius *= random.next_float() as f64 * 0.25 + 0.75;
        let vertical_radius = vertical_radius * (random.next_float() as f64 * 0.25 + 0.75);

        let cos_yaw = math_cos(yaw);
        let sin_yaw = math_sin(yaw);
        let cos_pitch = math_cos(pitch);
        let sin_pitch = math_sin(pitch);
        x += (cos_yaw * cos_pitch) as f64;
        y += sin_pitch as f64;
        z += (sin_yaw * cos_pitch) as f64;

        pitch *= 0.7;
        pitch += wobble * 0.05;
        yaw += wobble_velocity * 0.05;
        wobble *= 0.8;
        wobble_velocity *= 0.5;
        wobble += (random.next_float() - random.next_float()) * random.next_float() * 2.0;
        wobble_velocity += (random.next_float() - random.next_float()) * random.next_float() * 4.0;

        if !(is_center || random.next_int_bounded(4) != 0) {
            continue;
        }

        let dx = x - origin_x;
        let dz = z - origin_z;
        let remaining = (steps - step) as f64;
        let reach = (radius_base + 2.0 + 16.0) as f64;
        if dx * dx + dz * dz - remaining * remaining > reach * reach {
            return;
        }

        if !(x >= origin_x - 16.0 - horizontal_radius * 2.0
            && z >= origin_z - 16.0 - horizontal_radius * 2.0
            && x <= origin_x + 16.0 + horizontal_radius * 2.0
            && z <= origin_z + 16.0 + horizontal_radius * 2.0)
        {
            continue;
        }

        let mut x_start = floor(x - horizontal_radius) - chunk_x * 16 - 1;
        let mut x_end = floor(x + horizontal_radius) - chunk_x * 16 + 1;
        let mut y_start = floor(y - vertical_radius) - 1;
        let mut y_end = floor(y + vertical_radius) + 1;
        let mut z_start = floor(z - horizontal_radius) - chunk_z * 16 - 1;
        let mut z_end = floor(z + horizontal_radius) - chunk_z * 16 + 1;

        x_start = x_start.max(0);
        x_end = x_end.min(16);
        y_start = y_start.max(1);
        y_end = y_end.min(248);
        z_start = z_start.max(0);
        z_end = z_end.min(16);

        if x_start >= x_end || z_start >= z_end || y_start > y_end {
            continue;
        }

        if has_water_near(primer, x_start, x_end, y_start, y_end, z_start, z_end) {
            continue;
        }

        for sx in x_start..x_end {
            let dx = ((sx + chunk_x * 16) as f64 + 0.5 - x) / horizontal_radius;
            for sz in z_start..z_end {
                let dz = ((sz + chunk_z * 16) as f64 + 0.5 - z) / horizontal_radius;
                if dx * dx + dz * dz >= 1.0 {
                    continue;
                }

                let mut removed_grass = false;
                let mut carve_y = y_end;
                while carve_y > y_start {
                    let dy = ((carve_y - 1) as f64 + 0.5 - y) / vertical_radius;
                    let strength =
                        (dx * dx + dz * dz) * radii[(carve_y - 1) as usize] as f64 + dy * dy / 6.0;
                    if strength < 1.0 {
                        let block = primer.get(sx, carve_y, sz);
                        if block == GRASS {
                            removed_grass = true;
                        }
                        if block == STONE || block == DIRT || block == GRASS {
                            if carve_y - 1 < 10 {
                                primer.set(sx, carve_y, sz, FLOWING_LAVA);
                            } else {
                                primer.set(sx, carve_y, sz, AIR);
                                if removed_grass && primer.get(sx, carve_y - 1, sz) == DIRT {
                                    let biome = biomes[(sz * 16 + sx) as usize];
                                    primer.set(sx, carve_y - 1, sz, biome.top_block());
                                }
                            }
                        }
                    }
                    carve_y -= 1;
                }
            }
        }

        if is_center {
            break;
        }
    }
}
