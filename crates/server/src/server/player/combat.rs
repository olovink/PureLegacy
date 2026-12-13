//! Combat / liveness helpers for `Player`.

use super::{fall_damage, Player, MAX_HEALTH};

/// Where a hit came from; decides whether armor protects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DamageCause {
    Attack,
    Fall,
    Lava,
    Void,
    Command,
}

impl DamageCause {
    /// Armor protects against entity attacks and lava, matching the reference
    /// `EntityDamageEvent` armor modifier; fall, void and admin damage bypass it.
    pub fn reduces_with_armor(self) -> bool {
        matches!(self, Self::Attack | Self::Lava)
    }
}

/// Fall damage adjusted for landing block (PocketMine `onEntityLand` /
/// `fallDamagePerBlock` style) on protocol-113 blocks.
///
/// `landing_block_id` is the block under the feet (or `AIR`):
/// - **water** (`WATER`): no damage; `fall_distance` reset by caller;
/// - **slime** (`SLIME`): no damage (bounce resets fall); no motion server-side;
/// - **hay** (`HAY_BLOCK` 170): `0.2x` damage (`fallDamagePerBlock`), clamp >=0;
/// - **bed** (`BED` 26): `0.5x` damage (half), clamp >=0;
/// - otherwise `fall_damage(distance)`.
pub fn fall_damage_with_landing(distance: f32, landing_block_id: u8) -> i32 {
    use crate::blocks::ids;
    if landing_block_id == ids::WATER {
        return 0;
    }
    if landing_block_id == ids::SLIME {
        return 0;
    }
    let base = fall_damage(distance) as f32;
    let adjusted = if landing_block_id == ids::HAY_BLOCK {
        base * 0.2
    } else if landing_block_id == ids::BED {
        base * 0.5
    } else {
        base
    };
    adjusted.floor().max(0.0) as i32
}

/// Landing block id under feet for `fall_damage_with_landing`.
pub fn landing_block_id(world: &crate::world::World, x: f32, y: f32, z: f32) -> u8 {
    let bx = x.floor() as i32;
    let bz = z.floor() as i32;
    let by = y.floor() as i32 - 1;
    let (id, _meta) = world.peek_block(bx, by, bz);
    if id == crate::world::BLOCK_AIR {
        // nothing solid under us; also check at feet level for in-water landing
        let (id2, _m2) = world.peek_block(bx, by + 1, bz);
        id2
    } else {
        id
    }
}

impl Player {
    pub fn is_alive(&self) -> bool {
        !self.dead && self.health > 0
    }

    /// Survival and adventure can take damage; creative/spectator cannot.
    pub fn can_take_damage(&self) -> bool {
        self.spawned && self.is_alive() && (self.is_survival() || self.is_adventure())
    }

    pub fn reset_combat_state(&mut self) {
        self.health = MAX_HEALTH;
        self.dead = false;
        self.fall_distance = 0.0;
        self.void_damage_ticks = 0;
        self.lava_damage_ticks = 0;
    }

    /// `EntityFallPacket`: use server-tracked `fall_distance`, reset it, and
    /// return `Some(damage)` for survival/adventure. `runtime_id` must match.
    pub fn apply_entity_fall(
        &mut self,
        runtime_id: u64,
        client_fall_distance: f32,
        world: &crate::world::World,
    ) -> Option<i32> {
        if !client_fall_distance.is_finite() || client_fall_distance < 0.0 {
            return None;
        }
        if !self.is_spawned() || self.dead || runtime_id != self.runtime_id {
            return None;
        }
        let can_fall = self.is_survival() || self.is_adventure();
        let server_distance = self.fall_distance;
        let landing = landing_block_id(world, self.x, self.y, self.z);
        // Water resets fall; slime bounce resets fall; no damage on those.
        self.fall_distance = 0.0;
        if can_fall {
            let damage = fall_damage_with_landing(server_distance, landing);
            if damage > 0 {
                return Some(damage);
            }
        }
        None
    }
}
