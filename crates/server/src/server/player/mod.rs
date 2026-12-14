//! Player/session state and small gameplay helpers.

pub mod adventure;
pub mod armor;
pub mod chunks;
pub mod combat;
pub mod crafting;
pub mod fall;
pub mod gamemode;
pub mod geometry;
pub mod inventory;
pub mod metadata;
pub mod movement;
pub mod permissions;
pub mod persistence;
pub mod session;
pub mod stack;
pub mod vanilla_data;

pub use crate::math::face_offset;
pub use combat::DamageCause;
pub use fall::fall_damage;
pub use geometry::normalize_hotbar;
pub use inventory::{creative_items, InventoryTransactionResult, PendingInventoryTransaction};
pub use permissions::default_permissions;

use protocol::types::{self, Item};
use std::collections::{HashSet, VecDeque};
use std::hash::BuildHasherDefault;
use std::sync::Arc;

type FxHashSet<V> = HashSet<V, BuildHasherDefault<crate::world::FxHasher>>;

pub const DEFAULT_RADIUS: i32 = 4;
pub const MAX_RADIUS: i32 = 8;
pub const MAX_STACK: usize = 64;
pub const MAX_HEALTH: i32 = 20;
/// Clearance below the world floor before void damage starts.
pub const VOID_DAMAGE_Y: f32 = -8.0;

/// Player state.
///
/// LiteCore-like responsibilities are kept on the player:
/// - chunk view: `used_chunks`/`sent_chunks` + `load_queue`/`chunk_queue`
/// - spawn/login lifecycle flags
/// - position/inventory/permissions helpers
///
/// What a container window belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowOwner {
    /// Entity-held container (chest minecart): unique entity id.
    Entity(i64),
    /// Block-held container (crafting table, chest): block position.
    Block((i32, i32, i32)),
}

/// A container window (chest minecart, crafting table) open for one player.
#[derive(Debug, Clone)]
pub struct OpenWindow {
    pub window_id: u8,
    pub owner: WindowOwner,
    /// `InventoryNetworkIds` window type used by `ContainerOpen`.
    pub window_type: u8,
    /// Server-authoritative container slots, as last confirmed with the client.
    pub slots: Vec<Item>,
}

/// `InventoryNetworkIds::WORKBENCH`.
pub const WORKBENCH_WINDOW_TYPE: u8 = 1;
/// Nine crafting grid slots plus the result slot.
pub const WORKBENCH_SLOTS: usize = 10;
pub const WORKBENCH_RESULT_SLOT: usize = 9;

/// Constructor parameters for [`Player::new`].
#[derive(Debug, Clone)]
pub struct PlayerInit {
    pub name: String,
    pub uuid_wire: [u8; 16],
    pub entity_id: i64,
    pub runtime_id: u64,
    pub pos: (f32, f32, f32),
    pub gamemode: i32,
}

pub struct Player {
    pub name: String,
    pub uuid_wire: [u8; 16],
    pub entity_id: i64,
    pub runtime_id: u64,

    // Position / movement
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub pitch: f32,
    pub yaw: f32,
    pub head_yaw: f32,
    pub on_ground: bool,
    /// Runtime id of the entity this player is riding, or 0.
    pub riding_runtime_id: u64,
    /// `PlayerInput` state (used for vehicle/minecart input and sneaking).
    pub input_motion: (f32, f32),
    pub jumping: bool,
    pub sneaking: bool,
    pub sprinting: bool,
    pub gliding: bool,
    /// True between `UseItem` and `RELEASE_ITEM`; maps to the action metadata flag.
    pub using_item: bool,
    /// Client-requested flight state; only honoured in creative/spectator.
    pub flying: bool,
    /// Client preference toggling automatic jumping; default on (PocketMine parity).
    /// Reported in `AdventureSettings`, not a server-authoritative ability.
    pub auto_jump: bool,
    /// Teleport waiting for its destination chunk to reach the client.
    pub pending_teleport: Option<movement::PendingTeleport>,
    /// Last `ShowCredits` status sent by the client.
    pub credits_status: i32,
    /// Per-player title animation timings, set by `/title <player> times`.
    pub title_fade_in: i32,
    pub title_stay: i32,
    pub title_fade_out: i32,
    /// `PlayerAction::ACTION_START_BREAK` start tick; `None` when not breaking.
    pub last_break_tick: Option<i64>,
    /// Position paired with `last_break_tick`; `RemoveBlock` must match it.
    pub last_break_position: Option<(i32, i32, i32)>,

    // Game state
    pub gamemode: i32,
    pub is_op: bool,
    pub permissions: HashSet<String>,
    pub inventory: [Item; 36],
    /// Armor slots: [helmet, chestplate, leggings, boots].
    pub armor: [Item; 4],
    /// A container window (chest minecart) currently open for this player.
    pub open_window: Option<OpenWindow>,
    /// Pending server-validated inventory transaction group (never trusted raw).
    pub current_transaction: Vec<PendingInventoryTransaction>,
    /// Creation time of the current transaction group; stale groups expire.
    pub current_transaction_started: Option<std::time::Instant>,
    pub hotbar: [i32; 9],
    pub held_slot: u8,
    pub health: i32,
    pub dead: bool,
    /// Accumulated downward distance since the last ground contact.
    pub fall_distance: f32,
    pub void_damage_ticks: u32,
    pub lava_damage_ticks: u32,

