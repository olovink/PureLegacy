//! Player/session state and small gameplay helpers.

use protocol::types::{self, Item, Metadata};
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
/// PMMP's `SimpleTransactionGroup` lifetime before it is discarded.
const TRANSACTION_GROUP_TIMEOUT_SECS: f64 = 8.0;

/// Explicit trust mode for login identity.
///
/// NOTE: this does NOT perform cryptographic Mojang/Xbox chain verification.
/// `RequireXboxIdentity` enforces strict *shape* of `identity`/`XUID`
/// (valid UUID + numeric XUID) in addition to presence, for protocol-113
/// online-style mode. Offline/1.1.5 compatibility remains default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthTrustMode {
    Offline,
    RequireXboxIdentity,
}

impl AuthTrustMode {
    pub fn requires_xbox_identity(self) -> bool {
        matches!(self, AuthTrustMode::RequireXboxIdentity)
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub name: String,
    pub max_players: u32,
    pub motd: String,
    pub gamemode: i32,
    pub port: u16,
    pub query_enabled: bool,
    pub rcon_enabled: bool,
    pub rcon_port: u16,
    pub rcon_password: String,
    pub log_level: String,
    pub log_console: bool,
    pub log_file: bool,
    pub log_file_path: String,
    pub log_target: bool,
    pub log_threads: bool,
    pub log_thread_ids: bool,
    pub log_color: bool,
    pub log_timestamp: bool,
    /// Legacy alias for online-style Xbox identity requirement.
    /// If true, effective trust is `RequireXboxIdentity`.
    pub xbox_auth: bool,
    /// Explicit trust mode. `xbox_auth=true` OR `auth_mode=RequireXboxIdentity` require strict identity shape.
    pub auth_mode: AuthTrustMode,
    pub whitelist: bool,
    pub profile: bool,
    /// LiteCore's `chunk-sending.per-tick`, bounded to keep tick work finite.
    pub chunk_sending_per_tick: usize,
    /// LiteCore's `chunk-sending.spawn-radius`.
    pub chunk_sending_spawn_radius: i32,
    /// World directory and initial LevelName metadata (`world-name`).
    pub world_name: String,
    /// Seed used only when creating a world without saved seed metadata.
    pub world_seed: Option<i64>,
    /// Optional explicit world directory (`world-directory`).
    pub world_directory: Option<String>,
    /// Enable Bedrock encryption handshake (ServerToClientHandshake + AES-256-CFB8).
    pub encryption: bool,
    /// zlib compression level for protocol batch packets (`network.compression-level`),
    /// `0..=9`, default 6 (LiteCore). `0` = stored zlib; small batches below the
    /// 256-byte threshold are always stored. Forwarded to `protocol::batch`.
    pub compression_level: u8,
    /// Directory to load dynamic plugins from.
    pub plugins_dir: String,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            name: "PureLegacy".into(),
            max_players: 20,
            motd: "PureLegacy Server".into(),
            gamemode: 1,
            port: 19132,
            query_enabled: true,
            rcon_enabled: false,
            rcon_port: 19132,
            rcon_password: String::new(),
            log_level: "info".into(),
            log_console: true,
            log_file: true,
            log_file_path: "logs/latest.log".into(),
            log_target: true,
            log_threads: false,
            log_thread_ids: false,
            log_color: true,
            log_timestamp: true,
            xbox_auth: false,
            auth_mode: AuthTrustMode::Offline,
            whitelist: false,
            profile: false,
            chunk_sending_per_tick: 32,
            chunk_sending_spawn_radius: 4,
            world_name: "world".into(),
            world_seed: None,
            world_directory: None,
            encryption: false,
            compression_level: protocol::batch::DEFAULT_COMPRESSION_LEVEL,
            plugins_dir: "plugins".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingInventoryTransaction {
    pub slot: usize,
    pub source_item: Item,
    pub target_item: Item,
}

/// Outcome of feeding one `ContainerSetSlot` into the pending transaction group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InventoryTransactionResult {
    /// Packet described the state the server already has; nothing to send.
    Unchanged,
    /// Group is still open; the client's remaining transactions are expected.
    Pending,
    /// Group executed; caller should confirm the new authoritative contents.
    Applied,
    /// Transaction or an expired group was discarded; resync the client.
    Rejected,
}

/// Player state.
///
/// LiteCore-like responsibilities are kept on the player:
/// - chunk view: `used_chunks`/`sent_chunks` + `load_queue`/`chunk_queue`
/// - spawn/login lifecycle flags
/// - position/inventory/permissions helpers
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

