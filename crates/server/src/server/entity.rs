//! Lightweight entity core for protocol 113.
//!
//! Scope: stable id allocation, a chunk index for view-based streaming, and
//! server-authoritative physics for dropped item entities. Mobs can reuse the
//! same manager once AI/spawn rules are added.
//!
//! Invariants:
//! - an entity is only sent to a player whose chunk view contains its chunk;
//! - movement/removal packets go only to players that already know the entity;
//! - item pickup is atomic: the entity is removed only after the inventory
//!   accepted the full stack.

use protocol::packets;
use protocol::types::{Item, MetaValue, Metadata};
use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::Arc;

use crate::server::Server;
use crate::world::{World, BLOCK_AIR, WORLD_HEIGHT};

/// Vanilla-like lifetime for dropped items (5 minutes).
const TICKS_PER_SECOND: u32 = 20;
const SECONDS_PER_MINUTE: u32 = 60;
const ITEM_DESPAWN_MINUTES: u32 = 5;
pub const ITEM_DESPAWN_TICKS: u32 = TICKS_PER_SECOND * SECONDS_PER_MINUTE * ITEM_DESPAWN_MINUTES;
/// Give the client a moment to receive the entity before it can be picked up.
pub const ITEM_PICKUP_DELAY: u32 = 10;
pub const ITEM_PICKUP_RADIUS: f32 = 1.8;
/// Nearby identical stacks merge only while no player has seen them yet.
pub const ITEM_MERGE_RADIUS: f32 = 0.75;
const ITEM_MERGE_RADIUS_SQ: f32 = ITEM_MERGE_RADIUS * ITEM_MERGE_RADIUS;

const ITEM_HALF_WIDTH: f32 = 0.125;
const ITEM_HEIGHT: f32 = 0.25;
const GRAVITY: f32 = 0.04;
const DRAG: f32 = 0.98;
const ENTITY_MOVEMENT_EPSILON: f32 = 0.0005;
const HORIZONTAL_VELOCITY_EPSILON: f32 = 0.0001;
const ITEM_PHYSICS_SUBSTEPS: i32 = 2;
const GROUND_PROBE_DEPTH: f32 = 0.05;
const PLAYER_ITEM_PICKUP_Y_OFFSET: f32 = 0.9;
const ITEM_POSITION_PACKET_INTERVAL_TICKS: u32 = 2;

/// Window id reserved for the chest-minecart container (0 = inventory).
const MINECART_WINDOW_ID: u8 = 1;
/// `InventoryNetworkIds::MINECART_CHEST` in protocol 113.
const MINECART_WINDOW_TYPE: u8 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityKind {
    Item,
    /// Chest minecart spawned in mineshaft corridors.
    MinecartChest,
}

/// Bedrock 1.1.5 (protocol 113) entity type id for a chest minecart.
/// Reference: LiteCore `MinecartChest::NETWORK_ID = 98`.
pub const ENTITY_TYPE_MINECART_CHEST: u32 = 98;

#[derive(Debug, Clone)]
pub struct Entity {
    pub unique_id: i64,
    pub runtime_id: u64,
    pub kind: EntityKind,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub vx: f32,
    pub vy: f32,
    pub vz: f32,
    pub age: u32,
    pub on_ground: bool,
    /// Item stack for `EntityKind::Item`.
    pub item: Option<Item>,
    /// Container contents for `EntityKind::MinecartChest`.
    pub loot: Option<Vec<Item>>,
}

impl Entity {
    fn new_item(
        unique_id: i64,
        runtime_id: u64,
        item: Item,
        pos: (f32, f32, f32),
        velocity: (f32, f32, f32),
    ) -> Self {
        Self {
            unique_id,
            runtime_id,
            kind: EntityKind::Item,
            x: pos.0,
            y: pos.1,
            z: pos.2,
            vx: velocity.0,
            vy: velocity.1,
            vz: velocity.2,
            age: 0,
            on_ground: false,
            item: Some(item),
            loot: None,
        }
    }

    fn new_minecart_chest(
        unique_id: i64,
        runtime_id: u64,
        loot: Vec<Item>,
        x: f32,
        y: f32,
        z: f32,
    ) -> Self {
        Self {
            unique_id,
            runtime_id,
            kind: EntityKind::MinecartChest,
            x,
            y,
            z,
            vx: 0.0,
            vy: 0.0,
            vz: 0.0,
            age: 0,
            on_ground: true,
            item: None,
            loot: Some(loot),
        }
    }

    #[inline]
    pub fn chunk(&self) -> (i32, i32) {
        ((self.x.floor() as i32) >> 4, (self.z.floor() as i32) >> 4)
    }