    // Chunk view (LiteCore: usedChunks + loadQueue)
    pub radius: i32,
    pub chunk_queue: VecDeque<(i32, i32)>,
    pub sent_chunks: FxHashSet<(i32, i32)>,
    /// Bumped whenever `sent_chunks` changes, so entity sync can be skipped
    /// when the view is unchanged.
    pub chunk_view_gen: u64,
    /// Entity manager epoch at the last visibility sync.
    pub synced_entity_epoch: u64,
    /// Chunk view generation at the last visibility sync.
    pub synced_chunk_gen: u64,

    // Login / presentation
    /// Bedrock login edition byte (protocol 113 Pocket uses 0).
    pub edition: u8,
    /// Client identity public key from the login chain (base64 SPKI DER).
    pub identity_public_key: Option<String>,
    /// Active MCPE connection encryption, once the handshake completed.
    pub cipher: Option<protocol::encryption::CipherPair>,
    /// Waiting for `ClientToServerHandshake` before the login flow continues.
    pub awaiting_encryption_ack: bool,
    /// Client-provided random identifier; never used for authentication.
    pub client_random_id: i64,
    pub skin_id: String,
    pub skin: Vec<u8>,

    // Lifecycle
    pub spawned: bool,
    pub completed_login: bool,

    // Outbound packet buffer
    pub outbox: Vec<Arc<[u8]>>,
    /// Cached queued bytes so packet insertion does not rescan the whole outbox.
    pub outbox_bytes: usize,
    /// Cached number of `FULL_CHUNK_DATA` packets in the outbox (backpressure).
    pub outbox_chunks: usize,
    /// Consecutive outbox-overflow trims; used to disconnect stalled clients.
    pub outbox_pressure: u8,
}

impl Player {
    /// Authoritative crafting (`CraftingEvent`). Server owns recipe table;
    /// client-selected output only matches; ingredients + result atomic;
    /// returns `true` if a recipe applied. `window_id==0`, spawned, not dead.
    pub fn apply_crafting(&mut self, i: &protocol::packets::CraftingEventInput) -> bool {
        if !self.is_spawned() || self.dead || i.window_id != 0 {
            return false;
        }
        let Some(recipe) = crafting::match_recipe(&i.input, &i.output, i.window_id) else {
            return false;
        };
        crafting::apply_recipe(self, recipe)
    }

    /// `CraftingEvent` from an open workbench window: the ingredients live in
    /// the server-tracked crafting grid, not in the player inventory.
    pub fn apply_crafting_from_window(
        &mut self,
        i: &protocol::packets::CraftingEventInput,
    ) -> bool {
        if !self.is_spawned() || self.dead {
            return false;
        }
        let Some(window) = self.open_window.as_ref() else {
            return false;
        };
        if window.window_id != i.window_id || window.window_type != WORKBENCH_WINDOW_TYPE {
            return false;
        }
        let grid: Vec<Item> = window
            .slots
            .iter()
            .take(WORKBENCH_RESULT_SLOT)
            .filter(|item| !item.is_air())
            .cloned()
            .collect();
        if grid.is_empty() {
            return false;
        }
        // The client may echo the grid in `input`; when it does, it must match.
        let claimed: Vec<Item> = i
            .input
            .iter()
            .filter(|item| !item.is_air())
            .cloned()
            .collect();
        if !claimed.is_empty() && !Self::same_item_multiset(&claimed, &grid) {
            return false;
        }
        let Some(recipe) = crafting::match_recipe(&grid, &i.output, 0) else {
            return false;
        };
        let (out_id, out_damage, out_count) = recipe.result;
        if !self.add_item(Item::new(out_id, out_damage, out_count)) {
            return false;
        }
        if let Some(window) = self.open_window.as_mut() {
            for slot in window.slots.iter_mut().take(WORKBENCH_RESULT_SLOT) {
                *slot = Item::AIR;
            }
            window.slots[WORKBENCH_RESULT_SLOT] = Item::AIR;
        }
        true
    }

    /// Whether two item lists hold the same `(id, damage, count)` multiset.
    fn same_item_multiset(a: &[Item], b: &[Item]) -> bool {
        let key = |list: &[Item]| {
            let mut v: Vec<(i32, i16, u8)> =
                list.iter().map(|i| (i.id, i.damage, i.count)).collect();
            v.sort_unstable();
            v
        };
        key(a) == key(b)
    }