    // Login / presentation
    /// Bedrock login edition byte (protocol 113 Pocket uses 0).
    pub edition: u8,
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
    /// Consecutive outbox-overflow trims; used to disconnect stalled clients.
    pub outbox_pressure: u8,
}

impl Player {
    pub fn new(
        name: String,
        uuid_wire: [u8; 16],
        entity_id: i64,
        runtime_id: u64,
        x: f32,
        y: f32,
        z: f32,
        gamemode: i32,
    ) -> Self {
        Self {
            name,
            uuid_wire,
            entity_id,
            runtime_id,
            x,
            y,
            z,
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
            client_random_id: 0,
            skin_id: "Standard_Custom".to_string(),
            skin: Vec::new(),
            radius: DEFAULT_RADIUS,
            chunk_queue: VecDeque::new(),
            sent_chunks: FxHashSet::default(),
            spawned: false,
            completed_login: false,
            outbox: Vec::new(),
            outbox_bytes: 0,
            outbox_pressure: 0,
        }
    }

    // --- Position ---

    pub fn eye_y(&self) -> f32 {
        self.y + types::PLAYER_EYE_HEIGHT
    }

    pub fn chunk_pos(&self) -> (i32, i32) {
        ((self.x.floor() as i32) >> 4, (self.z.floor() as i32) >> 4)
    }

    pub fn teleport(&mut self, x: f32, y: f32, z: f32, yaw: f32, pitch: f32) {
        self.x = x;
        self.y = y;
        self.z = z;
        self.yaw = Self::normalize_angle(yaw);
        self.head_yaw = self.yaw;
        self.pitch = pitch.clamp(-90.0, 90.0);
    }

    /// Clear transient movement state after a teleport/respawn.
    pub fn reset_movement_state(&mut self) {
        self.on_ground = false;
        self.riding_runtime_id = 0;
        self.input_motion = (0.0, 0.0);
        self.jumping = false;
        self.sneaking = false;
        self.sprinting = false;
        self.gliding = false;
        self.using_item = false;
        self.last_break_tick = None;
        self.fall_distance = 0.0;
    }

    // --- Health / combat ---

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
    /// Reset connection-scoped state while keeping persisted player data.
    pub fn begin_session(&mut self, entity_id: i64, runtime_id: u64) {
        self.entity_id = entity_id;
        self.runtime_id = runtime_id;
        self.spawned = false;
        self.completed_login = false;
        self.outbox.clear();
        self.outbox_bytes = 0;
        self.outbox_pressure = 0;
        self.chunk_queue.clear();
        self.sent_chunks.clear();
        self.reset_movement_state();
    }

    // --- Chunk view (LiteCore-like) ---