    fn add_packets(&self) -> Vec<Vec<u8>> {
        let metadata = base_metadata();
        match self.kind {
            EntityKind::Item => {
                let item = self.item.clone().unwrap_or(Item::AIR);
                let add = packets::add_item_entity(packets::AddItemEntityInput {
                    entity_unique_id: self.unique_id,
                    entity_runtime_id: self.runtime_id,
                    item: &item,
                    pos: (self.x, self.y, self.z),
                    velocity: (self.vx, self.vy, self.vz),
                });
                // LiteCore's Item::spawnTo sends AddItemEntity followed by
                // the normal Entity metadata packet. Metadata is not part of
                // the AddItemEntity wire format.
                let metadata = packets::set_entity_data(self.runtime_id, &metadata);
                vec![add, metadata]
            }
            EntityKind::MinecartChest => {
                let add = packets::add_entity(packets::AddEntityPacketInput {
                    entity_unique_id: self.unique_id,
                    entity_runtime_id: self.runtime_id,
                    entity_type: ENTITY_TYPE_MINECART_CHEST,
                    pos: (self.x, self.y, self.z),
                    motion: (0.0, 0.0, 0.0),
                    pitch: 0.0,
                    yaw: 0.0,
                    attributes: &[],
                    metadata: &metadata,
                    links: &[],
                });
                vec![add]
            }
        }
    }
}

/// Metadata shared by the simple entity kinds PureLegacy streams.
fn base_metadata() -> Metadata {
    vec![
        (protocol::types::DATA_FLAGS, MetaValue::Long(0)),
        (protocol::types::DATA_AIR, MetaValue::Short(400)),
        (protocol::types::DATA_MAX_AIR, MetaValue::Short(400)),
        (
            protocol::types::DATA_NAMETAG,
            MetaValue::String(String::new()),
        ),
        (protocol::types::DATA_LEAD_HOLDER_EID, MetaValue::Long(-1)),
        (protocol::types::DATA_SCALE, MetaValue::Float(1.0)),
    ]
}

#[derive(Debug, Default)]
pub struct EntityIdAllocator {
    next: i64,
}

impl EntityIdAllocator {
    pub fn new() -> Self {
        Self { next: 1 }
    }

    /// Allocate a unique entity id and runtime id pair. Both are monotonically
    /// increasing and never below 1, so ids stay compatible with `varlong`.
    pub fn allocate(&mut self) -> (i64, u64) {
        let id = self.next.max(1);
        self.next = id.saturating_add(1);
        (id, id as u64)
    }
}

#[derive(Debug, Clone)]
pub struct MovedEntity {
    pub unique_id: i64,
    pub runtime_id: u64,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub pitch: u8,
    pub yaw: u8,
    pub head_yaw: u8,
    pub on_ground: bool,
    pub age: u32,
}

#[derive(Debug, Default)]
pub struct EntityTickResult {
    pub moved: Vec<MovedEntity>,
    pub despawned: Vec<i64>,
}

#[derive(Debug, Default)]
pub struct EntityManager {
    ids: EntityIdAllocator,
    entities: HashMap<i64, Entity>,
    by_chunk: HashMap<(i32, i32), Vec<i64>>,
    /// Entities currently streamed to each player.
    known: HashMap<SocketAddr, HashSet<i64>>,
    /// Bumped whenever the entity set or chunk index changes, so per-player
    /// visibility diffs can be skipped when nothing changed.
    epoch: u64,
}

impl EntityManager {
    pub fn new() -> Self {
        Self {
            ids: EntityIdAllocator::new(),
            entities: HashMap::new(),
            by_chunk: HashMap::new(),
            known: HashMap::new(),
            epoch: 0,
        }
    }

    pub fn allocate_ids(&mut self) -> (i64, u64) {
        self.ids.allocate()
    }

    pub fn spawn_item(
        &mut self,
        item: Item,
        x: f32,
        y: f32,
        z: f32,
        vx: f32,
        vy: f32,
        vz: f32,
    ) -> i64 {
        let mut remaining = item;
        if let Some(id) = self.find_merge_target(&remaining, x, y, z) {
            if let Some(entity) = self.entities.get_mut(&id) {
                let current = entity.item.clone().unwrap_or(Item::AIR);
                let space = (crate::server::player::stack::max_stack(&current) as usize)
                    .saturating_sub(current.count as usize);
                if space > 0 {
                    let moved = space.min(remaining.count as usize);
                    entity.item = Some(Item::new(
                        current.id,
                        current.damage,
                        current.count.saturating_add(moved as u8),
                    ));
                    remaining.count = remaining.count.saturating_sub(moved as u8);
                    if remaining.is_air() {
                        return id;
                    }
                }
            }
        }

        let (unique_id, runtime_id) = self.ids.allocate();
        let entity = Entity::new_item(unique_id, runtime_id, remaining, (x, y, z), (vx, vy, vz));
        self.insert(entity);
        unique_id
    }

    /// Spawn a chest minecart with already-generated loot.
    pub fn spawn_minecart_chest(&mut self, loot: Vec<Item>, x: f32, y: f32, z: f32) -> i64 {
        let (unique_id, runtime_id) = self.ids.allocate();
        let entity = Entity::new_minecart_chest(unique_id, runtime_id, loot, x, y, z);
        self.insert(entity);
        unique_id
    }

