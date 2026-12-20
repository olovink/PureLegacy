//! Core server orchestrator: RakNet events, tick loop, outbound batching, and player lifecycle.

use protocol::{batch, ids, packets, Reader};
use raknet::{RakEvent, RakNet, RELIABILITY_RELIABLE_ORDERED};
use rand::random;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;
use tracing::{debug, info, warn};

use crate::math::{chunk_of, floor_i32};

const TICKS_PER_SECOND: i64 = 20;
/// Length of one Minecraft day in ticks.
pub(crate) const DAY_LENGTH_TICKS: i32 = 24_000;
const MOTD_REFRESH_INTERVAL_TICKS: i64 = TICKS_PER_SECOND;
const STORAGE_METRICS_INTERVAL_TICKS: i64 = TICKS_PER_SECOND * 30;
const STORAGE_METRICS_WINDOW: std::time::Duration = std::time::Duration::from_secs(30);
// Keep bulk batches small: smaller zlib jobs finish sooner and keep
// per-player ordering responsive.
const MAX_BULK_PACKETS_PER_FLUSH: usize = 4;
// Cap for compression jobs queued/in-progress (bounds packet + encoded memory).
const MAX_COMPRESS_INFLIGHT: usize = 8;
const MAX_OUTBOX_PACKETS: usize = 768;
const MAX_OUTBOX_BYTES: usize = 6 * 1024 * 1024;
const OUTBOX_PRESSURE_CHUNK_DROP_INCREMENT: u8 = 4;
const OUTBOX_PRESSURE_PACKET_DROP_INCREMENT: u8 = 1;
/// Ticks kept in the rolling TPS/MSPT windows (5 s at 20 TPS).
const TPS_WINDOW: usize = 100;

/// Send the largest prefix that fits the transport, reducing the batch on
/// failure so one oversized chunk batch cannot permanently block the outbox.
// Production `flush_outboxes` bulk now uses `net_compress::NetCompress`
// (ordered + sync drained + `rak_full`->requeue, no shrink re-encode).
// `send_bulk_prefix` is retained for ordered shrink-retry callers/tests.
#[cfg(test)]
fn send_bulk_prefix<P: AsRef<[u8]>>(
    packets: &[P],
    max_packets: usize,
    mut send: impl FnMut(&[u8]) -> bool,
) -> usize {
    let mut count = packets.len().min(max_packets);
    while count > 0 {
        let encoded = {
            let _e = crate::profiler::scope("net.batch_encode_bulk");
            batch::encode(&packets[..count])
        };
        if send(&encoded) {
            return count;
        }
        if count == 1 {
            break;
        }
        count = count.div_ceil(2);
    }
    0
}

// Admin lists are wired into login; the mutating list APIs are staged for the
// upcoming /ban, /whitelist and /ops commands.
#[allow(dead_code)]
pub mod admin;
pub mod command;
pub mod config_file;
pub mod console;
pub mod container;
pub mod ecs;

pub mod entity;
pub mod furnace;
pub mod i18n;
pub mod loot;
pub(crate) mod net_compress;
pub mod packet;
pub mod player;
pub mod plugin;
pub mod query;
pub mod rcon;

use crate::world::World;
pub use config_file::{AuthTrustMode, Config};
use entity::EntityManager;
use player::Player;

/// Fully decoded command-block edit. Fields are retained verbatim so a future
/// command-block executor can run/redstone-toggle the block without re-reading
/// the client packet.
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub(crate) struct CommandBlockState {
    pub is_block: bool,
    pub position: Option<(i32, i32, i32)>,
    pub mode: Option<u32>,
    pub redstone_mode: Option<bool>,
    pub conditional: Option<bool>,
    pub minecart_runtime_id: Option<u64>,
    pub command: String,
    pub last_output: String,
    pub name: String,
    pub track_output: bool,
}