    pub fn new(init: PlayerInit) -> Self {
        let PlayerInit {
            name,
            uuid_wire,
            entity_id,
            runtime_id,
            pos,
            gamemode,
        } = init;
        Self {
            name,
            uuid_wire,
            entity_id,
            runtime_id,
            x: pos.0,
            y: pos.1,
            z: pos.2,
            pitch: 0.0,
            yaw: 0.0,
            head_yaw: 0.0,
            on_ground: false,
            riding_runtime_id: 0,
            input_motion: (0.0, 0.0),
            jumping: false,
            sneaking: false,
            sprinting: false,
            gliding: false,
            using_item: false,
            flying: gamemode == 3, // spectators are always flying (PocketMine parity)
            auto_jump: true,
            pending_teleport: None,
            credits_status: 0,
            title_fade_in: 10,
            title_stay: 70,
            title_fade_out: 20,
            last_break_tick: None,
            last_break_position: None,
            gamemode,
            is_op: false,
            permissions: default_permissions(),
            inventory: std::array::from_fn(|_| Item::AIR),
            armor: std::array::from_fn(|_| Item::AIR),
            open_window: None,
            current_transaction: Vec::new(),
            current_transaction_started: None,
            // Default hotbar links: hotbar slot i selects inventory slot i.
            hotbar: std::array::from_fn(|i| i as i32),
            held_slot: 0,
            health: MAX_HEALTH,
            dead: false,
            fall_distance: 0.0,
            void_damage_ticks: 0,
            lava_damage_ticks: 0,
            edition: 0,
            identity_public_key: None,
            cipher: None,
            awaiting_encryption_ack: false,
            client_random_id: 0,
            skin_id: "Standard_Custom".to_string(),
            skin: Vec::new(),
            radius: DEFAULT_RADIUS,
            chunk_queue: VecDeque::new(),
            sent_chunks: FxHashSet::default(),
            chunk_view_gen: 0,
            synced_entity_epoch: 0,
            synced_chunk_gen: 0,
            spawned: false,
            completed_login: false,
            outbox: Vec::new(),
            outbox_bytes: 0,
            outbox_chunks: 0,
            outbox_pressure: 0,
        }
    }

    // --- Position ---

    pub fn eye_y(&self) -> f32 {
        self.y + types::PLAYER_EYE_HEIGHT
    }

    /// Append packets to the outbox, keeping cached counters in sync.
    pub fn outbox_extend(&mut self, packets: &[Arc<[u8]>]) {
        for packet in packets {
            if packet.first() == Some(&protocol::ids::FULL_CHUNK_DATA) {
                self.outbox_chunks += 1;
            }
            self.outbox_bytes = self.outbox_bytes.saturating_add(packet.len());
        }
        self.outbox.extend(packets.iter().cloned());
    }

    /// Push one packet into the outbox, keeping cached counters in sync.
    pub fn outbox_push(&mut self, packet: Arc<[u8]>) {
        self.outbox_extend(std::slice::from_ref(&packet));
    }

    /// Take the outbox, resetting cached counters.
    pub fn take_outbox(&mut self) -> Vec<Arc<[u8]>> {
        self.outbox_bytes = 0;
        self.outbox_chunks = 0;
        std::mem::take(&mut self.outbox)
    }

    /// Recompute cached outbox counters after a bulk edit.
    pub fn recount_outbox(&mut self) {
        self.outbox_bytes = self.outbox.iter().map(|pkt| pkt.len()).sum();
        self.outbox_chunks = self
            .outbox
            .iter()
            .filter(|pkt| pkt.first() == Some(&protocol::ids::FULL_CHUNK_DATA))
            .count();
    }

    // --- Health / combat ---

    // --- Chunk view (LiteCore-like) ---

    /// Rebuild the current view like LiteCore's `orderChunks`: the load queue
    /// is replaced from the new center, already-used chunks inside the view
    /// remain used, and chunks outside the view become eligible again later.
    fn order_chunks_around(&mut self, cx: i32, cz: i32) {
        let radius = self.radius;
        self.sent_chunks
            .retain(|&(sx, sz)| chunk_in_view(cx, cz, sx, sz, radius));

        self.chunk_queue = build_chunk_queue(cx, cz, radius)
            .into_iter()
            .filter(|chunk| !self.sent_chunks.contains(chunk))
            .collect();
        self.chunk_view_gen = self.chunk_view_gen.wrapping_add(1);
    }

    // --- Lifecycle ---

    pub fn start_breaking(&mut self, tick: i64, position: (i32, i32, i32)) {
        self.last_break_tick = Some(tick);
        self.last_break_position = Some(position);
    }

    pub fn stop_breaking(&mut self) {
        self.last_break_tick = None;
        self.last_break_position = None;
    }

    // --- Gameplay / inventory ---

    fn can_execute_inventory_transaction(&self, creative: bool) -> bool {
        self.can_execute_mixed_transaction(creative)
    }

    fn can_execute_mixed_transaction(&self, creative: bool) -> bool {
        if self.current_transaction.is_empty() {
            return false;
        }
        let mut need = Vec::new();
        let mut have = Vec::new();
        for tx in &self.current_transaction {
            let source = if tx.slot < 36 {
                self.inventory.get(tx.slot)
            } else if (100..104).contains(&tx.slot) {
                self.armor.get(tx.slot - 100)
            } else if tx.slot >= inventory::CONTAINER_SLOT_BASE {
                self.open_window
                    .as_ref()
                    .and_then(|w| w.slots.get(tx.slot - inventory::CONTAINER_SLOT_BASE))
            } else {
                None
            };
            if source != Some(&tx.source_item) {
                return false;
            }
            if !tx.target_item.is_air() {
                need.push(tx.target_item.clone());
            }
            if !tx.source_item.is_air() {
                have.push(tx.source_item.clone());
            }
        }
        match_inventory_items(&mut need, &mut have);
        // Creative players may create/delete items from the creative menu,
        // exactly like PMMP's `isCreative(true)` bypass.
        creative || (need.is_empty() && have.is_empty())
    }
}