    pub fn minecarts(&self) -> impl Iterator<Item = &Entity> {
        self.entities
            .values()
            .filter(|e| e.kind == EntityKind::MinecartChest)
    }

    pub fn minecart(&self, unique_id: i64) -> Option<&Entity> {
        self.entities
            .get(&unique_id)
            .filter(|e| e.kind == EntityKind::MinecartChest)
    }

    /// Chest minecart at (or very near) a position, for load/dedup.
    pub fn minecart_at(&self, x: f32, y: f32, z: f32) -> Option<i64> {
        self.minecarts()
            .find(|e| {
                let dx = e.x - x;
                let dy = e.y - y;
                let dz = e.z - z;
                dx * dx + dy * dy + dz * dz < 1.0
            })
            .map(|e| e.unique_id)
    }

    /// Replace a chest minecart's stored loot after a container transaction.
    pub fn set_minecart_loot(&mut self, unique_id: i64, loot: Vec<Item>) {
        if let Some(entity) = self.entities.get_mut(&unique_id) {
            if entity.kind == EntityKind::MinecartChest {
                entity.loot = Some(loot);
            }
        }
    }

    /// Find a nearby item entity with the same stack that no player has seen
    /// yet. Merging unstreamed entities needs no resend packet, so the client
    /// never shows a stale stack count.
    fn find_merge_target(&self, item: &Item, x: f32, y: f32, z: f32) -> Option<i64> {
        if item.is_air() {
            return None;
        }
        let (cx, cz) = ((x.floor() as i32) >> 4, (z.floor() as i32) >> 4);
        for dx in -1..=1 {
            for dz in -1..=1 {
                let Some(ids) = self.by_chunk.get(&(cx + dx, cz + dz)) else {
                    continue;
                };
                for id in ids {
                    let Some(entity) = self.entities.get(id) else {
                        continue;
                    };
                    if entity.kind != EntityKind::Item
                        || entity.item.as_ref().map(|i| (i.id, i.damage))
                            != Some((item.id, item.damage))
                        || entity.item.as_ref().map(|i| i.count).unwrap_or(0)
                            >= crate::server::player::stack::max_stack(item)
                        || self.is_known(*id)
                    {
                        continue;
                    }
                    let ddx = entity.x - x;
                    let ddy = entity.y - y;
                    let ddz = entity.z - z;
                    if ddx * ddx + ddy * ddy + ddz * ddz <= ITEM_MERGE_RADIUS_SQ {
                        return Some(*id);
                    }
                }
            }
        }
        None
    }

    fn is_known(&self, id: i64) -> bool {
        self.known.values().any(|set| set.contains(&id))
    }

    fn insert(&mut self, entity: Entity) {
        self.by_chunk
            .entry(entity.chunk())
            .or_default()
            .push(entity.unique_id);
        self.entities.insert(entity.unique_id, entity);
        self.epoch = self.epoch.wrapping_add(1);
    }

    /// Bumped whenever the entity set or chunk index changes.
    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    fn unindex(&mut self, id: i64, chunk: (i32, i32)) {
        if let Some(ids) = self.by_chunk.get_mut(&chunk) {
            ids.retain(|&v| v != id);
            if ids.is_empty() {
                self.by_chunk.remove(&chunk);
            }
        }
    }

    fn reindex(&mut self, id: i64, old: (i32, i32), new: (i32, i32)) {
        if old == new {
            return;
        }
        self.unindex(id, old);
        self.by_chunk.entry(new).or_default().push(id);
        self.epoch = self.epoch.wrapping_add(1);
    }

    #[inline]
    pub fn get(&self, id: i64) -> Option<&Entity> {
        self.entities.get(&id)
    }

    pub fn is_empty(&self) -> bool {
        self.entities.is_empty()
    }

    pub fn items(&self) -> impl Iterator<Item = &Entity> {
        self.entities
            .values()
            .filter(|e| e.kind == EntityKind::Item)
    }

    /// Remove an entity and return it together with every player that had it
    /// streamed, so the caller can send the matching `RemoveEntity` packets.
    pub fn remove(&mut self, id: i64) -> Option<(Entity, Vec<SocketAddr>)> {
        let entity = self.entities.remove(&id)?;
        self.epoch = self.epoch.wrapping_add(1);
        self.unindex(id, entity.chunk());
        let mut known = Vec::new();
        for (addr, set) in self.known.iter_mut() {
            if set.remove(&id) {
                known.push(*addr);
            }
        }
        Some((entity, known))
    }

    pub fn known_players(&self, id: i64) -> Vec<SocketAddr> {
        self.known
            .iter()
            .filter(|(_, set)| set.contains(&id))
            .map(|(addr, _)| *addr)
            .collect()
    }