pub struct Server {
    pub config: Config,
    pub rak: RakNet,
    pub world: World,
    pub(crate) players: HashMap<SocketAddr, Player>,
    pub(crate) entities: EntityManager,
    pub(crate) admin: admin::AdminLists,
    /// Bounded client-supplied block entity NBT, keyed by block position.
    pub(crate) block_entities: HashMap<(i32, i32, i32), Vec<u8>>,
    /// Latest command block edit per block position (not persisted yet).
    pub(crate) command_blocks: HashMap<(i32, i32, i32), CommandBlockState>,
    /// World time of day in ticks, always normalised to `0..24000`.
    pub(crate) world_time: i32,
    pub(crate) world_dir: String,
    pub(crate) world_name: String,
    pub(crate) world_seed: i64,
    /// World difficulty (`0` peaceful .. `3` hard), sent to clients on login.
    pub(crate) difficulty: u32,
    pub(crate) tick: i64,
    pub(crate) started_at: Instant,
    pub(crate) outbox_dropped: u64,
    /// A player command requested a clean shutdown (`/stop`).
    pub(crate) stop_requested: bool,
    // PERF: reusable scratch buffer for `stream_chunks` to avoid allocating the
    // player-address list every tick. Not part of any public API.
    pub(crate) scratch_addrs: Vec<SocketAddr>,
    /// Volatile furnace burn/cook state, keyed by block position.
    pub(crate) furnaces: HashMap<(i32, i32, i32), furnace::FurnaceState>,
    /// Furnaces that still need ticking this session.
    pub(crate) active_furnaces: std::collections::HashSet<(i32, i32, i32)>,
    pub(crate) spawn_prewarmed: bool,
    pub(crate) spawn_prewarm_pending: std::collections::VecDeque<(i32, i32)>,
    pub(crate) plugins: plugin::PluginManager,
    pub(crate) ecs: ecs::ServerEcs,
    /// `net-compress` async batch-compression worker.
    pub(crate) net_compress: net_compress::NetCompress,
    /// Rolling window of wall-clock intervals between ticks (for real TPS).
    tick_interval_ms: std::collections::VecDeque<f64>,
    /// Rolling window of measured tick work time (for MSPT).
    tick_work_ms: std::collections::VecDeque<f64>,
    last_tick_at: Option<Instant>,
}
impl Server {
    pub fn new(config: Config, rak: RakNet) -> Self {
        let seed: i64 = config.world_seed.unwrap_or_else(random);
        let world_name = config.world_name.clone();
        let world_dir = config
            .world_directory
            .clone()
            .unwrap_or_else(|| world_name.clone());
        info!(
            "World '{}' at {} (seed fallback: {})",
            world_name, world_dir, seed
        );
        let world = World::open_named(
            &world_dir,
            seed,
            &world_name,
            config.gamemode,
            config.world_preload,
            config.world_cached_chunks,
        );
        let world_time =
            crate::world_storage::read_level_dat_time(std::path::Path::new(&world_dir));
        let mut admin = admin::AdminLists::load(".");
        admin.set_whitelist_enabled(config.whitelist);
        let mut plugins = plugin::PluginManager::new(config.plugins_dir.clone());
        plugins.load_all();
        let mut ecs = ecs::ServerEcs::new();
        ecs.startup();
        Self {
            config,
            rak,
            world,
            players: HashMap::new(),
            entities: EntityManager::new(),
            admin,
            block_entities: HashMap::new(),
            command_blocks: HashMap::new(),
            world_time,
            world_dir,
            world_name,
            world_seed: seed,
            difficulty: 1,
            tick: 0,
            started_at: Instant::now(),
            outbox_dropped: 0,
            stop_requested: false,
            scratch_addrs: Vec::new(),
            furnaces: HashMap::new(),
            active_furnaces: std::collections::HashSet::new(),
            spawn_prewarmed: false,
            spawn_prewarm_pending: std::collections::VecDeque::new(),
            plugins,
            ecs,
            net_compress: net_compress::NetCompress::new(),
            tick_interval_ms: std::collections::VecDeque::new(),
            tick_work_ms: std::collections::VecDeque::new(),
            last_tick_at: None,
        }
    }

    /// Real TPS from the rolling tick-interval window (not diluted by world
    /// preload time before the server starts ticking).
    pub fn tps(&self) -> f64 {
        if self.tick_interval_ms.is_empty() {
            return TICKS_PER_SECOND as f64;
        }
        let avg = self.tick_interval_ms.iter().sum::<f64>() / self.tick_interval_ms.len() as f64;
        (1000.0 / avg.max(0.001)).min(TICKS_PER_SECOND as f64)
    }

    /// Average tick work time in milliseconds (MSPT).
    pub fn mspt(&self) -> f64 {
        if self.tick_work_ms.is_empty() {
            return 0.0;
        }
        self.tick_work_ms.iter().sum::<f64>() / self.tick_work_ms.len() as f64
    }
    pub fn handle_datagram(&mut self, data: &[u8], addr: SocketAddr) {
        self.rak.handle_datagram(data, addr);
    }
    pub fn rak_drain_events(&mut self) -> Vec<RakEvent> {
        self.rak.drain_events()
    }
    pub fn rak_flush_out(&mut self) -> Vec<(SocketAddr, Arc<[u8]>)> {
        self.flush_outboxes();
        self.rak.flush_out()
    }
    pub fn rak_tick(&mut self) {
        let _prof = crate::profiler::scope("server.rak_tick");
        self.rak.tick();
    }
    /// A player command requested a clean shutdown (`/stop`).
    pub fn stop_requested(&self) -> bool {
        self.stop_requested
    }

    pub fn motd(&self) -> String {
        format!(
            "MCPE;{};{};1.1.0.55;{};{};{};{};Creative;",
            self.config.motd,
            ids::CURRENT_PROTOCOL,
            self.players.values().filter(|p| p.spawned).count(),
            self.config.max_players,
            self.rak.server_guid as u64,
            self.config.name
        )
    }