    /// Rebuild the current view queue (used on radius change / hard resync).
    pub fn reorder_chunks(&mut self) {
        let (cx, cz) = self.chunk_pos();
        self.order_chunks_around(cx, cz);
    }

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
    }

    /// On movement, replace pending work with the current view's nearest
    /// chunks. Keeping out-of-view pending entries can starve the current
    /// center during repeated movement.
    pub fn on_chunk_changed(&mut self, old_cx: i32, old_cz: i32) {
        let (cx, cz) = self.chunk_pos();
        if (cx, cz) == (old_cx, old_cz) {
            return;
        }
        self.order_chunks_around(cx, cz);
    }

    pub fn set_view_radius(&mut self, radius: i32) {
        self.radius = radius.clamp(1, MAX_RADIUS);
        self.reorder_chunks();
    }

    pub fn mark_chunk_sent(&mut self, cx: i32, cz: i32) -> bool {
        self.sent_chunks.insert((cx, cz))
    }

    pub fn unmark_chunk_sent(&mut self, cx: i32, cz: i32) -> bool {
        self.sent_chunks.remove(&(cx, cz))
    }

    pub fn next_chunks(&mut self, n: usize) -> Vec<(i32, i32)> {
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            let Some(ch) = self.chunk_queue.pop_front() else {
                break;
            };
            if self.mark_chunk_sent(ch.0, ch.1) {
                out.push(ch);
            }
        }
        out
    }

    pub fn requeue_chunks_front(&mut self, chunks: &[(i32, i32)]) {
        for &ch in chunks.iter().rev() {
            self.unmark_chunk_sent(ch.0, ch.1);
            self.chunk_queue.push_front(ch);
        }
    }

    pub fn requeue_chunks_back(&mut self, chunks: &[(i32, i32)]) {
        for &ch in chunks {
            self.unmark_chunk_sent(ch.0, ch.1);
            self.chunk_queue.push_back(ch);
        }
    }

    pub fn request_chunk_resend(&mut self, cx: i32, cz: i32) {
        if self.unmark_chunk_sent(cx, cz) {
            // Duplicates are harmless: next_chunks() skips already-sent chunks.
            self.chunk_queue.push_front((cx, cz));
        }
    }

    pub fn can_spawn(&self, configured_spawn_radius: i32) -> bool {
        let spawn_radius = self.radius.min(configured_spawn_radius).max(0) as f64;
        let spawn_threshold = (spawn_radius * spawn_radius * std::f64::consts::PI) as usize;
        !self.spawned && self.completed_login && self.sent_chunks.len() >= spawn_threshold
    }

    // --- Lifecycle ---

    pub fn is_logged_in(&self) -> bool {
        self.completed_login
    }

    pub fn is_spawned(&self) -> bool {
        self.spawned
    }

    pub fn mark_logged_in(&mut self) -> bool {
        if self.completed_login {
            return false;
        }
        self.completed_login = true;
        true
    }

    pub fn mark_spawned(&mut self) -> bool {
        if self.spawned {
            return false;
        }
        self.spawned = true;
        true
    }

    pub fn start_breaking(&mut self, tick: i64, position: (i32, i32, i32)) {
        self.last_break_tick = Some(tick);
        self.last_break_position = Some(position);
    }

    pub fn stop_breaking(&mut self) {
        self.last_break_tick = None;
        self.last_break_position = None;
    }

    pub fn set_gamemode(&mut self, mode: i32) {
        self.gamemode = mode.clamp(0, 3);
        if self.is_spectator() {
            // Spectators are always flying (PocketMine parity).
            self.flying = true;
        } else if !self.is_creative() {
            self.flying = false;
        }
    }

    pub fn set_op(&mut self, op: bool) {
        self.is_op = op;
    }

    pub fn apply_move(
        &mut self,
        x: f32,
        y: f32,
        z: f32,
        pitch: f32,
        yaw: f32,
        head_yaw: f32,
        on_ground: bool,
    ) {
        let max = crate::world::MAX_BLOCK_COORD as f32;
        self.x = x.clamp(-max, max);
        self.y = (y - types::PLAYER_EYE_HEIGHT).clamp(-max, max);
        self.z = z.clamp(-max, max);
        self.pitch = Self::normalize_angle(pitch);
        self.yaw = Self::normalize_angle(yaw);
        self.head_yaw = Self::normalize_angle(head_yaw);
        self.on_ground = on_ground;
    }

    // --- Gameplay / inventory ---

    pub fn metadata(&self) -> Metadata {
        types::player_metadata(
            &self.name,
            self.sneaking,
            self.sprinting,
            self.gliding,
            self.riding_runtime_id != 0,
            self.using_item,
        )
    }

    pub fn metadata_packet(&self) -> Vec<u8> {
        protocol::packets::set_entity_data(self.runtime_id, &self.metadata())
    }

    /// Inventory slot linked to the held hotbar slot; `None` when the link is
    /// cleared (`-1`), matching PMMP's `getItemInHand()`.
    pub fn held_inventory_slot(&self) -> Option<usize> {
        let held = self.held_slot as usize;
        match self.hotbar.get(held).copied() {
            Some(mapped) if mapped >= 0 && (mapped as usize) < self.inventory.len() => {
                Some(mapped as usize)
            }
            _ => None,
        }
    }

    pub fn held_item(&self) -> Item {
        self.held_inventory_slot()
            .map(|slot| self.inventory[slot].clone())
            .unwrap_or(Item::AIR)
    }

    /// Put `item` into the first empty inventory slot.
    pub fn give_item(&mut self, item: Item) -> Option<usize> {
        let slot = self.inventory.iter().position(|s| s.is_air())?;
        self.inventory[slot] = item;
        Some(slot)
    }

    /// Whether the whole stack fits into existing stacks or empty slots.
    pub fn can_accept_item(&self, item: &Item) -> bool {
        if item.is_air() {
            return false;
        }
        let mut space = 0usize;
        for slot in &self.inventory {
            if slot.is_air() {
                space += MAX_STACK;
            } else if slot.id == item.id && slot.damage == item.damage {
                space += MAX_STACK.saturating_sub(slot.count as usize);
            }
            if space >= item.count as usize {
                return true;
            }
        }
        false
    }

    /// Atomically add a full stack. Returns `false` (and changes nothing) when
    /// the inventory cannot hold the whole stack.
    pub fn add_item(&mut self, item: Item) -> bool {
        if !self.can_accept_item(&item) {
            return false;
        }
        let mut remaining = item.count as usize;
        for slot in self.inventory.iter_mut() {
            if remaining == 0 {
                break;
            }
            if !slot.is_air() && slot.id == item.id && slot.damage == item.damage {
                let take = MAX_STACK.saturating_sub(slot.count as usize).min(remaining);
                slot.count += take as u8;
                remaining -= take;
            }
        }
        for slot in self.inventory.iter_mut() {
            if remaining == 0 {
                break;
            }
            if slot.is_air() {
                let take = MAX_STACK.min(remaining);
                *slot = Item::new(item.id, item.damage, take as u8);
                remaining -= take;
            }
        }
        remaining == 0
    }

    pub fn count_items(&self, id: i32, damage: i16) -> u32 {
        self.inventory
            .iter()
            .filter(|s| !s.is_air() && s.id == id && s.damage == damage)
            .map(|s| s.count as u32)
            .sum()
    }

    /// Remove up to `count` matching items. Returns how many were removed.
    pub fn take_items(&mut self, id: i32, damage: i16, count: u32) -> u32 {
        let mut remaining = count;
        let mut taken = 0u32;
        for slot in self.inventory.iter_mut() {
            if remaining == 0 {
                break;
            }
            if slot.is_air() || slot.id != id || slot.damage != damage {
                continue;
            }
            let take = (slot.count as u32).min(remaining);
            slot.count -= take as u8;
            if slot.count == 0 {
                *slot = Item::AIR;
            }
            remaining -= take;
            taken += take;
        }
        taken
    }

    pub fn set_held_slot(&mut self, slot: u8) {
        self.held_slot = slot.min(8);
    }

    pub fn set_inventory_slot(&mut self, slot: usize, item: Item) -> bool {
        let Some(dst) = self.inventory.get_mut(slot) else {
            return false;
        };
        *dst = item;
        true
    }

    /// Queue a protocol `ContainerSetSlot` transaction, following PMMP's
    /// `SimpleTransactionGroup`: execute once source stacks still match and no
    /// net-new items would be created (creative players bypass the balance).
    pub fn apply_container_set_slot_transaction(
        &mut self,
        slot: usize,
        target: Item,
    ) -> InventoryTransactionResult {
        let Some(source) = self.inventory.get(slot).cloned() else {
            return InventoryTransactionResult::Rejected;
        };
        // Normalise count-zero stacks to air before comparing/storing.
        let target = if target.is_air() { Item::AIR } else { target };
        if !target.is_air()
            && (target.id <= 0
                || target.count > 64
                || target.damage < 0
                || target.damage == i16::MAX)
        {
            // Invalid target cannot be part of any valid group.
            self.reset_inventory_transaction();
            return InventoryTransactionResult::Rejected;
        }
        if source == target {
            return InventoryTransactionResult::Unchanged;
        }

        let now = std::time::Instant::now();
        let mut expired = false;
        if let Some(started) = self.current_transaction_started {
            if now.duration_since(started).as_secs_f64() > TRANSACTION_GROUP_TIMEOUT_SECS {
                self.current_transaction.clear();
                expired = true;
            }
        }
        if self.current_transaction.is_empty() {
            self.current_transaction_started = Some(now);
        }

        // Latest transaction for a slot wins, as in a transaction group.
        self.current_transaction.retain(|tx| tx.slot != slot);
        self.current_transaction.push(PendingInventoryTransaction {
            slot,
            source_item: source,
            target_item: target,
        });

        if !self.can_execute_inventory_transaction(self.is_creative()) {
            if expired {
                // Do not carry half of an expired group into a fresh one.
                self.current_transaction.clear();
                self.current_transaction_started = None;
                return InventoryTransactionResult::Rejected;
            }
            return InventoryTransactionResult::Pending;
        }

        let transactions = std::mem::take(&mut self.current_transaction);
        self.current_transaction_started = None;
        for tx in transactions {
            if tx.slot < 36 {
                if let Some(slot) = self.inventory.get_mut(tx.slot) {
                    *slot = tx.target_item;
                }
            } else if (100..104).contains(&tx.slot) {
                self.armor[tx.slot - 100] = tx.target_item;
            }
        }
        InventoryTransactionResult::Applied
    }

    /// Drop any half-finished transaction group. Returns `true` if one existed,
    /// so the caller can resynchronise the client's predicted state.
    pub fn reset_inventory_transaction(&mut self) -> bool {
        let had_pending = !self.current_transaction.is_empty();
        self.current_transaction.clear();
        self.current_transaction_started = None;
        had_pending
    }

    /// Apply an armor slot change (window 120, slots 0..3). Uses the same
    /// source/target validation as inventory transactions but against armor.
    pub fn apply_armor_slot_transaction(
        &mut self,
        slot: usize,
        target: Item,
    ) -> InventoryTransactionResult {
        let Some(source) = self.armor.get(slot).cloned() else {
            return InventoryTransactionResult::Rejected;
        };
        let target = if target.is_air() { Item::AIR } else { target };
        if !target.is_air()
            && (target.id <= 0
                || target.count > 64
                || target.damage < 0
                || target.damage == i16::MAX)
        {
            self.reset_inventory_transaction();
            return InventoryTransactionResult::Rejected;
        }
        if source == target {
            return InventoryTransactionResult::Unchanged;
        }

        let now = std::time::Instant::now();
        let mut expired = false;
        if let Some(started) = self.current_transaction_started {
            if now.duration_since(started).as_secs_f64() > TRANSACTION_GROUP_TIMEOUT_SECS {
                self.current_transaction.clear();
                expired = true;
            }
        }
        if self.current_transaction.is_empty() {
            self.current_transaction_started = Some(now);
        }

        // Armor transactions participate in the same group model; use a distinct
        // slot key space above normal inventory slots.
        let key = 100 + slot;
        self.current_transaction.retain(|tx| tx.slot != key);
        self.current_transaction.push(PendingInventoryTransaction {
            slot: key,
            source_item: source,
            target_item: target,
        });

        if !self.can_execute_mixed_transaction(self.is_creative()) {
            if expired {
                self.current_transaction.clear();
                self.current_transaction_started = None;
                return InventoryTransactionResult::Rejected;
            }
            return InventoryTransactionResult::Pending;
        }

        let transactions = std::mem::take(&mut self.current_transaction);
        self.current_transaction_started = None;
        for tx in transactions {
            if tx.slot < 36 {
                self.inventory[tx.slot] = tx.target_item;
            } else if (100..104).contains(&tx.slot) {
                self.armor[tx.slot - 100] = tx.target_item;
            }
        }
        InventoryTransactionResult::Applied
    }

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

    /// Link a hotbar slot to an inventory slot (PMMP `setHotbarSlotIndex`):
    /// if the target inventory slot is already linked elsewhere, swap links so
    /// a single inventory slot is never mapped from two hotbar slots.
    pub fn set_hotbar_slot(&mut self, hotbar: i32, inventory_slot: i32) {
        if !(0..9).contains(&hotbar) || !(-1..36).contains(&inventory_slot) {
            return;
        }
        let hotbar = hotbar as usize;
        if inventory_slot != -1 {
            if let Some(previous) = self
                .hotbar
                .iter()
                .position(|&mapped| mapped == inventory_slot)
            {
                if previous != hotbar {
                    self.hotbar[previous] = self.hotbar[hotbar];
                }
            }
        }
        self.hotbar[hotbar] = inventory_slot;
    }

    pub fn is_survival(&self) -> bool {
        self.gamemode == 0
    }
    pub fn is_creative(&self) -> bool {
        self.gamemode == 1
    }
    pub fn is_adventure(&self) -> bool {
        self.gamemode == 2
    }
    pub fn is_spectator(&self) -> bool {
        self.gamemode == 3
    }

    /// `PocketMine-MP Tool::useOn(Block)` durability. Returns `(slot, new_item)`.
    pub fn apply_tool_durability(
        &mut self,
        target: crate::blocks::BlockInfo,
    ) -> Option<(u8, Item)> {
        let Some(slot) = self.held_inventory_slot() else {
            return None;
        };
        let item = self.inventory[slot].clone();
        if item.is_air() {
            return None;
        }

        let tool = crate::blocks::ToolInfo::for_item(&item);
        if !tool.is_tool() {
            return None;
        }
        if item.damage < 0 {
            return None;
        }
        let Some(max_durability) = tool.max_durability() else {
            return None;
        };

        let matching = matches!(
            (target.tool_type, tool.kind),
            (
                crate::blocks::BlockTool::Pickaxe,
                crate::blocks::ToolKind::Pickaxe
            ) | (
                crate::blocks::BlockTool::Shovel,
                crate::blocks::ToolKind::Shovel
            ) | (crate::blocks::BlockTool::Axe, crate::blocks::ToolKind::Axe)
                | (
                    crate::blocks::BlockTool::Sword,
                    crate::blocks::ToolKind::Sword
                )
                | (
                    crate::blocks::BlockTool::Shears,
                    crate::blocks::ToolKind::Shears
                )
        );

        let cost = if matching || tool.kind == crate::blocks::ToolKind::Shears {
            1
        } else if !tool.is_shears && target.break_time(&item) > 0.0 {
            2
        } else {
            0
        };

        if cost == 0 {
            return None;
        }

        let new_damage = item.damage.saturating_add(cost as i16);
        let mut new_item = item;
        if new_damage >= max_durability as i16 {
            new_item = Item::AIR;
        } else {
            new_item.damage = new_damage;
        }

        if let Some(slot_ref) = self.inventory.get_mut(slot) {
            *slot_ref = new_item.clone();
        }
        Some((slot as u8, new_item))
    }

    pub fn normalize_angle(angle: f32) -> f32 {
        if angle.is_finite() {
            angle.rem_euclid(360.0)
        } else {
            0.0
        }
    }

    pub fn adventure_permission(&self) -> u32 {
        if self.is_op {
            protocol::packets::ADVENTURE_PERMISSION_OPERATOR
        } else {
            protocol::packets::ADVENTURE_PERMISSION_NORMAL
        }
    }

    /// Build a protocol-113 `AdventureSettingsPacket` reflecting server-owned
    /// abilities, matching PocketMine `Player::sendSettings()`:
    /// spectators lock the world, block pvp, fly and noclip; flight is allowed
    /// for creative/spectator; worldBuilder is off in adventure/spectator.
    pub fn adventure_settings_packet(&self) -> Vec<u8> {
        use protocol::packets;
        let is_creative = self.is_creative();
        let is_spectator = self.is_spectator();
        let mut flags: u32 = 0;
        if is_spectator {
            flags |= packets::ADVENTURE_FLAG_WORLD_IMMUTABLE
                | packets::ADVENTURE_FLAG_NO_PVP
                | packets::ADVENTURE_FLAG_NO_CLIP;
        }
        if self.auto_jump {
            flags |= packets::ADVENTURE_FLAG_AUTO_JUMP;
        }
        if is_creative || is_spectator {
            flags |= packets::ADVENTURE_FLAG_ALLOW_FLIGHT;
        }
        if !self.is_adventure() && !is_spectator {
            flags |= packets::ADVENTURE_FLAG_WORLD_BUILDER;
        }
        if self.flying {
            flags |= packets::ADVENTURE_FLAG_IS_FLYING;
        }
        packets::adventure_settings(flags, self.adventure_permission())
    }

    pub fn has_permission(&self, perm: &str) -> bool {
        if self.is_op || self.permissions.contains("*") {
            return true;
        }
        if self.permissions.contains(perm) {
            return true;
        }
        let mut prefix = String::new();
        for part in perm.split('.') {
            if !prefix.is_empty() {
                prefix.push('.');
            }
            prefix.push_str(part);
            let wc = format!("{prefix}.*");
            if self.permissions.contains(&wc) {
                return true;
            }
        }
        false
    }

    pub fn to_saved(&self) -> crate::world_storage::SavedPlayer {
        crate::world_storage::SavedPlayer {
            name: self.name.clone(),
            uuid_wire: self.uuid_wire,
            x: self.x,
            y: self.y,
            z: self.z,
            pitch: self.pitch,
            yaw: self.yaw,
            head_yaw: self.head_yaw,
            gamemode: self.gamemode,
            is_op: self.is_op,
            held_slot: self.held_slot,
            permissions: self.permissions.iter().cloned().collect(),
            inventory: self
                .inventory
                .iter()
                .map(|it| crate::world_storage::SavedItem {
                    id: it.id,
                    meta: it.damage,
                    count: it.count,
                })
                .collect(),
            hotbar: self.hotbar,
            armor: self
                .armor
                .iter()
                .map(|it| crate::world_storage::SavedItem {
                    id: it.id,
                    meta: it.damage,
                    count: it.count,
                })
                .collect(),
        }
    }

    pub fn apply_saved(&mut self, s: crate::world_storage::SavedPlayer) {
        let max = crate::world::MAX_BLOCK_COORD as f32;
        self.name = s.name;
        self.uuid_wire = s.uuid_wire;
        self.x = if s.x.is_finite() {
            s.x.clamp(-max, max)
        } else {
            self.x
        };
        self.y = if s.y.is_finite() {
            s.y.clamp(-max, max)
        } else {
            self.y
        };
        self.z = if s.z.is_finite() {
            s.z.clamp(-max, max)
        } else {
            self.z
        };
        self.pitch = if s.pitch.is_finite() {
            s.pitch.clamp(-90.0, 90.0)
        } else {
            0.0
        };
        self.yaw = Player::normalize_angle(s.yaw);
        self.head_yaw = Player::normalize_angle(s.head_yaw);
        self.gamemode = s.gamemode.clamp(0, 3);
        self.is_op = s.is_op;
        self.held_slot = s.held_slot.min(8);
        self.permissions = s.permissions.into_iter().collect();
        for (i, slot) in self.inventory.iter_mut().enumerate() {
            if let Some(it) = s.inventory.get(i) {
                *slot = if it.id <= 0 || it.count == 0 {
                    Item::AIR
                } else {
                    Item::new(it.id, it.meta, it.count)
                };
            } else {
                *slot = Item::AIR;
            }
        }
        self.hotbar = normalize_hotbar(s.hotbar);
        for (i, slot) in self.armor.iter_mut().enumerate() {
            if let Some(it) = s.armor.get(i) {
                *slot = if it.id <= 0 || it.count == 0 {
                    Item::AIR
                } else {
                    Item::new(it.id, it.meta, it.count.clamp(1, 64))
                };
            } else {
                *slot = Item::AIR;
            }
        }
    }
}