    pub fn forget_player(&mut self, addr: SocketAddr) {
        self.known.remove(&addr);
    }

    /// Diff the entity set in the player's sent chunk view against what the
    /// player already knows, producing `AddItemEntity`/`RemoveEntity` packets.
    pub fn sync_visibility<S: std::hash::BuildHasher>(
        &mut self,
        addr: SocketAddr,
        sent_chunks: &HashSet<(i32, i32), S>,
    ) -> Vec<Vec<u8>> {
        let mut visible: HashSet<i64> = HashSet::new();
        for chunk in sent_chunks {
            if let Some(ids) = self.by_chunk.get(chunk) {
                visible.extend(ids.iter().copied());
            }
        }

        let mut out = Vec::new();
        let known = self.known.entry(addr).or_default();
        for id in visible.iter() {
            if !known.contains(id) {
                if let Some(entity) = self.entities.get(id) {
                    out.extend(entity.add_packets());
                }
            }
        }
        for id in known.iter() {
            if !visible.contains(id) {
                if let Some(entity) = self.entities.get(id) {
                    out.push(packets::remove_entity(entity.unique_id));
                }
            }
        }
        *known = visible;
        out
    }

    /// Advance item physics for chunks that are currently streamed to at least
    /// one player. Inactive chunks are frozen (no synchronous generation from
    /// the tick loop), but item age/despawn timers keep running.
    pub fn tick(
        &mut self,
        world: &mut World,
        active_chunks: &HashSet<(i32, i32)>,
    ) -> EntityTickResult {
        let mut result = EntityTickResult::default();
        let mut ids: Vec<i64> = self.entities.keys().copied().collect();
        ids.sort_unstable();

        for id in ids {
            let Some(mut entity) = self.entities.get(&id).cloned() else {
                continue;
            };
            if entity.kind != EntityKind::Item {
                continue;
            }
            entity.age = entity.age.saturating_add(1);
            if entity.age >= ITEM_DESPAWN_TICKS {
                result.despawned.push(id);
                continue;
            }
            if !active_chunks.contains(&entity.chunk()) {
                self.entities.insert(id, entity);
                continue;
            }

            let old_chunk = entity.chunk();
            let (ox, oy, oz) = (entity.x, entity.y, entity.z);
            step_item(world, &mut entity);
            let new_chunk = entity.chunk();
            if new_chunk != old_chunk {
                self.reindex(id, old_chunk, new_chunk);
            }

            let moved = (entity.x - ox).abs() + (entity.y - oy).abs() + (entity.z - oz).abs();
            if moved > ENTITY_MOVEMENT_EPSILON {
                result.moved.push(MovedEntity {
                    unique_id: entity.unique_id,
                    runtime_id: entity.runtime_id,
                    x: entity.x,
                    y: entity.y,
                    z: entity.z,
                    pitch: 0,
                    yaw: 0,
                    head_yaw: 0,
                    on_ground: entity.on_ground,
                    age: entity.age,
                });
            }
            self.entities.insert(id, entity);
        }

        result
    }
}

#[inline]
fn blocking_block(world: &World, x: i32, y: i32, z: i32) -> bool {
    if !(0..WORLD_HEIGHT).contains(&y) {
        return false;
    }
    let id = world.peek_block(x, y, z).0;
    id != BLOCK_AIR && !crate::blocks::is_replaceable(id)
}

/// Axis-aligned point/box test against blocking blocks. Items are tiny, so a
/// 0.25 x 0.25 x 0.25 box around the position is enough for stable resting.
fn collides(world: &World, x: f32, y: f32, z: f32) -> bool {
    let min_x = (x - ITEM_HALF_WIDTH).floor() as i32;
    let max_x = (x + ITEM_HALF_WIDTH).floor() as i32;
    let min_z = (z - ITEM_HALF_WIDTH).floor() as i32;
    let max_z = (z + ITEM_HALF_WIDTH).floor() as i32;
    let min_y = y.floor() as i32;
    let max_y = (y + ITEM_HEIGHT).floor() as i32;
    for by in min_y..=max_y {
        for bz in min_z..=max_z {
            for bx in min_x..=max_x {
                if blocking_block(world, bx, by, bz) {
                    return true;
                }
            }
        }
    }
    false
}