fn match_inventory_items(need: &mut Vec<Item>, have: &mut Vec<Item>) {
    // Keep item identity, including raw NBT and placement/destroy restrictions.
    for need_item in need.iter_mut() {
        let mut j = 0;
        while j < have.len() {
            if need_item.id == have[j].id
                && need_item.damage == have[j].damage
                && need_item.nbt == have[j].nbt
                && need_item.can_place_on == have[j].can_place_on
                && need_item.can_destroy == have[j].can_destroy
            {
                let amount = need_item.count.min(have[j].count);
                need_item.count -= amount;
                have[j].count -= amount;
                if have[j].count == 0 {
                    have.remove(j);
                    continue;
                }
                if need_item.count == 0 {
                    break;
                }
            }
            j += 1;
        }
    }
    need.retain(|item| item.count > 0);
}

pub fn build_chunk_queue(cx: i32, cz: i32, radius: i32) -> VecDeque<(i32, i32)> {
    let radius = radius.max(0);
    let mut ordered = VecDeque::with_capacity(((radius as usize) * (radius as usize)) * 4);
    let radius_squared = i64::from(radius) * i64::from(radius);
    for x in 0..radius {
        for z in 0..=x {
            if i64::from(x) * i64::from(x) + i64::from(z) * i64::from(z) > radius_squared {
                break;
            }

            ordered.push_back((cx + x, cz + z));
            ordered.push_back((cx - x - 1, cz + z));
            ordered.push_back((cx + x, cz - z - 1));
            ordered.push_back((cx - x - 1, cz - z - 1));

            if x != z {
                ordered.push_back((cx + z, cz + x));
                ordered.push_back((cx - z - 1, cz + x));
                ordered.push_back((cx + z, cz - x - 1));
                ordered.push_back((cx - z - 1, cz - x - 1));
            }
        }
    }
    ordered
}

/// LiteCore's circle is centered between chunk coordinates: positive offsets
/// use `0..radius`, negative offsets use `-1..-radius`.
fn chunk_in_view(cx: i32, cz: i32, x: i32, z: i32, radius: i32) -> bool {
    let dx = i64::from(x) - i64::from(cx);
    let dz = i64::from(z) - i64::from(cz);
    let offset_x = if dx >= 0 { dx } else { -dx - 1 };
    let offset_z = if dz >= 0 { dz } else { -dz - 1 };
    let radius = i64::from(radius.max(0));
    offset_x < radius
        && offset_z < radius
        && offset_x * offset_x + offset_z * offset_z <= radius * radius
}

pub fn sanitize_name(name: &str) -> String {
    let c: String = name.chars().filter(|c| !c.is_control()).take(32).collect();
    let c = c.trim().to_string();
    if c.is_empty() {
        "Player".into()
    } else {
        c
    }
}

pub fn random_uuid_wire(name: &str) -> [u8; 16] {
    let h1 = simple_hash(name.as_bytes());
    let h2 = simple_hash(&h1.to_be_bytes());
    let mut b = [0u8; 16];
    b[0..8].copy_from_slice(&h1.to_be_bytes());
    b[8..16].copy_from_slice(&h2.to_be_bytes());
    b[6] = (b[6] & 0x0f) | 0x30;
    b[8] = (b[8] & 0x3f) | 0x80;
    types::uuid_wire_from_be(&b)
}