    pub fn handle_rak_event(&mut self, event: RakEvent) {
        match event {
            RakEvent::Connected(addr) => debug!(%addr,"raknet connected"),
            RakEvent::Disconnected(addr) => self.on_disconnect(addr, "disconnected"),
            RakEvent::Packet(addr, payload) => self.handle_game_packet(addr, &payload),
        }
    }
    pub fn tick(&mut self) {
        let _prof = crate::profiler::scope("server.tick");
        let tick_started = Instant::now();
        if let Some(last) = self.last_tick_at {
            let interval_ms = tick_started.duration_since(last).as_secs_f64() * 1000.0;
            let window = &mut self.tick_interval_ms;
            if window.len() >= TPS_WINDOW {
                window.pop_front();
            }
            window.push_back(interval_ms);
        }
        self.last_tick_at = Some(tick_started);
        self.tick += 1;
        self.world_time = (self.world_time + 1).rem_euclid(DAY_LENGTH_TICKS);
        // Periodic time sync (vanilla clients expect SetTimePacket updates).
        if self.tick % 200 == 0 {
            self.broadcast(&[packets::set_time(self.world_time)], None);
        }
        if !self.spawn_prewarmed && self.world.is_world_loaded() {
            self.spawn_prewarmed = true;
            let (sx, _sy, sz) = self.world.spawn_point();
            let (cx, cz) = (chunk_of(floor_i32(sx)), chunk_of(floor_i32(sz)));
            let r = self.config.chunk_sending_spawn_radius;
            self.spawn_prewarm_pending = crate::server::player::build_chunk_queue(cx, cz, r);
        }
        if !self.spawn_prewarm_pending.is_empty() {
            // Don't block first-join/login: let stream_chunks() prioritize the
            // connecting player instead of prewarming spawn in the foreground.
            let has_joining_player = self
                .players
                .values()
                .any(|p| p.completed_login && !p.spawned);
            if !has_joining_player {
                let budget = (self.config.chunk_sending_per_tick / 2).clamp(1, 8);
                for _ in 0..budget {
                    let Some((cx, cz)) = self.spawn_prewarm_pending.pop_front() else {
                        break;
                    };
                    self.world.ensure_populated_after_poll(cx, cz);
                    self.world.prefetch_chunk_data(cx, cz);
                }
            }
        }
        self.stream_chunks();
        self.tick_entities();
        self.tick_player_damage();
        self.tick_furnaces();
        // Keep the bounded write-behind queue moving without ever blocking the
        // tick on disk I/O. Newly populated/streamed chunks are snapshotted
        // from the already-built chunk cache, nearest to a player first.
        let save_focus: Vec<(f32, f32)> = self
            .players
            .values()
            .filter(|p| p.is_spawned())
            .map(|p| (p.x, p.z))
            .collect();
        self.world.flush_save(&save_focus);
        if self.tick % MOTD_REFRESH_INTERVAL_TICKS == 0 {
            self.rak.set_motd(self.motd());
        }
        self.tick_metrics();
        self.tick_ecs();
        self.tick_plugins();
        // Periodic storage metrics (every ~30s).
        if self.tick % STORAGE_METRICS_INTERVAL_TICKS == 0 {
            if let Some(metrics) = self.world.storage_metrics() {
                info!(
                    "World storage: queued={} written={} failed={} queue_full={} batches={} bytes={} last={:.1}ms flush_failed={} direct_write_failed={}",
                    metrics.queued(),
                    metrics.written(),
                    metrics.failed(),
                    metrics.queue_full(),
                    metrics.batches(),
                    metrics.bytes(),
                    metrics.last_batch_ms(),
                    metrics.flush_failed(),
                    metrics.direct_write_failed(),
                );
            }
            crate::profiler::log_report(STORAGE_METRICS_WINDOW);
        }
        let work_ms = tick_started.elapsed().as_secs_f64() * 1000.0;
        let window = &mut self.tick_work_ms;
        if window.len() >= TPS_WINDOW {
            window.pop_front();
        }
        window.push_back(work_ms);
    }

