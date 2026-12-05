//! Strict Bedrock 1.1.5 / protocol-113 biome registry.
//!
//! The supported set is exactly `PROTOCOL_113_BIOMES`: no synthetic mutated
//! ids, no Java-only ids, no newer Bedrock ids. Unknown ids are mapped back to
//! `OCEAN` before anything is sent in a `FullChunkData` packet.

pub use crate::blocks::ids::{
    AIR as BLOCK_AIR, BEDROCK as BLOCK_BEDROCK, DIRT as BLOCK_DIRT, GRASS as BLOCK_GRASS,
    GRAVEL as BLOCK_GRAVEL, ICE as BLOCK_ICE, MYCELIUM as BLOCK_MYCELIUM, SAND as BLOCK_SAND,
    SANDSTONE as BLOCK_SANDSTONE, STAINED_HARDENED_CLAY as BLOCK_STAINED_HARDENED_CLAY,
    STONE as BLOCK_STONE, WATER as BLOCK_WATER,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Biome(pub u8);

/// Exact protocol-113 biome set requested for Bedrock 1.1.5.
///
/// Ordered by numeric id. There are no ids outside this list.
#[cfg(test)]
pub const PROTOCOL_113_BIOMES: [Biome; 34] = [
    Biome::OCEAN,                 // 0
    Biome::PLAINS,                // 1
    Biome::DESERT,                // 2
    Biome::MOUNTAINS,             // 3
    Biome::FOREST,                // 4
    Biome::TAIGA,                 // 5
    Biome::SWAMP,                 // 6
    Biome::RIVER,                 // 7
    Biome::HELL,                  // 8
    Biome::END,                   // 9
    Biome::FROZEN_OCEAN,          // 10
    Biome::FROZEN_RIVER,          // 11
    Biome::ICE_PLAINS,            // 12
    Biome::ICE_MOUNTAINS,         // 13
    Biome::MUSHROOM_ISLAND,       // 14
    Biome::MUSHROOM_ISLAND_SHORE, // 15
    Biome::BEACH,                 // 16
    Biome::DESERT_HILLS,          // 17
    Biome::FOREST_HILLS,          // 18
    Biome::TAIGA_HILLS,           // 19
    Biome::SMALL_MOUNTAINS,       // 20
    Biome::BIRCH_FOREST,          // 27
    Biome::BIRCH_FOREST_HILLS,    // 28
    Biome::ROOFED_FOREST,         // 29
    Biome::COLD_TAIGA,            // 30
    Biome::COLD_TAIGA_HILLS,      // 31
    Biome::MEGA_TAIGA,            // 32
    Biome::MEGA_TAIGA_HILLS,      // 33
    Biome::EXTREME_HILLS_PLUS,    // 34
    Biome::SAVANNA,               // 35
    Biome::SAVANNA_PLATEAU,       // 36
    Biome::MESA,                  // 37
    Biome::MESA_PLATEAU_F,        // 38
    Biome::MESA_PLATEAU,          // 39
];

impl Biome {
    pub const OCEAN: Self = Self(0);
    pub const PLAINS: Self = Self(1);
    pub const DESERT: Self = Self(2);
    pub const MOUNTAINS: Self = Self(3);
    pub const FOREST: Self = Self(4);
    pub const TAIGA: Self = Self(5);
    pub const SWAMP: Self = Self(6);
    pub const RIVER: Self = Self(7);
    pub const HELL: Self = Self(8);
    pub const END: Self = Self(9);
    pub const FROZEN_OCEAN: Self = Self(10);
    pub const FROZEN_RIVER: Self = Self(11);
    pub const ICE_PLAINS: Self = Self(12);
    pub const ICE_MOUNTAINS: Self = Self(13);
    pub const MUSHROOM_ISLAND: Self = Self(14);
    pub const MUSHROOM_ISLAND_SHORE: Self = Self(15);
    pub const BEACH: Self = Self(16);
    pub const DESERT_HILLS: Self = Self(17);
    pub const FOREST_HILLS: Self = Self(18);
    pub const TAIGA_HILLS: Self = Self(19);
    pub const SMALL_MOUNTAINS: Self = Self(20);
    pub const BIRCH_FOREST: Self = Self(27);
    pub const BIRCH_FOREST_HILLS: Self = Self(28);
    pub const ROOFED_FOREST: Self = Self(29);
    pub const COLD_TAIGA: Self = Self(30);
    pub const COLD_TAIGA_HILLS: Self = Self(31);
    pub const MEGA_TAIGA: Self = Self(32);
    pub const MEGA_TAIGA_HILLS: Self = Self(33);
    pub const EXTREME_HILLS_PLUS: Self = Self(34);
    pub const SAVANNA: Self = Self(35);
    pub const SAVANNA_PLATEAU: Self = Self(36);
    pub const MESA: Self = Self(37);
    pub const MESA_PLATEAU_F: Self = Self(38);
    pub const MESA_PLATEAU: Self = Self(39);

    /// Strict protocol-113 id. Unknown ids become `OCEAN`.
    #[inline]
    pub fn from_id(id: u8) -> Self {
        Self::from_raw_id(id as i32)
    }

    /// Strict protocol-113 id for signed/layer ids. Unknown ids become `OCEAN`.
    #[inline]
    pub fn from_raw_id(id: i32) -> Self {
        match id {
            0 => Self::OCEAN,
            1 => Self::PLAINS,
            2 => Self::DESERT,
            3 => Self::MOUNTAINS,
            4 => Self::FOREST,
            5 => Self::TAIGA,
            6 => Self::SWAMP,
            7 => Self::RIVER,
            8 => Self::HELL,
            9 => Self::END,
            10 => Self::FROZEN_OCEAN,
            11 => Self::FROZEN_RIVER,
            12 => Self::ICE_PLAINS,
            13 => Self::ICE_MOUNTAINS,
            14 => Self::MUSHROOM_ISLAND,
            15 => Self::MUSHROOM_ISLAND_SHORE,
            16 => Self::BEACH,
            17 => Self::DESERT_HILLS,
            18 => Self::FOREST_HILLS,
            19 => Self::TAIGA_HILLS,
            20 => Self::SMALL_MOUNTAINS,
            27 => Self::BIRCH_FOREST,
            28 => Self::BIRCH_FOREST_HILLS,
            29 => Self::ROOFED_FOREST,
            30 => Self::COLD_TAIGA,
            31 => Self::COLD_TAIGA_HILLS,
            32 => Self::MEGA_TAIGA,
            33 => Self::MEGA_TAIGA_HILLS,
            34 => Self::EXTREME_HILLS_PLUS,
            35 => Self::SAVANNA,
            36 => Self::SAVANNA_PLATEAU,
            37 => Self::MESA,
            38 => Self::MESA_PLATEAU_F,
            39 => Self::MESA_PLATEAU,
            _ => Self::OCEAN,
        }
    }

    #[inline]
    pub const fn id(self) -> u8 {
        self.0
    }

    #[cfg(test)]
    pub const fn all() -> &'static [Biome] {
        &PROTOCOL_113_BIOMES
    }

    #[cfg(test)]
    pub fn is_protocol_113_supported(self) -> bool {
        PROTOCOL_113_BIOMES.contains(&self)
    }

    /// `BiomeProperties.baseHeight`.
    pub fn base_height(self) -> f32 {
        match self.0 {
            0 | 10 => -1.0,
            1 | 2 | 12 | 35 => 0.125,
            3 | 34 => 1.0,
            4 | 27 | 29 | 37 => 0.1,
            5 | 14 | 30 | 32 => 0.2,
            6 => -0.2,
            7 | 11 => -0.5,
            8 | 9 => 0.1,
            13 | 17 | 18 | 19 | 31 | 33 => 0.45,
            15 | 16 => 0.0,
            20 => 0.8,
            28 => 0.45,
            36 | 38 | 39 => 1.5,
            _ => 0.1,
        }
    }

    /// `BiomeProperties.heightVariation`.
    pub fn height_variation(self) -> f32 {
        match self.0 {
            0 | 10 => 0.1,
            1 | 2 | 12 | 35 => 0.05,
            3 | 34 => 0.5,
            4 | 5 | 27 | 29 | 30 | 32 => 0.2,
            6 => 0.1,
            7 | 11 => 0.0,
            8 | 9 => 0.2,
            13 | 14 | 17 | 18 | 19 | 20 | 28 | 31 | 33 => 0.3,
            15 | 16 => 0.025,
            36 | 38 | 39 => 0.025,
            _ => 0.2,
        }
    }

    pub fn temperature(self) -> f32 {
        match self.0 {
            2 | 8 | 17 | 37 | 38 | 39 => 2.0,
            1 | 6 | 16 => 0.8,
            3 | 20 | 34 => 0.2,
            4 | 18 | 29 => 0.7,
            5 | 19 => 0.25,
            10 | 11 | 12 | 13 => 0.0,
            14 | 15 => 0.9,
            27 | 28 => 0.6,
            30 | 31 => -0.5,
            32 | 33 => 0.3,
            35 => 1.2,
            36 => 1.0,
            _ => 0.5,
        }
    }

    pub fn top_block(self) -> u8 {
        match self.0 {
            2 | 16 | 17 | 38 | 39 | 37 => BLOCK_SAND,
            14 | 15 => BLOCK_MYCELIUM,
            _ => BLOCK_GRASS,
        }
    }

    pub fn filler_block(self) -> u8 {
        match self.0 {
            2 | 16 | 17 => BLOCK_SAND,
            37 | 38 | 39 => BLOCK_STAINED_HARDENED_CLAY,
            _ => BLOCK_DIRT,
        }
    }

    pub fn is_oceanic(self) -> bool {
        matches!(self.0, 0 | 10)
    }

    pub fn is_snowy(self) -> bool {
        matches!(self.0, 10 | 11 | 12 | 13 | 30 | 31)
    }

    pub fn temp_category(self) -> TempCategory {
        if self.is_oceanic() {
            TempCategory::Ocean
        } else if self.temperature() < 0.2 {
            TempCategory::Cold
        } else if self.temperature() < 1.0 {
            TempCategory::Medium
        } else {
            TempCategory::Warm
        }
    }

    pub fn is_jungle(self) -> bool {
        false
    }

    pub fn is_mesa(self) -> bool {
        matches!(self.0, 37 | 38 | 39)
    }

    pub fn is_jungle_compatible(self) -> bool {
        self.is_oceanic()
    }

    pub fn biomes_equal_or_mesa_plateau(self, other: Biome) -> bool {
        self == other || (self.is_mesa() && other.is_mesa())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TempCategory {
    Ocean,
    Cold,
    Medium,
    Warm,
}

pub fn can_biomes_be_neighbors(a: Biome, b: Biome) -> bool {
    if a.biomes_equal_or_mesa_plateau(b) {
        return true;
    }
    let ca = a.temp_category();
    let cb = b.temp_category();
    ca == cb || ca == TempCategory::Medium || cb == TempCategory::Medium
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vanilla_properties() {
        assert_eq!(Biome::OCEAN.base_height(), -1.0);
        assert_eq!(Biome::MOUNTAINS.height_variation(), 0.5);
        assert_eq!(Biome::DESERT.temperature(), 2.0);
        assert!(Biome::FROZEN_OCEAN.is_oceanic());
        assert_eq!(Biome::all().len(), 34);
        assert!(Biome::all().iter().all(|b| b.is_protocol_113_supported()));
    }

    #[test]
    fn strict_protocol_113_ids() {
        assert_eq!(Biome::from_id(21), Biome::OCEAN); // no JUNGLE id 21
        assert_eq!(Biome::from_id(24), Biome::OCEAN); // no DEEP_OCEAN id 24
        assert_eq!(Biome::from_id(129), Biome::OCEAN); // no mutated ids
        assert_eq!(Biome::from_id(250), Biome::OCEAN);
    }
}