/// Basic item physics: gravity, drag, axis-separated horizontal collision and
/// a downward block scan so fast falls cannot tunnel through a one-block floor.
fn step_item(world: &mut World, entity: &mut Entity) {
    entity.vy = (entity.vy - GRAVITY) * DRAG;
    entity.vx *= DRAG;
    entity.vz *= DRAG;
    if entity.vx.abs() < HORIZONTAL_VELOCITY_EPSILON {
        entity.vx = 0.0;
    }
    if entity.vz.abs() < HORIZONTAL_VELOCITY_EPSILON {
        entity.vz = 0.0;
    }

    // Two substeps keep horizontal motion below one block per test.
    let dx = entity.vx / ITEM_PHYSICS_SUBSTEPS as f32;
    let dz = entity.vz / ITEM_PHYSICS_SUBSTEPS as f32;
    for _ in 0..ITEM_PHYSICS_SUBSTEPS {
        if !collides(world, entity.x + dx, entity.y, entity.z) {
            entity.x += dx;
        } else {
            entity.vx = 0.0;
        }
        if !collides(world, entity.x, entity.y, entity.z + dz) {
            entity.z += dz;
        } else {
            entity.vz = 0.0;
        }
    }

    let dy = entity.vy;
    if dy < 0.0 {
        // Scan down so even large fall steps land on the first solid block.
        let from = entity.y.floor() as i32;
        let to = (entity.y + dy).floor() as i32;
        let bx = entity.x.floor() as i32;
        let bz = entity.z.floor() as i32;
        for by in (to..=from).rev() {
            if blocking_block(world, bx, by, bz) {
                entity.y = (by + 1) as f32;
                entity.vy = 0.0;
                entity.on_ground = true;
                return;
            }
        }
        entity.y += dy;
        entity.on_ground = false;
    } else if dy > 0.0 {
        if collides(world, entity.x, entity.y + dy, entity.z) {
            entity.vy = 0.0;
        } else {
            entity.y += dy;
            entity.on_ground = false;
        }
    } else {
        entity.on_ground = blocking_block(
            world,
            entity.x.floor() as i32,
            (entity.y - GROUND_PROBE_DEPTH).floor() as i32,
            entity.z.floor() as i32,
        );
    }
}

/// Compatibility wrapper for the block-class drop registry.
#[allow(dead_code)]
pub fn block_drop(id: u8, meta: u8) -> Option<Item> {
    crate::blocks::drops(id, meta).into_iter().next()
}

impl Server {
    /// Spawn a dropped item entity at the block/player position.
    pub(crate) fn spawn_item_entity(
        &mut self,
        item: Item,
        x: f32,
        y: f32,
        z: f32,
        vx: f32,
        vy: f32,
        vz: f32,
    ) -> i64 {
        self.entities.spawn_item(item, x, y, z, vx, vy, vz)
    }

    /// Remove a chest minecart and scatter its contents as item entities.
    pub(crate) fn destroy_minecart(&mut self, id: i64) {
        // Close windows backed by this minecart before it disappears.
        let open: Vec<(SocketAddr, u8)> = self
            .players
            .iter()
            .filter_map(|(addr, p)| {
                p.open_window
                    .as_ref()
                    .filter(|w| w.owner == crate::server::player::WindowOwner::Entity(id))
                    .map(|w| (*addr, w.window_id))
            })
            .collect();
        for (addr, window_id) in open {
            if let Some(p) = self.players.get_mut(&addr) {
                p.close_container_window(window_id);
            }
            self.send_mcpe_one(addr, packets::container_close(window_id));
        }

        let Some((entity, known)) = self.entities.remove(id) else {
            return;
        };
        let chunk = entity.chunk();
        let remove = packets::remove_entity(entity.unique_id);
        for addr in known {
            self.send_mcpe_one(addr, remove.clone());
        }
        for (index, item) in entity.loot.unwrap_or_default().into_iter().enumerate() {
            let phase = index as f32 * 1.7;
            self.spawn_item_entity(
                item,
                entity.x,
                entity.y + 0.25,
                entity.z,
                phase.sin() * 0.12,
                0.18,
                phase.cos() * 0.12,
            );
        }
        self.persist_entities_at(chunk.0, chunk.1);
    }

    /// Persist the chunk record of one chest minecart.
    pub(crate) fn persist_minecart(&mut self, unique_id: i64) {
        let Some(chunk) = self.entities.minecart(unique_id).map(|e| e.chunk()) else {
            return;
        };
        self.persist_entities_at(chunk.0, chunk.1);
    }

    /// Write the live chest minecarts of one chunk back to disk.
    pub(crate) fn persist_entities_at(&mut self, cx: i32, cz: i32) {
        let entities: Vec<(u8, f32, f32, f32, Vec<Item>)> = self
            .entities
            .minecarts()
            .filter(|e| e.chunk() == (cx, cz))
            .map(|e| {
                (
                    crate::world_storage::ENTITY_KIND_MINECART_CHEST,
                    e.x,
                    e.y,
                    e.z,
                    e.loot.clone().unwrap_or_default(),
                )
            })
            .collect();
        self.world.save_entity_record(cx, cz, &entities);
    }