    fn tick_metrics(&mut self) {
        let tps = self.tps();
        let mspt = self.mspt();

        let sessions = self.rak.session_stats();
        let avg_ping_ms = if sessions.is_empty() {
            0.0
        } else {
            sessions.iter().map(|s| s.srtt_ms).sum::<f64>() / sessions.len() as f64
        };
        let max_ping_ms = sessions.iter().map(|s| s.srtt_ms).fold(0.0_f64, f64::max);
        let min_ping_ms = if sessions.is_empty() {
            0.0
        } else {
            sessions
                .iter()
                .map(|s| s.srtt_ms)
                .fold(f64::INFINITY, f64::min)
        };

        let online_players = self.players.values().filter(|p| p.completed_login).count() as u32;
        let mut player_infos = Vec::with_capacity(online_players as usize);
        for (addr, p) in &self.players {
            if !p.completed_login {
                continue;
            }
            let ping_ms = sessions
                .iter()
                .find(|s| s.addr == *addr)
                .map(|s| s.srtt_ms)
                .unwrap_or(0.0);
            player_infos.push(crate::server::plugin::PlayerInfo {
                name: p.name.clone(),
                display_name: p.name.clone(),
                x: p.x,
                y: p.y,
                z: p.z,
                yaw: p.yaw,
                pitch: p.pitch,
                health: p.health,
                gamemode: p.gamemode,
                ping_ms,
            });
        }

        // Feed the strong profiler.
        crate::profiler::gauge("net.avg_ping_ms", avg_ping_ms);
        crate::profiler::gauge(
            "net.min_ping_ms",
            if sessions.is_empty() {
                0.0
            } else {
                min_ping_ms
            },
        );
        crate::profiler::gauge("net.max_ping_ms", max_ping_ms);
        crate::profiler::gauge("net.sessions", sessions.len() as f64);
        crate::profiler::gauge("net.online_players", online_players as f64);
        crate::profiler::gauge("net.outbox_dropped", self.outbox_dropped as f64);
        crate::profiler::gauge(
            "net.outbox_packets",
            self.players.values().map(|p| p.outbox.len()).sum::<usize>() as f64,
        );
        crate::profiler::gauge("tps", tps);
        crate::profiler::gauge("mspt", mspt);

        self.plugins.set_host_metrics(
            online_players,
            self.config.max_players,
            avg_ping_ms,
            tps,
            mspt,
            self.tick as u64,
            player_infos,
        );
    }

    fn tick_ecs(&mut self) {
        self.ecs.tick();
        if self.ecs.should_exit() {
            self.stop_requested = true;
        }
    }

    fn tick_plugins(&mut self) {
        let out = self.plugins.tick();
        self.apply_plugin_output(out);
    }

    fn apply_plugin_output(&mut self, out: crate::server::plugin::PluginOutput) {
        for msg in out.tips {
            let pkt = packets::text_tip(&msg);
            self.broadcast(&[pkt], None);
        }
        for msg in out.popups {
            let pkt = packets::text_popup("", &msg);
            self.broadcast(&[pkt], None);
        }
        for msg in out.chats {
            let pkt = packets::text_raw(&msg);
            self.broadcast(&[pkt], None);
        }
        for action in out.actions {
            match action {
                crate::server::plugin::PluginAction::SendMessage { player, message } => {
                    if let Some(addr) = self.find_player_addr(&player) {
                        self.send_mcpe_one(addr, packets::text_system(&message));
                    }
                }
                crate::server::plugin::PluginAction::Kick { player, reason } => {
                    if let Some(addr) = self.find_player_addr(&player) {
                        self.send_mcpe_one(addr, packets::disconnect(&reason));
                        self.on_disconnect(addr, &format!("kicked by plugin: {reason}"));
                    }
                }
                crate::server::plugin::PluginAction::RunCommand { command } => {
                    info!(
                        target: "purelegacy::plugin",
                        "Plugin requested console command: {command}"
                    );
                    let (out, stop) = crate::server::command::execute_console(self, &command);
                    if !out.trim().is_empty() {
                        info!(
                            target: "purelegacy::plugin",
                            "Plugin command result: {}",
                            out.trim()
                        );
                    }
                    if stop {
                        self.stop_requested = true;
                    }
                }
            }
        }
    }

    fn find_player_addr(&self, name: &str) -> Option<SocketAddr> {
        let needle = name.to_ascii_lowercase();
        self.players
            .iter()
            .find(|(_, p)| p.completed_login && p.name.to_ascii_lowercase() == needle)
            .map(|(addr, _)| *addr)
    }

    pub(crate) fn player_info_snapshot(
        &self,
        addr: SocketAddr,
    ) -> Option<crate::server::plugin::PlayerInfo> {
        let p = self.players.get(&addr)?;
        let ping_ms = self
            .rak
            .session_stats()
            .into_iter()
            .find(|s| s.addr == addr)
            .map(|s| s.srtt_ms)
            .unwrap_or(0.0);
        Some(crate::server::plugin::PlayerInfo {
            name: p.name.clone(),
            display_name: p.name.clone(),
            x: p.x,
            y: p.y,
            z: p.z,
            yaw: p.yaw,
            pitch: p.pitch,
            health: p.health,
            gamemode: p.gamemode,
            ping_ms,
        })
    }

