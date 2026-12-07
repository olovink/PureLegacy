//! Generic block-container windows (chest, furnace, dispenser, ...).
//!
//! The window itself is tracked by [`crate::server::player::OpenWindow`]; this
//! module only classifies blocks and opens the matching window type. Contents
//! live in the world's persisted block-entity store.

use protocol::types::Item;
use std::net::SocketAddr;

use crate::server::player::WindowOwner;
use crate::server::Server;

/// Window id used for server-opened containers (one window per player).
pub const CONTAINER_WINDOW_ID: u8 = 1;

/// Storage containers supported by the generic window path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContainerKind {
    Chest,
    Furnace,
    Dispenser,
    Dropper,
    Hopper,
    BrewingStand,
    Jukebox,
}

impl ContainerKind {
    /// Classify a block by its registry name.
    pub fn from_block(id: u8, meta: u8) -> Option<Self> {
        match crate::blocks::block_name(id, meta) {
            "chest" | "trapped_chest" => Some(Self::Chest),
            "furnace" | "burning_furnace" => Some(Self::Furnace),
            "dispenser" => Some(Self::Dispenser),
            "dropper" => Some(Self::Dropper),
            "hopper" => Some(Self::Hopper),
            "brewing_stand" => Some(Self::BrewingStand),
            "jukebox" => Some(Self::Jukebox),
            _ => None,
        }
    }

    /// `InventoryNetworkIds` value sent in `ContainerOpen`.
    pub fn window_type(self) -> u8 {
        match self {
            Self::Chest => 0,
            Self::Furnace => 2,
            Self::BrewingStand => 4,
            Self::Dispenser => 6,
            Self::Dropper => 7,
            Self::Hopper => 8,
            Self::Jukebox => 17,
        }
    }

    /// Number of slots the window exposes.
    pub fn slots(self) -> usize {
        match self {
            Self::Chest => 27,
            Self::Furnace => 3,
            Self::Dispenser | Self::Dropper => 9,
            Self::Hopper => 5,
            Self::BrewingStand => 5,
            Self::Jukebox => 1,
        }
    }
}

impl Server {
    /// Close any container windows backed by `pos` (block is being broken).
    pub(crate) fn close_windows_at_block(&mut self, pos: (i32, i32, i32)) {
        let open: Vec<(SocketAddr, u8)> = self
            .players
            .iter()
            .filter_map(|(addr, p)| {
                p.open_window
                    .as_ref()
                    .filter(|w| w.owner == WindowOwner::Block(pos))
                    .map(|w| (*addr, w.window_id))
            })
            .collect();
        for (addr, window_id) in open {
            if let Some(p) = self.players.get_mut(&addr) {
                p.close_container_window(window_id);
            }
            self.send_mcpe_one(addr, protocol::packets::container_close(window_id));
        }
    }

    /// Open a block container window for `addr`, creating its storage lazily.
    pub(crate) fn open_block_container(
        &mut self,
        addr: SocketAddr,
        pos: (i32, i32, i32),
        kind: ContainerKind,
    ) {
        let slots = match self.world.block_entity(pos) {
            Some(slots) => {
                let mut slots = slots.clone();
                slots.resize(kind.slots(), Item::AIR);
                slots
            }
            None => vec![Item::AIR; kind.slots()],
        };
        let player_entity_id = {
            let Some(p) = self.players.get_mut(&addr) else {
                return;
            };
            if !p.is_spawned() || p.dead || p.is_spectator() {
                return;
            }
            if !p.open_container_window(
                CONTAINER_WINDOW_ID,
                WindowOwner::Block(pos),
                kind.window_type(),
                slots.clone(),
            ) {
                return;
            }
            p.entity_id
        };
        self.send_mcpe(
            addr,
            &[
                protocol::packets::container_open(
                    CONTAINER_WINDOW_ID,
                    kind.window_type(),
                    pos.0,
                    pos.1,
                    pos.2,
                    -1,
                ),
                protocol::packets::container_set_content(
                    CONTAINER_WINDOW_ID,
                    player_entity_id,
                    &slots,
                    &[],
                ),
            ],
        );
        if kind == ContainerKind::Furnace {
            self.activate_furnace(pos);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_the_supported_containers() {
        assert_eq!(ContainerKind::from_block(54, 0), Some(ContainerKind::Chest));
        assert_eq!(
            ContainerKind::from_block(61, 0),
            Some(ContainerKind::Furnace)
        );
        assert_eq!(
            ContainerKind::from_block(23, 0),
            Some(ContainerKind::Dispenser)
        );
        assert_eq!(
            ContainerKind::from_block(158, 0),
            Some(ContainerKind::Dropper)
        );
        assert_eq!(
            ContainerKind::from_block(154, 0),
            Some(ContainerKind::Hopper)
        );
        assert_eq!(ContainerKind::from_block(1, 0), None);
        assert_eq!(ContainerKind::Chest.slots(), 27);
        assert_eq!(ContainerKind::Furnace.slots(), 3);
    }
}