    /// Open the chest-minecart container for `addr`.
    pub(crate) fn open_minecart_window(&mut self, addr: SocketAddr, unique_id: i64) {
        let Some(entity) = self.entities.minecart(unique_id) else {
            return;
        };
        let slots = entity.loot.clone().unwrap_or_default();
        let player_entity_id = {
            let Some(p) = self.players.get_mut(&addr) else {
                return;
            };
            if !p.is_spawned() || p.dead {
                return;
            }
            if !p.open_container_window(
                MINECART_WINDOW_ID,
                crate::server::player::WindowOwner::Entity(unique_id),
                MINECART_WINDOW_TYPE,
                slots.clone(),
            ) {
                return;
            }
            p.entity_id
        };
        self.send_mcpe(
            addr,
            &[
                // Entity-held containers send a zero position + the entity id.
                packets::container_open(
                    MINECART_WINDOW_ID,
                    MINECART_WINDOW_TYPE,
                    0,
                    0,
                    0,
                    unique_id,
                ),
                packets::container_set_content(MINECART_WINDOW_ID, player_entity_id, &slots, &[]),
            ],
        );
    }

    /// Close the container window currently open for `addr`, if any, and put
    /// its contents back where they belong: entity loot into the minecart,
    /// container slots into the block entity, crafting grid into the inventory.
    /// Called on disconnect so open-window contents are never lost.
    pub(crate) fn close_player_window(&mut self, addr: SocketAddr) {
        use crate::server::player::{WindowOwner, WORKBENCH_WINDOW_TYPE};

        let Some(p) = self.players.get_mut(&addr) else {
            return;
        };
        let Some((window_id, owner, window_type)) = p
            .open_window
            .as_ref()
            .map(|w| (w.window_id, w.owner, w.window_type))
        else {
            return;
        };
        let Some(slots) = p.close_container_window(window_id) else {
            return;
        };
        match owner {
            WindowOwner::Entity(entity_id) => self.entities.set_minecart_loot(entity_id, slots),
            WindowOwner::Block(pos) => {
                if window_type == WORKBENCH_WINDOW_TYPE {
                    self.return_window_items(addr, pos, slots);
                } else {
                    self.world.set_block_entity(pos, slots);
                }
            }
        }
        self.send_mcpe_one(addr, packets::container_close(window_id));
    }

    /// Modern tick hook: physics, movement broadcast, pickup and per-player
    /// visibility diff against the already-sent chunk view.
    pub(crate) fn tick_entities(&mut self) {
        let _prof = crate::profiler::scope("server.tick_entities");

        // Chunk entity records loaded from disk: spawn each stored minecart
        // once (visibility streaming takes care of sending it to players).
        for (_, data) in self.world.take_pending_entity_loads() {
            let Some(stored) = crate::world_storage::decode_entities(&data) else {
                continue;
            };
            for (kind, x, y, z, loot) in stored {
                if kind != crate::world_storage::ENTITY_KIND_MINECART_CHEST {
                    continue;
                }
                if self.entities.minecart_at(x, y, z).is_some() {
                    continue;
                }
                self.entities.spawn_minecart_chest(loot, x, y, z);
            }
        }

        // Chest minecarts requested by population passes. Generation runs on
        // workers, so the world only queues the request; loot and entity ids
        // are created here on the game thread.
        for spawn in self.world.take_pending_minecart_spawns() {
            // A stored minecart already occupies this spot after a reload.
            if self
                .entities
                .minecart_at(spawn.x, spawn.y, spawn.z)
                .is_some()
            {
                continue;
            }
            let loot = crate::server::loot::mineshaft_loot(spawn.loot_seed);
            self.entities
                .spawn_minecart_chest(loot, spawn.x, spawn.y, spawn.z);
            let chunk = ((spawn.x.floor() as i32) >> 4, (spawn.z.floor() as i32) >> 4);
            self.persist_entities_at(chunk.0, chunk.1);
        }

        // Containers filled by structures (village chests, bonus chest).
        for spawn in self.world.take_pending_container_spawns() {
            use crate::worldgen::block_access::StructureLoot;
            let loot = match spawn.loot {
                StructureLoot::VillageBlacksmith => {
                    crate::server::loot::village_blacksmith_loot(spawn.seed)
                }
                StructureLoot::VillageHouse => crate::server::loot::village_house_loot(spawn.seed),
                StructureLoot::SpawnBonusChest => {
                    crate::server::loot::spawn_bonus_chest_loot(spawn.seed)
                }
            };
            let pos = (spawn.x, spawn.y, spawn.z);
            // Never overwrite a container that already has contents.
            if self.world.block_entity(pos).is_none() {
                self.world.set_block_entity(pos, loot);
            }
        }

        // Rebuild the active chunk set only when there are item entities to
        // simulate: it is a union over every player's sent chunks.
        let active_chunks: HashSet<(i32, i32)> = if self.entities.items().next().is_some() {
            self.players
                .values()
                .filter(|p| p.is_spawned())
                .flat_map(|p| p.sent_chunks.iter().copied())
                .collect()
        } else {
            HashSet::new()
        };

        let tick = self.entities.tick(&mut self.world, &active_chunks);
        for id in tick.despawned {
            if let Some((entity, known)) = self.entities.remove(id) {
                let pkt: Arc<[u8]> = packets::remove_entity(entity.unique_id).into();
                for addr in known {
                    self.send_mcpe_shared_one(addr, Arc::clone(&pkt));
                }
            }
        }
        for moved in tick.moved {
            // 10 Hz movement is enough for dropped items and halves packet use.
            if moved.age % ITEM_POSITION_PACKET_INTERVAL_TICKS != 0 {
                continue;
            }
            let pkt: Arc<[u8]> = packets::move_entity(packets::MoveEntityInput {
                runtime_id: moved.runtime_id,
                x: moved.x,
                y: moved.y,
                z: moved.z,
                pitch: moved.pitch,
                head_yaw: moved.head_yaw,
                yaw: moved.yaw,
                on_ground: moved.on_ground,
                teleported: false,
            })
            .into();
            for addr in self.entities.known_players(moved.unique_id) {
                self.send_mcpe_shared_one(addr, Arc::clone(&pkt));
            }
        }

        self.tick_item_pickups();

        let addrs: Vec<SocketAddr> = self.players.keys().copied().collect();
        for addr in addrs {
            self.sync_entities(addr);
        }
    }