/// Repair hotbar links loaded from older saves: the legacy default was all
/// `-1`, and malformed saves may contain duplicates. Missing/unlinked slots
/// fall back to the identity link so the held item is defined after login.
fn normalize_hotbar(mut hotbar: [i32; 9]) -> [i32; 9] {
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

/// Vanilla-style fall damage: no damage up to 3 blocks, then 1 per block.
pub fn fall_damage(distance: f32) -> i32 {
    if distance <= 3.0 {
        0
    } else {
        (distance.floor() as i32 - 3).clamp(0, MAX_HEALTH)
    }
}

fn match_inventory_items(need: &mut Vec<Item>, have: &mut Vec<Item>) {
    // Keep item identity, including raw NBT and placement/destroy restrictions.
    for n in 0..need.len() {
        let mut j = 0;
        while j < have.len() {
            if need[n].id == have[j].id
                && need[n].damage == have[j].damage
                && need[n].nbt == have[j].nbt
                && need[n].can_place_on == have[j].can_place_on
                && need[n].can_destroy == have[j].can_destroy
            {
                let amount = need[n].count.min(have[j].count);
                need[n].count -= amount;
                have[j].count -= amount;
                if have[j].count == 0 {
                    have.remove(j);
                    continue;
                }
                if need[n].count == 0 {
                    break;
                }
            }
            j += 1;
        }
    }
    need.retain(|item| item.count > 0);
}

pub fn default_permissions() -> HashSet<String> {
    [
        "purelegacy.command.help",
        "purelegacy.command.list",
        "purelegacy.command.ver",
        "purelegacy.command.plugins",
        "purelegacy.command.pos",
        "purelegacy.command.spawn",
        "purelegacy.command.time",
        "purelegacy.command.say",
    ]
    .into_iter()
    .map(String::from)
    .collect()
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
        Player::new("Tester".into(), [0u8; 16], 1, 1, 0.0, 64.0, 0.0, 0)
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
        protocol::packets::parse_adventure_settings(&pkt[1..]).unwrap().flags()
    }

    #[test]
    fn adventure_settings_packet_matches_reference_send_settings() {
        use protocol::packets as pk;

        // Survival, not op, auto-jump on, not flying.
        let p = player();
        let flags = adventure_flags(&p);
        assert_eq!(flags & pk::ADVENTURE_FLAG_AUTO_JUMP, pk::ADVENTURE_FLAG_AUTO_JUMP);
        assert_eq!(flags & pk::ADVENTURE_FLAG_WORLD_BUILDER, pk::ADVENTURE_FLAG_WORLD_BUILDER);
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
        assert_eq!(flags & pk::ADVENTURE_FLAG_ALLOW_FLIGHT, pk::ADVENTURE_FLAG_ALLOW_FLIGHT);
        assert_eq!(flags & pk::ADVENTURE_FLAG_WORLD_BUILDER, pk::ADVENTURE_FLAG_WORLD_BUILDER);

        // Adventure: worldBuilder off.
        let mut p = player();
        p.gamemode = 2;
        assert_eq!(adventure_flags(&p) & pk::ADVENTURE_FLAG_WORLD_BUILDER, 0);

        // Spectator: locked world, no pvp, noclip, may fly, flying, no worldBuilder.
        let mut p = player();
        p.set_gamemode(3);
        let flags = adventure_flags(&p);
        assert_eq!(flags & pk::ADVENTURE_FLAG_WORLD_IMMUTABLE, pk::ADVENTURE_FLAG_WORLD_IMMUTABLE);
        assert_eq!(flags & pk::ADVENTURE_FLAG_NO_PVP, pk::ADVENTURE_FLAG_NO_PVP);
        assert_eq!(flags & pk::ADVENTURE_FLAG_NO_CLIP, pk::ADVENTURE_FLAG_NO_CLIP);
        assert_eq!(flags & pk::ADVENTURE_FLAG_ALLOW_FLIGHT, pk::ADVENTURE_FLAG_ALLOW_FLIGHT);
        assert_eq!(flags & pk::ADVENTURE_FLAG_IS_FLYING, pk::ADVENTURE_FLAG_IS_FLYING);
        assert_eq!(flags & pk::ADVENTURE_FLAG_WORLD_BUILDER, 0);

        // auto_jump reflects the stored client preference.
        let mut p = player();
        p.auto_jump = false;
        assert_eq!(adventure_flags(&p) & pk::ADVENTURE_FLAG_AUTO_JUMP, 0);

        // is_flying reflects the authoritative flying state.
        let mut p = player();
        p.flying = true;
        p.gamemode = 1;
        assert_eq!(adventure_flags(&p) & pk::ADVENTURE_FLAG_IS_FLYING, pk::ADVENTURE_FLAG_IS_FLYING);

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
}