    pub(crate) fn flush_outboxes(&mut self) {
        let _prof = crate::profiler::scope("server.flush_outboxes");
        let _net_prof = crate::profiler::scope("net.send");
        let mut overflow_disconnect: Vec<SocketAddr> = Vec::new();

        // 1) Drain completed bulk compression jobs (FIFO => per-player send
        //    order is preserved) and hand them to RakNet. A failed send puts
        //    the original packets back at the front of the player outbox.
        while let Some(mut res) = self.net_compress.try_recv() {
            let encoded = std::mem::take(&mut res.encoded);
            let encoded = if let Some(cipher) = self
                .players
                .get_mut(&res.addr)
                .and_then(|p| p.cipher.as_mut())
            {
                protocol::encryption::encrypt_batch(cipher, &encoded)
            } else {
                encoded
            };
            let ok = {
                let _s = crate::profiler::scope("net.rak_send");
                self.rak
                    .send(&res.addr, &encoded, RELIABILITY_RELIABLE_ORDERED)
            };
            let n = res.packets.len() as u64;
            if ok {
                crate::profiler::counter("net.chunks_sent", n);
                crate::profiler::counter("net.packets_sent", n);
                crate::profiler::counter("net.bulk_packets_sent", n);
                crate::profiler::counter("net.bytes_sent", encoded.len() as u64);
            } else {
                crate::profiler::counter("net.frames_requeued", n);
                if let Some(p) = self.players.get_mut(&res.addr) {
                    let mut outbox = Vec::with_capacity(res.packets.len() + p.outbox.len());
                    outbox.extend(res.packets);
                    outbox.append(&mut p.outbox);
                    p.outbox = outbox;
                    p.recount_outbox();
                    if Self::trim_outbox(p, &mut self.outbox_dropped)
                        && !overflow_disconnect.contains(&res.addr)
                    {
                        overflow_disconnect.push(res.addr);
                    }
                }
            }
        }

        // 2) Send critical packets immediately and submit bulk chunks to the
        //    async compression worker (never blocks the tick on zlib).
        {
            let rak = &mut self.rak;
            let dropped = &mut self.outbox_dropped;

            for (addr, p) in self.players.iter_mut() {
                if p.outbox.is_empty() {
                    continue;
                }
                let pkts = p.take_outbox();
                // Keep gameplay/control packets (including block break level
                // events) ahead of the chunk stream so bulk traffic cannot
                // starve short visual updates when the RakNet queue is full.
                let mut critical = Vec::with_capacity(pkts.len());
                let mut bulk = Vec::new();
                for pkt in pkts {
                    if pkt.first().copied() == Some(ids::FULL_CHUNK_DATA) {
                        bulk.push(pkt);
                    } else {
                        critical.push(pkt);
                    }
                }
                let mut requeue: Vec<Arc<[u8]>> = Vec::new();
                let mut rak_full = false;

                if !critical.is_empty() {
                    let encoded = {
                        let _e = crate::profiler::scope("net.batch_encode");
                        batch::encode(&critical)
                    };
                    let encoded = if let Some(cipher) = p.cipher.as_mut() {
                        protocol::encryption::encrypt_batch(cipher, &encoded)
                    } else {
                        encoded
                    };
                    if tracing::enabled!(tracing::Level::DEBUG) {
                        let preview_len = encoded.len().min(256);
                        let mut hex = String::with_capacity(preview_len * 2);
                        for b in &encoded[..preview_len] {
                            use std::fmt::Write as _;
                            let _ = write!(&mut hex, "{:02x}", b);
                        }
                        tracing::trace!(%addr, payload_len=encoded.len(), first_byte=encoded.first().copied().unwrap_or(0), preview_len, preview_hex=%hex, packets=critical.len(), "flush outbox critical");
                    }
                    let wire_len = encoded.len() as u64;
                    let ok = {
                        let _s = crate::profiler::scope("net.rak_send");
                        rak.send(addr, &encoded, RELIABILITY_RELIABLE_ORDERED)
                    };
                    if ok {
                        crate::profiler::counter("net.critical_packets", critical.len() as u64);
                        crate::profiler::counter("net.packets_sent", critical.len() as u64);
                        crate::profiler::counter("net.bytes_sent", wire_len);
                    }
                    if !ok {
                        requeue.extend(critical);
                        rak_full = true;
                    }
                }
                if !bulk.is_empty() {
                    // Async `net-compress`: submit ordered FULL_CHUNK_DATA
                    // batches; results are sent on later ticks (drained above).
                    // Bounded by `MAX_COMPRESS_INFLIGHT` to cap memory; the
                    // rest stays queued in the outbox.
                    let bulk_len = bulk.len();
                    let mut submitted = 0usize;
                    if !rak_full {
                        for chunk in bulk.chunks(MAX_BULK_PACKETS_PER_FLUSH) {
                            if self.net_compress.inflight() >= MAX_COMPRESS_INFLIGHT {
                                break;
                            }
                            if self.net_compress.submit(*addr, chunk.to_vec()) {
                                submitted += chunk.len();
                            } else {
                                // Worker gone: keep packets for a later retry.
                                break;
                            }
                        }
                    }
                    crate::profiler::counter("net.bulk_submitted", submitted as u64);
                    crate::profiler::counter("net.frames_requeued", (bulk_len - submitted) as u64);
                    requeue.extend(bulk.into_iter().skip(submitted));
                }
                if !requeue.is_empty() {
                    // Preserve original ordering: requeued (unsent/remaining) first.
                    p.outbox = requeue;
                    p.recount_outbox();
                    if Self::trim_outbox(p, dropped) {
                        overflow_disconnect.push(*addr);
                    }
                } else {
                    p.outbox_pressure = p.outbox_pressure.saturating_sub(1);
                }
            }
        }
        for addr in overflow_disconnect {
            warn!(%addr, "disconnecting slow client: outbox overflow pressure");
            self.on_disconnect(addr, "outbox overflow");
        }
    }