fn simple_hash(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in data {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player() -> Player {
        Player::new(PlayerInit {
            name: "Tester".into(),
            uuid_wire: [0u8; 16],
            entity_id: 1,
            runtime_id: 1,
            pos: (0.0, 64.0, 0.0),
            gamemode: 0,
        })
    }

    #[test]
    fn add_item_stacks_before_using_empty_slots() {
        let mut p = player();
        p.inventory[0] = Item::new(5, 0, 60);
        assert!(p.add_item(Item::new(5, 0, 10)));
        assert_eq!(p.inventory[0], Item::new(5, 0, 64));
        assert_eq!(p.inventory[1], Item::new(5, 0, 6));
    }

    #[test]
    fn container_window_take_is_atomic_with_inventory() {
        let mut p = player();
        assert!(p.open_container_window(
            1,
            WindowOwner::Entity(42),
            10,
            vec![Item::new(263, 0, 2)]
        ));
        // Taking from the chest alone is unbalanced: the matching inventory
        // gain must arrive in the same transaction group.
        assert_eq!(
            p.apply_container_window_slot(1, 0, Item::AIR),
            InventoryTransactionResult::Pending
        );
        assert_eq!(
            p.open_window.as_ref().unwrap().slots[0],
            Item::new(263, 0, 2)
        );
        // The client reports the destination inventory slot.
        assert_eq!(
            p.apply_container_set_slot_transaction(0, Item::new(263, 0, 2)),
            InventoryTransactionResult::Applied
        );
        assert!(p.open_window.as_ref().unwrap().slots[0].is_air());
        assert_eq!(p.inventory[0], Item::new(263, 0, 2));
    }

    #[test]
    fn container_window_rejects_free_items() {
        let mut p = player();
        assert!(p.open_container_window(
            1,
            WindowOwner::Entity(42),
            10,
            vec![Item::new(263, 0, 2)]
        ));
        // Clearing the chest without receiving the stack in the inventory must
        // not execute: the group stays pending and nothing is committed.
        assert_eq!(
            p.apply_container_window_slot(1, 0, Item::AIR),
            InventoryTransactionResult::Pending
        );
        assert!(!p.open_window.as_ref().unwrap().slots[0].is_air());
        // A window the player does not have open is rejected outright.
        assert_eq!(
            p.apply_container_window_slot(2, 0, Item::AIR),
            InventoryTransactionResult::Rejected
        );
    }

    #[test]
    fn closing_container_window_drops_pending_group() {
        let mut p = player();
        assert!(p.open_container_window(
            1,
            WindowOwner::Entity(42),
            10,
            vec![Item::new(263, 0, 2)]
        ));
        assert_eq!(
            p.apply_container_window_slot(1, 0, Item::AIR),
            InventoryTransactionResult::Pending
        );
        let slots = p.close_container_window(1).unwrap();
        assert_eq!(slots[0], Item::new(263, 0, 2));
        assert!(p.current_transaction.is_empty());
        assert!(p.open_window.is_none());
    }

    #[test]
    fn workbench_crafts_from_the_open_grid() {
        let mut p = player();
        p.spawned = true;
        p.inventory[0] = Item::new(5, 0, 2); // two oak planks
        assert!(p.open_container_window(
            1,
            WindowOwner::Block((10, 64, 10)),
            WORKBENCH_WINDOW_TYPE,
            vec![Item::AIR; WORKBENCH_SLOTS],
        ));
        // Move the planks into the grid: container gain + inventory loss.
        assert_eq!(
            p.apply_container_window_slot(1, 0, Item::new(5, 0, 2)),
            InventoryTransactionResult::Pending
        );
        assert_eq!(
            p.apply_container_set_slot_transaction(0, Item::AIR),
            InventoryTransactionResult::Applied
        );
        assert_eq!(p.open_window.as_ref().unwrap().slots[0], Item::new(5, 0, 2));

        // Taking the result consumes the grid, not the inventory.
        let ev = protocol::packets::CraftingEventInput {
            window_id: 1,
            recipe_type: 0,
            recipe_id: 0,
            uuid: [0; 16],
            input: vec![],
            output: vec![Item::new(280, 0, 4)], // sticks
        };
        assert!(p.apply_crafting_from_window(&ev));
        assert_eq!(p.count_items(280, 0), 4);
        assert!(p
            .open_window
            .as_ref()
            .unwrap()
            .slots
            .iter()
            .all(|slot| slot.is_air()));
        // A window that is not open cannot craft.
        assert!(!p.apply_crafting_from_window(&ev));
    }

    #[test]
    fn workbench_preview_matches_the_grid() {
        let planks = vec![Item::new(5, 0, 1), Item::new(5, 0, 1)];
        assert_eq!(crafting::workbench_result(&planks), Item::new(280, 0, 4));
        assert_eq!(crafting::workbench_result(&[]), Item::AIR);
    }

    #[test]
    fn creative_items_come_from_the_reference_list() {
        let items = inventory::creative_items();
        assert!(
            items.len() > 700,
            "creative list too small: {}",
            items.len()
        );
        assert!(items
            .iter()
            .all(|i| i.id > 0 && i.count >= 1 && !i.is_air()));
        assert!(items.iter().any(|i| i.id == 1), "stone missing");
        assert!(
            items.iter().any(|i| i.id == 5 && i.damage == 1),
            "spruce planks variant missing"
        );
    }

    #[test]
    fn add_item_is_atomic_when_inventory_is_full() {
        let mut p = player();
        for slot in p.inventory.iter_mut() {
            *slot = Item::new(1, 0, MAX_STACK as u8);
        }
        let before = p.inventory.clone();
        assert!(!p.add_item(Item::new(2, 0, 1)));
        assert_eq!(p.inventory, before);

        // No room in matching stacks either.
        p.inventory[0] = Item::new(1, 0, MAX_STACK as u8 - 1);
        assert!(!p.add_item(Item::new(1, 0, 2)));
        assert_eq!(p.inventory[0].count, MAX_STACK as u8 - 1);
    }

    #[test]
    fn take_items_removes_across_stacks_and_clears_empty() {
        let mut p = player();
        p.inventory[0] = Item::new(5, 0, 3);
        p.inventory[1] = Item::new(5, 0, 4);
        assert_eq!(p.count_items(5, 0), 7);
        assert_eq!(p.take_items(5, 0, 5), 5);
        assert_eq!(p.inventory[0], Item::AIR);
        assert_eq!(p.inventory[1], Item::new(5, 0, 2));
        assert_eq!(p.count_items(5, 0), 2);
    }

    #[test]
    fn inventory_transaction_requires_a_balanced_group() {
        let mut p = player();
        p.inventory[0] = Item::new(5, 0, 10);
        assert_eq!(
            p.apply_container_set_slot_transaction(0, Item::AIR),
            InventoryTransactionResult::Pending
        );
        // Nothing is applied until the matching destination transaction arrives.
        assert_eq!(p.inventory[0], Item::new(5, 0, 10));
        assert_eq!(
            p.apply_container_set_slot_transaction(1, Item::new(5, 0, 10)),
            InventoryTransactionResult::Applied
        );
        assert_eq!(p.inventory[0], Item::AIR);
        assert_eq!(p.inventory[1], Item::new(5, 0, 10));
    }

    #[test]
    fn inventory_transaction_never_applies_unearned_items() {
        let mut p = player();
        assert_eq!(
            p.apply_container_set_slot_transaction(0, Item::new(5, 0, 1)),
            InventoryTransactionResult::Pending
        );
        // Still pending, and the server inventory is untouched.
        assert_eq!(p.inventory[0], Item::AIR);
        // A second, unrelated removal cannot balance the phantom item.
        p.inventory[1] = Item::new(7, 0, 1);
        assert_eq!(
            p.apply_container_set_slot_transaction(1, Item::AIR),
            InventoryTransactionResult::Pending
        );
        assert_eq!(p.inventory[1], Item::new(7, 0, 1));
    }

    #[test]
    fn creative_inventory_transaction_may_create_items() {
        let mut p = player();
        p.gamemode = 1;
        assert_eq!(
            p.apply_container_set_slot_transaction(3, Item::new(5, 0, 64)),
            InventoryTransactionResult::Applied
        );
        assert_eq!(p.inventory[3], Item::new(5, 0, 64));
    }

    #[test]
    fn held_item_follows_the_hotbar_link() {
        let mut p = player();
        p.inventory[0] = Item::new(1, 0, 5);
        p.inventory[5] = Item::new(2, 0, 7);
        p.held_slot = 0;
        assert_eq!(p.held_item(), Item::new(1, 0, 5));
        p.set_hotbar_slot(0, 5);
        assert_eq!(p.held_item(), Item::new(2, 0, 7));
        p.set_hotbar_slot(0, -1);
        assert_eq!(p.held_item(), Item::AIR);
        assert_eq!(p.held_inventory_slot(), None);
    }

    #[test]
    fn legacy_all_empty_hotbar_links_become_identity() {
        let repaired = normalize_hotbar([-1; 9]);
        assert_eq!(repaired, [0, 1, 2, 3, 4, 5, 6, 7, 8]);
        // Duplicate links are repaired without losing valid ones.
        assert_eq!(
            normalize_hotbar([0, 0, 0, 0, 0, 0, 0, 0, 0]),
            [0, 1, 2, 3, 4, 5, 6, 7, 8]
        );
    }

    #[test]
    fn hotbar_link_swaps_duplicate_inventory_slots() {
        let mut p = player();
        assert_eq!(p.hotbar, [0, 1, 2, 3, 4, 5, 6, 7, 8]);
        p.set_hotbar_slot(0, 5);
        assert_eq!(p.hotbar[0], 5);
        // Slot 5 previously owned mapping 5, so it takes slot 0's old link.
        assert_eq!(p.hotbar[5], 0);
        assert_eq!(p.hotbar.iter().filter(|&&s| s == 5).count(), 1);
    }

    #[test]
    fn fall_damage_uses_vanilla_threshold() {
        assert_eq!(fall_damage(0.0), 0);
        assert_eq!(fall_damage(3.0), 0);
        assert_eq!(fall_damage(3.9), 0);
        assert_eq!(fall_damage(4.0), 1);
        assert_eq!(fall_damage(10.9), 7);
    }

    #[test]
    fn combat_state_resets_on_respawn() {
        let mut p = player();
        p.spawned = true;
        assert!(p.can_take_damage());
        p.health = 0;
        p.dead = true;
        p.fall_distance = 12.0;
        assert!(!p.can_take_damage());
        p.reset_combat_state();
        assert_eq!(p.health, MAX_HEALTH);
        assert!(!p.dead);
        assert_eq!(p.fall_distance, 0.0);
        assert!(p.can_take_damage());
    }

    #[test]
    fn moving_replaces_queue_with_current_view_and_prioritizes_center() {
        let mut p = player();
        p.radius = 2;
        p.chunk_queue = build_chunk_queue(0, 0, p.radius);
        p.x = 48.0; // center chunk (3, 0)
        p.on_chunk_changed(0, 0);

        assert_eq!(p.chunk_queue.front(), Some(&(3, 0)));
        assert_eq!(p.chunk_queue.len(), 16);
        assert!(!p.chunk_queue.contains(&(0, 0)));
        assert!(p
            .chunk_queue
            .iter()
            .all(|&(x, z)| chunk_in_view(3, 0, x, z, p.radius)));
    }

    #[test]
    fn pending_teleport_keeps_the_view_on_its_destination() {
        let mut p = player();
        p.spawned = true;
        p.radius = 2;
        p.pending_teleport = Some(movement::PendingTeleport {
            x: 48.0,
            y: 64.0,
            z: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            chunk: (3, 0),
            requested_at: std::time::Instant::now(),
        });
        p.reorder_chunks_at(3, 0);
        assert_eq!(p.chunk_queue.front(), Some(&(3, 0)));

        // A movement packet crossing a chunk boundary must not pull the
        // queue back to the old area while the teleport is pending.
        let world = crate::world::World::new(1);
        let input = protocol::packets::MovePlayerInput {
            entity_runtime_id: p.runtime_id,
            position: (40.0, p.eye_y(), 0.0),
            pitch: 0.0,
            yaw: 0.0,
            head_yaw: 0.0,
            body_yaw: 0.0,
            mode: 0,
            on_ground: true,
            riding_runtime_id: 0,
            teleport_int1: 0,
            teleport_int2: 0,
        };
        p.apply_move_player(&input, &world);
        assert_eq!(p.chunk_queue.front(), Some(&(3, 0)));
    }

    #[test]
    fn chunks_left_outside_view_are_eligible_when_player_returns() {
        let mut p = player();
        p.radius = 2;
        p.sent_chunks.insert((0, 0));

        p.x = 80.0; // move five chunks away; old center leaves view
        p.on_chunk_changed(0, 0);
        assert!(!p.sent_chunks.contains(&(0, 0)));

        p.x = 0.0;
        p.on_chunk_changed(5, 0);
        assert_eq!(p.chunk_queue.front(), Some(&(0, 0)));
    }

    #[test]
    fn repeated_circular_movement_keeps_only_the_current_view_queued() {
        let mut p = player();
        p.radius = 2;
        let mut old = (0, 0);
        p.chunk_queue = build_chunk_queue(old.0, old.1, p.radius);

        for center in [(3, 0), (0, 3), (-3, 0), (0, -3), (3, 0)] {
            p.x = (center.0 * 16) as f32;
            p.z = (center.1 * 16) as f32;
            p.on_chunk_changed(old.0, old.1);

            assert_eq!(p.chunk_queue.front(), Some(&center));
            assert_eq!(p.chunk_queue.len(), 16);
            assert!(p
                .chunk_queue
                .iter()
                .all(|&(x, z)| chunk_in_view(center.0, center.1, x, z, p.radius)));
            old = center;
        }
    }

    #[test]
    fn spawn_waits_for_litecore_default_chunk_threshold() {
        let mut p = player();
        p.completed_login = true;
        p.radius = 4;
        for &chunk in build_chunk_queue(0, 0, p.radius).iter().take(49) {
            p.sent_chunks.insert(chunk);
        }
        assert!(!p.can_spawn(4));

        if let Some(&chunk) = build_chunk_queue(0, 0, p.radius).get(49) {
            p.sent_chunks.insert(chunk);
        }
        assert!(p.can_spawn(4));

        p.sent_chunks.clear();
        p.sent_chunks
            .extend(build_chunk_queue(0, 0, p.radius).into_iter().take(12));
        assert!(p.can_spawn(2));
    }

    #[test]
    fn creative_and_spectator_ignore_damage() {
        let mut p = player();
        p.spawned = true;
        p.gamemode = 1;
        assert!(!p.can_take_damage());
        p.gamemode = 3;
        assert!(!p.can_take_damage());
        p.gamemode = 2;
        assert!(p.can_take_damage());
    }

    fn adventure_flags(p: &Player) -> u32 {
        let pkt = p.adventure_settings_packet();
        assert_eq!(pkt[0], protocol::ids::ADVENTURE_SETTINGS);
        protocol::packets::parse_adventure_settings(&pkt[1..])
            .unwrap()
            .flags()
    }

    #[test]
    fn adventure_settings_packet_matches_reference_send_settings() {
        use protocol::packets as pk;

        // Survival, not op, auto-jump on, not flying.
        let p = player();
        let flags = adventure_flags(&p);
        assert_eq!(
            flags & pk::ADVENTURE_FLAG_AUTO_JUMP,
            pk::ADVENTURE_FLAG_AUTO_JUMP
        );
        assert_eq!(
            flags & pk::ADVENTURE_FLAG_WORLD_BUILDER,
            pk::ADVENTURE_FLAG_WORLD_BUILDER
        );
        assert_eq!(flags & pk::ADVENTURE_FLAG_ALLOW_FLIGHT, 0);
        assert_eq!(flags & pk::ADVENTURE_FLAG_WORLD_IMMUTABLE, 0);
        assert_eq!(flags & pk::ADVENTURE_FLAG_IS_FLYING, 0);
        let pkt = p.adventure_settings_packet();
        let parsed = protocol::packets::parse_adventure_settings(&pkt[1..]).unwrap();
        assert_eq!(parsed.permission(), pk::ADVENTURE_PERMISSION_NORMAL);

        // Creative: may fly; still not flying until told.
        let mut p = player();
        p.gamemode = 1;
        let flags = adventure_flags(&p);
        assert_eq!(
            flags & pk::ADVENTURE_FLAG_ALLOW_FLIGHT,
            pk::ADVENTURE_FLAG_ALLOW_FLIGHT
        );
        assert_eq!(
            flags & pk::ADVENTURE_FLAG_WORLD_BUILDER,
            pk::ADVENTURE_FLAG_WORLD_BUILDER
        );

        // Adventure: worldBuilder off.
        let mut p = player();
        p.gamemode = 2;
        assert_eq!(adventure_flags(&p) & pk::ADVENTURE_FLAG_WORLD_BUILDER, 0);

        // Spectator: locked world, no pvp, noclip, may fly, flying, no worldBuilder.
        let mut p = player();
        p.set_gamemode(3);
        let flags = adventure_flags(&p);
        assert_eq!(
            flags & pk::ADVENTURE_FLAG_WORLD_IMMUTABLE,
            pk::ADVENTURE_FLAG_WORLD_IMMUTABLE
        );
        assert_eq!(flags & pk::ADVENTURE_FLAG_NO_PVP, pk::ADVENTURE_FLAG_NO_PVP);
        assert_eq!(
            flags & pk::ADVENTURE_FLAG_NO_CLIP,
            pk::ADVENTURE_FLAG_NO_CLIP
        );
        assert_eq!(
            flags & pk::ADVENTURE_FLAG_ALLOW_FLIGHT,
            pk::ADVENTURE_FLAG_ALLOW_FLIGHT
        );
        assert_eq!(
            flags & pk::ADVENTURE_FLAG_IS_FLYING,
            pk::ADVENTURE_FLAG_IS_FLYING
        );
        assert_eq!(flags & pk::ADVENTURE_FLAG_WORLD_BUILDER, 0);

        // auto_jump reflects the stored client preference.
        let mut p = player();
        p.auto_jump = false;
        assert_eq!(adventure_flags(&p) & pk::ADVENTURE_FLAG_AUTO_JUMP, 0);

        // is_flying reflects the authoritative flying state.
        let mut p = player();
        p.flying = true;
        p.gamemode = 1;
        assert_eq!(
            adventure_flags(&p) & pk::ADVENTURE_FLAG_IS_FLYING,
            pk::ADVENTURE_FLAG_IS_FLYING
        );

        // Operator permission.
        let mut p = player();
        p.set_op(true);
        let pkt = p.adventure_settings_packet();
        let parsed = protocol::packets::parse_adventure_settings(&pkt[1..]).unwrap();
        assert_eq!(parsed.permission(), pk::ADVENTURE_PERMISSION_OPERATOR);
    }

    #[test]
    fn spectator_set_gamemode_starts_flying() {
        let mut p = player();
        p.set_gamemode(3);
        assert!(p.is_spectator());
        assert!(p.flying);
        p.set_gamemode(0);
        assert!(!p.flying);
        p.set_gamemode(1);
        p.flying = true;
        p.set_gamemode(2);
        assert!(!p.flying);
    }

    #[test]
    fn spectator_is_sent_to_the_client_as_creative() {
        // The 1.1.5 client has no spectator mode; the reference server sends
        // creative and emulates spectator with AdventureSettings.
        let mut p = player();
        p.set_gamemode(3);
        assert_eq!(p.client_friendly_gamemode(), 1);
        p.set_gamemode(2);
        assert_eq!(p.client_friendly_gamemode(), 2);
        p.set_gamemode(0);
        assert_eq!(p.client_friendly_gamemode(), 0);
    }

    #[test]
    fn fall_damage_with_landing_blocks() {
        use crate::blocks::ids;
        use crate::server::player::combat::fall_damage_with_landing;
        let d = 10.0f32;
        assert_eq!(fall_damage_with_landing(d, ids::WATER), 0);
        assert_eq!(fall_damage_with_landing(d, ids::SLIME), 0);
        assert_eq!(fall_damage_with_landing(d, ids::AIR), 7); // base fall_damage(10)=7
        assert_eq!(fall_damage_with_landing(d, ids::HAY_BLOCK), 1); // 7*0.2 floor=1
        assert_eq!(fall_damage_with_landing(d, ids::BED), 3); // 7*0.5 floor=3
        assert_eq!(fall_damage_with_landing(d, ids::BED), 3);
        assert_eq!(fall_damage_with_landing(2.0, ids::AIR), 0); // <=3
    }

    #[test]
    fn apply_crafting_authoritative_table_atomic() {
        let mut p = player();
        p.spawned = true;
        p.inventory[0] = Item::new(17, 0, 1); // log
        let out = vec![Item::new(5, 0, 4)]; // planks
        let input = vec![Item::new(17, 0, 1)];
        let ev = protocol::packets::CraftingEventInput {
            window_id: 0,
            recipe_type: 0,
            recipe_id: 0,
            uuid: [0; 16],
            input: input.clone(),
            output: out.clone(),
        };
        assert!(p.apply_crafting(&ev));
        assert_eq!(p.count_items(5, 0), 4);
        assert_eq!(p.count_items(17, 0), 0);
        // no ingredients -> no-op
        assert!(!p.apply_crafting(&ev));
        assert_eq!(p.count_items(5, 0), 4);
        // client-selected result not in table -> reject
        let mut ev2 = ev.clone();
        ev2.input = vec![Item::new(17, 0, 1)];
        p.add_item(Item::new(17, 0, 1));
        ev2.output = vec![Item::new(5, 0, 99)];
        assert!(!p.apply_crafting(&ev2));
        assert_eq!(p.count_items(17, 0), 1); // not consumed
    }

    #[test]
    fn crafting_matches_wildcard_damage() {
        // Two jungle planks (damage 3) craft sticks; the reference recipe uses
        // damage -1 for planks, so any wood variant must be accepted.
        let mut p = player();
        p.spawned = true;
        p.inventory[0] = Item::new(5, 3, 2);
        let ev = protocol::packets::CraftingEventInput {
            window_id: 0,
            recipe_type: 0,
            recipe_id: 0,
            uuid: [0; 16],
            input: vec![Item::new(5, 3, 2)],
            output: vec![Item::new(280, 0, 4)],
        };
        assert!(p.apply_crafting(&ev));
        assert_eq!(p.count_items(280, 0), 4);
        assert_eq!(p.count_items_any(5), 0);
    }
}