    pub(crate) fn sync_entities(&mut self, addr: SocketAddr) {
        if self.entities.is_empty() {
            return;
        }
        let entity_epoch = self.entities.epoch();
        let Some(player) = self.players.get(&addr) else {
            return;
        };
        if !player.is_spawned() {
            return;
        }
        // Skip the visibility diff when neither the entity set nor the chunk
        // view changed since the last sync.
        if player.synced_entity_epoch == entity_epoch
            && player.synced_chunk_gen == player.chunk_view_gen
        {
            return;
        }
        let chunk_gen = player.chunk_view_gen;
        let packets_out = self.entities.sync_visibility(addr, &player.sent_chunks);
        if let Some(p) = self.players.get_mut(&addr) {
            p.synced_entity_epoch = entity_epoch;
            p.synced_chunk_gen = chunk_gen;
        }
        if !packets_out.is_empty() {
            self.send_mcpe(addr, &packets_out);
        }
    }

    /// Try to pick up nearby item entities. The inventory check is done before
    /// removing the entity, so a full inventory leaves the stack in the world.
    fn tick_item_pickups(&mut self) {
        type PickupCandidate = (i64, Item, (i32, i32), f32, f32, f32);
        let candidates: Vec<PickupCandidate> = self
            .entities
            .items()
            .filter(|e| e.age >= ITEM_PICKUP_DELAY)
            .filter_map(|e| {
                e.item
                    .as_ref()
                    .map(|item| (e.unique_id, item.clone(), e.chunk(), e.x, e.y, e.z))
            })
            .collect();

        for (id, item, chunk, x, y, z) in candidates {
            let Some(addr) = self
                .players
                .iter()
                .find(|(_, p)| {
                    p.is_spawned()
                        && p.sent_chunks.contains(&chunk)
                        && {
                            let dx = p.x - x;
                            let dy = (p.y + PLAYER_ITEM_PICKUP_Y_OFFSET) - y;
                            let dz = p.z - z;
                            dx * dx + dy * dy + dz * dz <= ITEM_PICKUP_RADIUS * ITEM_PICKUP_RADIUS
                        }
                        && p.can_accept_item(&item)
                })
                .map(|(addr, _)| *addr)
            else {
                continue;
            };

            let Some(entity) = self.entities.get(id) else {
                continue;
            };
            let item = match &entity.item {
                Some(item) => item.clone(),
                None => continue,
            };

            let Some(player) = self.players.get_mut(&addr) else {
                continue;
            };
            if !player.add_item(item) {
                continue;
            }
            let player_runtime_id = player.runtime_id;
            let content = packets::container_set_content(
                0,
                player.entity_id,
                &player.inventory,
                &player.hotbar,
            );

            let Some((entity, mut known)) = self.entities.remove(id) else {
                continue;
            };
            let take = packets::take_item_entity(player_runtime_id, entity.runtime_id);
            let remove = packets::remove_entity(entity.unique_id);
            known.push(addr);
            known.sort_unstable();
            known.dedup();
            for target in known {
                self.send_mcpe(target, &[take.clone(), remove.clone()]);
            }
            self.send_mcpe_one(addr, content);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use protocol::ids;

    fn addr() -> SocketAddr {
        "127.0.0.1:19132".parse().unwrap()
    }

    #[test]
    fn ids_are_monotonic_and_never_zero() {
        let mut alloc = EntityIdAllocator::new();
        let (uid, rid) = alloc.allocate();
        assert_eq!(uid, 1);
        assert_eq!(rid, 1);
        let (uid2, rid2) = alloc.allocate();
        assert_eq!(uid2, 2);
        assert_eq!(rid2, 2);
    }

    #[test]
    fn entity_set_changes_bump_the_epoch() {
        let mut manager = EntityManager::new();
        let start = manager.epoch();
        let id = manager.spawn_item(Item::new(1, 0, 1), 0.5, 64.0, 0.5, 0.0, 0.0, 0.0);
        let spawned = manager.epoch();
        assert!(spawned > start);
        let _ = manager.remove(id);
        assert!(manager.epoch() > spawned);
    }

    #[test]
    fn minecart_chest_streams_add_entity_and_keeps_loot() {
        let mut manager = EntityManager::new();
        let id = manager.spawn_minecart_chest(vec![Item::new(263, 0, 2)], 1.5, 64.5, 1.5);
        let entity = manager.get(id).unwrap();
        assert_eq!(entity.kind, EntityKind::MinecartChest);
        let packets = entity.add_packets();
        assert_eq!(packets.len(), 1);
        assert_eq!(packets[0][0], ids::ADD_ENTITY);

        let (removed, _) = manager.remove(id).unwrap();
        assert_eq!(removed.loot.unwrap(), vec![Item::new(263, 0, 2)]);
    }

    #[test]
    fn visibility_follows_sent_chunks() {
        let mut manager = EntityManager::new();
        let id = manager.spawn_item(Item::new(1, 0, 1), 1.5, 64.0, 1.5, 0.0, 0.0, 0.0);
        let addr = addr();
        let mut sent = HashSet::new();

        // Entity exists but its chunk was never sent: no packets, not known.
        assert!(manager.sync_visibility(addr, &sent).is_empty());

        sent.insert((0, 0));
        let add = manager.sync_visibility(addr, &sent);
        // Item entities are sent as AddItemEntity + SetEntityData (LiteCore
        // parity; AddItemEntity carries no metadata of its own).
        assert_eq!(add.len(), 2);
        assert_eq!(add[0][0], ids::ADD_ITEM_ENTITY);
        assert_eq!(add[1][0], ids::SET_ENTITY_DATA);

        // Re-sync is a no-op (no duplicate adds).
        assert!(manager.sync_visibility(addr, &sent).is_empty());

        // Leaving the chunk removes it from the client.
        sent.clear();
        let remove = manager.sync_visibility(addr, &sent);
        assert_eq!(remove.len(), 1);
        assert_eq!(remove[0][0], ids::REMOVE_ENTITY);
        assert!(manager.get(id).is_some());
    }

    #[test]
    fn removal_reports_players_that_knew_the_entity() {
        let mut manager = EntityManager::new();
        let id = manager.spawn_item(Item::new(1, 0, 1), 0.5, 64.0, 0.5, 0.0, 0.0, 0.0);
        let addr = addr();
        let mut sent = HashSet::new();
        sent.insert((0, 0));
        let _ = manager.sync_visibility(addr, &sent);

        let (entity, known) = manager.remove(id).unwrap();
        assert_eq!(entity.unique_id, id);
        assert_eq!(known, vec![addr]);
        assert!(manager.get(id).is_none());
        assert!(manager.sync_visibility(addr, &sent).is_empty());
    }

    #[test]
    fn block_drop_maps_common_blocks() {
        assert_eq!(block_drop(0, 0), None);
        assert_eq!(block_drop(1, 0).unwrap().id, 4); // stone -> cobblestone
        assert_eq!(block_drop(2, 0).unwrap().id, 3); // grass -> dirt
        assert_eq!(block_drop(16, 0).unwrap().id, 263); // coal ore -> coal
        assert_eq!(block_drop(56, 0).unwrap().id, 264); // diamond ore
        assert_eq!(block_drop(129, 0).unwrap().id, 388); // emerald ore
    }

    #[test]
    fn nearby_unstreamed_items_merge_into_one_stack() {
        let mut manager = EntityManager::new();
        let a = manager.spawn_item(Item::new(5, 0, 1), 0.5, 64.0, 0.5, 0.0, 0.0, 0.0);
        let b = manager.spawn_item(Item::new(5, 0, 1), 0.75, 64.0, 0.75, 0.0, 0.0, 0.0);
        assert_eq!(a, b);
        assert_eq!(manager.get(a).unwrap().item.as_ref().unwrap().count, 2);
        assert_eq!(manager.items().count(), 1);
    }

    #[test]
    fn seen_items_do_not_merge_without_resend() {
        let mut manager = EntityManager::new();
        let a = manager.spawn_item(Item::new(5, 0, 1), 0.5, 64.0, 0.5, 0.0, 0.0, 0.0);
        let addr = addr();
        let mut sent = HashSet::new();
        sent.insert((0, 0));
        let _ = manager.sync_visibility(addr, &sent);

        let b = manager.spawn_item(Item::new(5, 0, 1), 0.75, 64.0, 0.75, 0.0, 0.0, 0.0);
        assert_ne!(a, b);
        assert_eq!(manager.get(a).unwrap().item.as_ref().unwrap().count, 1);
        assert_eq!(manager.get(b).unwrap().item.as_ref().unwrap().count, 1);
    }
}