    fn chunk_coord_from_full_chunk_data(pkt: &[u8]) -> Option<(i32, i32)> {
        if pkt.first().copied() != Some(ids::FULL_CHUNK_DATA) {
            return None;
        }
        let mut r = Reader::new(&pkt[1..]);
        let cx = r.varint().ok()?;
        let cz = r.varint().ok()?;
        Some((cx, cz))
    }

    /// Bound per-player outbound queue. Non-chunk packets are dropped first.
    /// FULL_CHUNK_DATA packets are only dropped as a last resort under hard
    /// pressure; dropped chunks are unmarked so `stream_chunks` can resend them.
    /// This prevents unbounded memory growth for slow/stalled clients.
    /// Returns `true` if the client should be disconnected for sustained overflow.
    fn trim_outbox(player: &mut Player, dropped: &mut u64) -> bool {
        // A 32-chunk stream can exceed 2 MiB before batch compression.
        let mut bytes = player.outbox_bytes;
        if player.outbox.len() <= MAX_OUTBOX_PACKETS && bytes <= MAX_OUTBOX_BYTES {
            player.outbox_pressure = player.outbox_pressure.saturating_sub(1);
            return false;
        }

        let mut dropped_chunks = 0u32;
        let mut dropped_any = 0u32;

        // Phase 1: drop non-chunk packets from the front (oldest first).
        // Rebuild once instead of shifting the Vec tail for every removal.
        let mut original = std::mem::take(&mut player.outbox);
        let mut retained = Vec::with_capacity(original.len());
        let mut remaining = original.len();
        for pkt in original.drain(..) {
            let is_chunk = pkt.first().copied() == Some(ids::FULL_CHUNK_DATA);
            let over = remaining > MAX_OUTBOX_PACKETS || bytes > MAX_OUTBOX_BYTES;
            if over && !is_chunk {
                bytes = bytes.saturating_sub(pkt.len());
                *dropped += 1;
                dropped_any += 1;
            } else {
                retained.push(pkt);
            }
            remaining -= 1;
        }
        player.outbox = retained;
        player.recount_outbox();

        // Phase 2: hard pressure - drop oldest chunk packets, but unmark them so
        // they can be resent. Requeue at back to avoid hot-loop thrashing.
        let mut original = std::mem::take(&mut player.outbox);
        let mut retained = Vec::with_capacity(original.len());
        let mut remaining = original.len();
        for pkt in original.drain(..) {
            let is_chunk = pkt.first().copied() == Some(ids::FULL_CHUNK_DATA);
            let over = remaining > MAX_OUTBOX_PACKETS || bytes > MAX_OUTBOX_BYTES;
            if over && is_chunk {
                let parsed = Self::chunk_coord_from_full_chunk_data(&pkt);
                if let Some((cx, cz)) = parsed {
                    if player.unmark_chunk_sent(cx, cz) {
                        player.chunk_queue.push_back((cx, cz));
                    }
                    bytes = bytes.saturating_sub(pkt.len());
                    *dropped += 1;
                    dropped_any += 1;
                    dropped_chunks += 1;
                } else {
                    warn!("failed to parse FULL_CHUNK_DATA outbox packet during trim; skipping");
                    retained.push(pkt);
                }
            } else {
                retained.push(pkt);
            }
            remaining -= 1;
        }
        player.outbox = retained;
        player.recount_outbox();

        let still_over = player.outbox.len() > MAX_OUTBOX_PACKETS || bytes > MAX_OUTBOX_BYTES;
        if dropped_any > 0 || still_over {
            let inc = if dropped_chunks > 0 || still_over {
                OUTBOX_PRESSURE_CHUNK_DROP_INCREMENT
            } else {
                OUTBOX_PRESSURE_PACKET_DROP_INCREMENT
            };
            player.outbox_pressure = player.outbox_pressure.saturating_add(inc);
        } else {
            player.outbox_pressure = player.outbox_pressure.saturating_sub(1);
        }

        // A fresh join can temporarily burst chunks. Keep dropping/requeueing
        // instead of disconnecting; this removes connection-time ping spikes/overflow.
        false
    }

    pub(crate) fn send_mcpe(&mut self, addr: SocketAddr, pkts: &[Vec<u8>]) {
        if pkts.is_empty() {
            return;
        }
        if !self.players.contains_key(&addr) {
            let b = batch::encode(pkts);
            self.rak.send(&addr, &b, RELIABILITY_RELIABLE_ORDERED);
            return;
        }
        let shared: Vec<Arc<[u8]>> = pkts
            .iter()
            .map(|pkt| Arc::<[u8]>::from(pkt.as_slice()))
            .collect();
        self.send_mcpe_shared(addr, &shared);
    }

    pub(crate) fn send_mcpe_shared(&mut self, addr: SocketAddr, pkts: &[Arc<[u8]>]) {
        if pkts.is_empty() {
            return;
        }
        if !self.players.contains_key(&addr) {
            let b = batch::encode(pkts);
            self.rak.send(&addr, &b, RELIABILITY_RELIABLE_ORDERED);
            return;
        }
        let overflow = if let Some(p) = self.players.get_mut(&addr) {
            p.outbox_extend(pkts);
            Self::trim_outbox(p, &mut self.outbox_dropped)
        } else {
            false
        };
        if overflow {
            warn!(%addr, "disconnecting slow client: outbox overflow pressure");
            self.on_disconnect(addr, "outbox overflow");
        }
    }
    pub(crate) fn send_mcpe_one(&mut self, addr: SocketAddr, pkt: Vec<u8>) {
        // This is the hot path for FULL_CHUNK_DATA. Taking ownership here
        // avoids cloning a large Vec before converting it to the shared outbox
        // representation.
        let overflow = if let Some(p) = self.players.get_mut(&addr) {
            p.outbox_push(Arc::<[u8]>::from(pkt));
            Self::trim_outbox(p, &mut self.outbox_dropped)
        } else {
            let batch = batch::encode(&[pkt]);
            self.rak.send(&addr, &batch, RELIABILITY_RELIABLE_ORDERED);
            false
        };
        if overflow {
            warn!(%addr, "disconnecting slow client: outbox overflow pressure");
            self.on_disconnect(addr, "outbox overflow");
        }
    }

    pub(crate) fn send_mcpe_shared_one(&mut self, addr: SocketAddr, pkt: Arc<[u8]>) {
        self.send_mcpe_shared(addr, std::slice::from_ref(&pkt));
    }
    pub fn broadcast_particle(
        &mut self,
        particle: protocol::particles::Particle,
        x: f32,
        y: f32,
        z: f32,
    ) {
        self.broadcast(&[protocol::packets::particle(particle, x, y, z)], None);
    }

    pub fn broadcast_particle_event(&mut self, event_id: i32, x: f32, y: f32, z: f32, data: i32) {
        self.broadcast(
            &[protocol::packets::level_event(event_id, x, y, z, data)],
            None,
        );
    }

    pub(crate) fn broadcast(&mut self, pkts: &[Vec<u8>], except: Option<SocketAddr>) {
        if pkts.is_empty() {
            return;
        }
        let shared: Vec<Arc<[u8]>> = pkts
            .iter()
            .map(|pkt| Arc::<[u8]>::from(pkt.as_slice()))
            .collect();
        self.broadcast_shared(&shared, except);
    }

    pub(crate) fn broadcast_shared(&mut self, shared: &[Arc<[u8]>], except: Option<SocketAddr>) {
        if shared.is_empty() {
            return;
        }
        let mut overflow_disconnect: Vec<SocketAddr> = Vec::new();
        {
            let dropped = &mut self.outbox_dropped;
            for (a, p) in self.players.iter_mut() {
                if Some(*a) != except && p.spawned {
                    p.outbox_extend(shared);
                    if Self::trim_outbox(p, dropped) {
                        overflow_disconnect.push(*a);
                    }
                }
            }
        }
        for addr in overflow_disconnect {
            warn!(%addr, "disconnecting slow client: outbox overflow pressure");
            self.on_disconnect(addr, "outbox overflow");
        }
    }

    /// Send block state only to players whose client has the affected chunk.
    /// Broadcasting block entity NBT globally makes clients process updates
    /// for chunks they don't have open and can cause unrelated tile entities
    /// to be recreated when another one changes.
    pub(crate) fn broadcast_chunk_shared(
        &mut self,
        shared: &[Arc<[u8]>],
        chunk: (i32, i32),
        except: Option<SocketAddr>,
    ) {
        if shared.is_empty() {
            return;
        }
        let mut overflow_disconnect = Vec::new();
        {
            let dropped = &mut self.outbox_dropped;
            for (addr, player) in self.players.iter_mut() {
                if Some(*addr) != except && player.spawned && player.sent_chunks.contains(&chunk) {
                    player.outbox_extend(shared);
                    if Self::trim_outbox(player, dropped) {
                        overflow_disconnect.push(*addr);
                    }
                }
            }
        }
        for addr in overflow_disconnect {
            warn!(%addr, "disconnecting slow client: outbox overflow pressure");
            self.on_disconnect(addr, "outbox overflow");
        }
    }

    pub(crate) fn broadcast_chunk(
        &mut self,
        packets: &[Vec<u8>],
        chunk: (i32, i32),
        except: Option<SocketAddr>,
    ) {
        let shared: Vec<Arc<[u8]>> = packets
            .iter()
            .map(|packet| Arc::<[u8]>::from(packet.as_slice()))
            .collect();
        self.broadcast_chunk_shared(&shared, chunk, except);
    }

    pub(crate) fn on_disconnect(&mut self, addr: SocketAddr, reason: &str) {
        // Persist/return anything held in an open container window first.
        self.close_player_window(addr);
        let Some(player) = self.players.remove(&addr) else {
            return;
        };
        self.entities.forget_player(addr);
        self.rak.remove(&addr);
        if !player.completed_login {
            return;
        }
        let plugin_info = crate::server::plugin::PlayerInfo {
            name: player.name.clone(),
            display_name: player.name.clone(),
            x: player.x,
            y: player.y,
            z: player.z,
            yaw: player.yaw,
            pitch: player.pitch,
            health: player.health,
            gamemode: player.gamemode,
            ping_ms: 0.0,
        };
        self.world.save_player(&player);
        info!("{} left the game ({})", player.name, reason);
        let left = self.tf("server.player_left", &[&player.name]);
        self.broadcast(
            &[
                packets::remove_entity(player.entity_id),
                packets::player_list_remove(&[player.uuid_wire]),
                packets::text_system(&left),
            ],
            None,
        );

        let out = self.plugins.fire_player_quit(plugin_info, reason);
        self.apply_plugin_output(out);
    }

    pub fn shutdown(&mut self, reason: &str) {
        let addrs: Vec<SocketAddr> = self.players.keys().copied().collect();
        for addr in addrs {
            self.send_mcpe_one(addr, packets::disconnect(reason));
        }
        self.flush_outboxes();
        for player in self.players.values() {
            if player.is_logged_in() {
                self.world.save_player(player);
            }
        }
        for addr in self.players.keys().copied().collect::<Vec<_>>() {
            self.rak.disconnect(&addr);
        }
        self.players.clear();
        self.plugins.shutdown();
        self.world.shutdown_storage();
        if let Err(e) = crate::world_storage::write_level_dat(
            std::path::Path::new(&self.world_dir),
            self.world_seed,
            &self.world_name,
            self.config.gamemode,
            self.world_time as i64,
        ) {
            tracing::warn!(target: "purelegacy::server", "Failed to save level.dat time: {e}");
        }
    }

    pub fn query_info(&self) -> crate::server::query::QueryInfo {
        crate::server::query::QueryInfo {
            hostname: self.config.motd.clone(),
            gametype: "SMP".to_string(),
            map: "world".to_string(),
            num_players: self.players.values().filter(|p| p.completed_login).count(),
            max_players: self.config.max_players as usize,
            hostport: self.config.port,
            hostip: "0.0.0.0".to_string(),
            version: protocol::ids::MINECRAFT_VERSION_NETWORK.to_string(),
            server_engine: "PureLegacy".to_string(),
            whitelist: if self.config.whitelist || self.admin.whitelist_enabled() {
                "on".to_string()
            } else {
                "off".to_string()
            },
            players: self
                .players
                .values()
                .filter(|p| p.completed_login)
                .map(|p| p.name.clone())
                .collect(),
        }
    }
}

#[cfg(test)]
mod outbox_tests {
    use super::*;

    #[test]
    fn rejected_large_chunk_batch_falls_back_to_smaller_prefix() {
        let packets = vec![vec![1u8; 8]; 8];
        let mut attempted = Vec::new();
        let sent = send_bulk_prefix(&packets, 8, |encoded| {
            let count = batch::decode(encoded).unwrap().len();
            attempted.push(count);
            count <= 2
        });
        assert_eq!(attempted, [8, 4, 2]);
        assert_eq!(sent, 2);
    }

    #[test]
    fn accepted_chunk_batch_never_exceeds_configured_limit() {
        let packets = vec![vec![1u8; 8]; 12];
        let sent = send_bulk_prefix(&packets, 8, |_| true);
        assert_eq!(sent, 8);
    }

    #[test]
    fn outbox_counters_track_contents() {
        let mut p = Player::new(crate::server::player::PlayerInit {
            name: "Tester".into(),
            uuid_wire: [0u8; 16],
            entity_id: 1,
            runtime_id: 1,
            pos: (0.0, 64.0, 0.0),
            gamemode: 0,
        });
        let chunk: Arc<[u8]> = Arc::from(vec![ids::FULL_CHUNK_DATA, 1, 2].into_boxed_slice());
        let text: Arc<[u8]> = Arc::from(vec![ids::TEXT, 3].into_boxed_slice());
        p.outbox_extend(&[chunk.clone(), text.clone()]);
        assert_eq!(p.outbox.len(), 2);
        assert_eq!(p.outbox_chunks, 1);
        assert_eq!(p.outbox_bytes, chunk.len() + text.len());

        let taken = p.take_outbox();
        assert_eq!(taken.len(), 2);
        assert_eq!(p.outbox_chunks, 0);
        assert_eq!(p.outbox_bytes, 0);

        p.outbox = taken;
        p.recount_outbox();
        assert_eq!(p.outbox_chunks, 1);
    }
}
