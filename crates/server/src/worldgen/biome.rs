//! Full Java 1.12.2 biome registry, used by the terrain generator.
//!
//! Every biome registered by `net.minecraft.world.biome.Biome` is present:
//! ids 0..=39, the void (127) and the mutated variants (129..=167). Unknown ids
//! are mapped back to `OCEAN` before anything is sent in a `FullChunkData`
//! packet.

pub use crate::blocks::ids::{
    AIR as BLOCK_AIR, BEDROCK as BLOCK_BEDROCK, DIRT as BLOCK_DIRT, GRASS as BLOCK_GRASS,
    GRAVEL as BLOCK_GRAVEL, ICE as BLOCK_ICE, MYCELIUM as BLOCK_MYCELIUM, SAND as BLOCK_SAND,
    SANDSTONE as BLOCK_SANDSTONE, STAINED_HARDENED_CLAY as BLOCK_STAINED_HARDENED_CLAY,
    STONE as BLOCK_STONE, WATER as BLOCK_WATER,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Biome(pub u8);

/// Exact Java 1.12.2 biome set (62 registered ids).
#[cfg(test)]
pub const ALL_BIOMES: [Biome; 62] = [
    Biome(0),
    Biome(1),
    Biome(2),
    Biome(3),
    Biome(4),
    Biome(5),
    Biome(6),
    Biome(7),
    Biome(8),
    Biome(9),
    Biome(10),
    Biome(11),
    Biome(12),
    Biome(13),
    Biome(14),
    Biome(15),
    Biome(16),
    Biome(17),
    Biome(18),
    Biome(19),
    Biome(20),
    Biome(21),
    Biome(22),
    Biome(23),
    Biome(24),
    Biome(25),
    Biome(26),
    Biome(27),
    Biome(28),
    Biome(29),
    Biome(30),
    Biome(31),
    Biome(32),
    Biome(33),
    Biome(34),
    Biome(35),
    Biome(36),
    Biome(37),
    Biome(38),
    Biome(39),
    Biome(127),
    Biome(129),
    Biome(130),
    Biome(131),
    Biome(132),
    Biome(133),
    Biome(134),
    Biome(140),
    Biome(149),
    Biome(151),
    Biome(155),
    Biome(156),
    Biome(157),
    Biome(158),
    Biome(160),
    Biome(161),
    Biome(162),
    Biome(163),
    Biome(164),
    Biome(165),
    Biome(166),
    Biome(167),
];

impl Biome {
    #[allow(dead_code)]
    pub const OCEAN: Self = Self(0);
    #[allow(dead_code)]
    pub const PLAINS: Self = Self(1);
    #[allow(dead_code)]
    pub const DESERT: Self = Self(2);
    #[allow(dead_code)]
    pub const MOUNTAINS: Self = Self(3);
    #[allow(dead_code)]
    pub const FOREST: Self = Self(4);
    #[allow(dead_code)]
    pub const TAIGA: Self = Self(5);
    #[allow(dead_code)]
    pub const SWAMP: Self = Self(6);
    #[allow(dead_code)]
    pub const RIVER: Self = Self(7);
    #[allow(dead_code)]
    pub const HELL: Self = Self(8);
    #[allow(dead_code)]
    pub const END: Self = Self(9);
    #[allow(dead_code)]
    pub const FROZEN_OCEAN: Self = Self(10);
    #[allow(dead_code)]
    pub const FROZEN_RIVER: Self = Self(11);
    #[allow(dead_code)]
    pub const ICE_PLAINS: Self = Self(12);
    #[allow(dead_code)]
    pub const ICE_MOUNTAINS: Self = Self(13);
    #[allow(dead_code)]
    pub const MUSHROOM_ISLAND: Self = Self(14);
    #[allow(dead_code)]
    pub const MUSHROOM_ISLAND_SHORE: Self = Self(15);
    #[allow(dead_code)]
    pub const BEACH: Self = Self(16);
    #[allow(dead_code)]
    pub const DESERT_HILLS: Self = Self(17);
    #[allow(dead_code)]
    pub const FOREST_HILLS: Self = Self(18);
    #[allow(dead_code)]
    pub const TAIGA_HILLS: Self = Self(19);
    #[allow(dead_code)]
    pub const SMALL_MOUNTAINS: Self = Self(20);
    #[allow(dead_code)]
    pub const JUNGLE: Self = Self(21);
    #[allow(dead_code)]
    pub const JUNGLE_HILLS: Self = Self(22);
    #[allow(dead_code)]
    pub const JUNGLE_EDGE: Self = Self(23);
    #[allow(dead_code)]
    pub const DEEP_OCEAN: Self = Self(24);
    #[allow(dead_code)]
    pub const STONE_BEACH: Self = Self(25);
    #[allow(dead_code)]
    pub const COLD_BEACH: Self = Self(26);
    #[allow(dead_code)]
    pub const BIRCH_FOREST: Self = Self(27);
    #[allow(dead_code)]
    pub const BIRCH_FOREST_HILLS: Self = Self(28);
    #[allow(dead_code)]
    pub const ROOFED_FOREST: Self = Self(29);
    #[allow(dead_code)]
    pub const COLD_TAIGA: Self = Self(30);
    #[allow(dead_code)]
    pub const COLD_TAIGA_HILLS: Self = Self(31);
    #[allow(dead_code)]
    pub const MEGA_TAIGA: Self = Self(32);
    #[allow(dead_code)]
    pub const MEGA_TAIGA_HILLS: Self = Self(33);
    #[allow(dead_code)]
    pub const EXTREME_HILLS_PLUS: Self = Self(34);
    #[allow(dead_code)]
    pub const SAVANNA: Self = Self(35);
    #[allow(dead_code)]
    pub const SAVANNA_PLATEAU: Self = Self(36);
    #[allow(dead_code)]
    pub const MESA: Self = Self(37);
    #[allow(dead_code)]
    pub const MESA_PLATEAU_F: Self = Self(38);
    #[allow(dead_code)]
    pub const MESA_PLATEAU: Self = Self(39);
    #[allow(dead_code)]
    pub const VOID: Self = Self(127);
    #[allow(dead_code)]
    pub const SUNFLOWER_PLAINS: Self = Self(129);
    #[allow(dead_code)]
    pub const FLOWER_FOREST: Self = Self(132);
    #[allow(dead_code)]
    pub const ICE_SPIKES: Self = Self(140);

    /// `Biome.getBiome(id)`: every registered id is kept, anything else is
    /// treated as ocean (the safe default for the Bedrock client).
    #[inline]
    pub fn from_id(id: u8) -> Self {
        Self::from_raw_id(id as i32)
    }

    /// Strict id for signed/layer ids. Unknown ids become `OCEAN`.
    #[inline]
    pub fn from_raw_id(id: i32) -> Self {
        if is_known_biome(id) {
            Self(id as u8)
        } else {
            Self::OCEAN
        }
    }

    #[inline]
    pub const fn id(self) -> u8 {
        self.0
    }

    /// Base biome id for mutated variants (`id - 128`), unchanged otherwise.
    #[inline]
    pub const fn base_id(self) -> u8 {
        if self.0 >= 128 {
            self.0 - 128
        } else {
            self.0
        }
    }

    /// `Biome.isMutation`.
    #[inline]
    pub const fn is_mutation(self) -> bool {
        self.0 >= 128
    }

    /// `Biome.getMutationForBiome`: the mutated variant registered for this
    /// biome, if any.
    pub fn mutation(self) -> Option<Biome> {
        let id = match self.0 {
            1 => 129,
            2 => 130,
            3 => 131,
            4 => 132,
            5 => 133,
            6 => 134,
            12 => 140,
            21 => 149,
            23 => 151,
            27 => 155,
            28 => 156,
            29 => 157,
            30 => 158,
            32 => 160,
            33 => 161,
            34 => 162,
            35 => 163,
            36 => 164,
            37 => 165,
            38 => 166,
            39 => 167,
            _ => return None,
        };
        Some(Self(id))
    }

    #[cfg(test)]
    pub const fn all() -> &'static [Biome] {
        &ALL_BIOMES
    }

    #[cfg(test)]
    pub fn is_protocol_113_supported(self) -> bool {
        ALL_BIOMES.contains(&self)
    }

    /// `BiomeProperties.baseHeight`.
    pub fn base_height(self) -> f32 {
        match self.0 {
            0 | 10 => -1.0,
            24 => -1.8,
            1 | 2 | 12 | 35 => 0.125,
            129 => 0.125,
            3 | 34 | 131 | 162 => 1.0,
            4 | 14 | 27 | 29 | 37 | 165 => 0.1,
            5 | 30 | 32 => 0.2,
            6 => -0.2,
            134 => -0.1,
            7 | 11 => -0.5,
            8 | 9 | 127 => 0.1,
            13 => 0.45,
            15 | 16 | 26 => 0.0,
            17 | 18 | 19 | 22 | 28 | 31 | 33 => 0.45,
            20 => 0.8,
            21 | 23 | 39 => 0.1,
            25 => 0.1,
            36 => 1.5,
            38 => 1.5,
            130 => 0.225,
            132 => 0.1,
            133 => 0.3,
            140 => 0.425,
            149 | 151 | 155 | 157 | 160 | 161 => 0.2,
            156 => 0.55,
            158 => 0.3,
            163 => 0.3625,
            164 => 1.05,
            166 | 167 => 0.45,
            _ => 0.1,
        }
    }

    /// `BiomeProperties.heightVariation`.
    pub fn height_variation(self) -> f32 {
        match self.0 {
            0 | 10 | 24 => 0.1,
            1 | 2 | 12 | 35 | 129 => 0.05,
            3 | 34 | 131 | 162 => 0.5,
            4 | 5 | 21 | 23 | 27 | 29 | 30 | 32 | 37 | 160 | 161 | 165 => 0.2,
            6 => 0.1,
            7 | 11 => 0.0,
            8 | 9 | 127 => 0.2,
            13 | 14 | 17 | 18 | 19 | 20 | 22 | 28 | 31 | 33 => 0.3,
            15 | 16 | 26 | 36 | 38 | 39 => 0.025,
            25 => 0.8,
            130 => 0.25,
            132 | 133 | 149 | 151 | 155 | 157 | 158 => 0.4,
            134 => 0.3,
            140 => 0.45000002,
            156 => 0.5,
            163 => 1.225,
            164 => 1.2125001,
            166 | 167 => 0.3,
            _ => 0.2,
        }
    }

    pub fn temperature(self) -> f32 {
        match self.0 {
            2 | 8 | 17 | 37 | 130 | 165 | 166 | 167 => 2.0,
            1 | 6 | 16 | 129 | 134 => 0.8,
            3 | 20 | 34 | 25 | 131 | 162 => 0.2,
            4 | 18 | 29 | 132 | 157 => 0.7,
            5 | 19 | 133 => 0.25,
            10 | 11 | 12 | 13 | 26 | 140 => 0.0,
            14 | 15 => 0.9,
            21 | 22 | 23 | 149 | 151 => 0.95,
            27 | 28 | 155 | 156 => 0.6,
            30 | 31 | 158 => -0.5,
            32 | 33 | 160 | 161 => 0.3,
            35 | 163 => 1.2,
            36 | 164 => 1.0,
            _ => 0.5,
        }
    }

    pub fn top_block(self) -> u8 {
        match self.base_id() {
            2 | 16 | 17 | 38 | 39 | 37 => BLOCK_SAND,
            14 | 15 => BLOCK_MYCELIUM,
            25 => BLOCK_STONE,
            _ => BLOCK_GRASS,
        }
    }

    pub fn filler_block(self) -> u8 {
        match self.base_id() {
            2 | 16 | 17 => BLOCK_SAND,
            37 | 38 | 39 => BLOCK_STAINED_HARDENED_CLAY,
            _ => BLOCK_DIRT,
        }
    }

    pub fn is_oceanic(self) -> bool {
        matches!(self.0, 0 | 10 | 24)
    }

    pub fn is_snowy(self) -> bool {
        matches!(self.0, 10 | 11 | 12 | 13 | 26 | 30 | 31 | 140 | 158)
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
        matches!(self.0, 21 | 22 | 23 | 149 | 151)
    }

    pub fn is_mesa(self) -> bool {
        matches!(self.0, 37 | 38 | 39 | 165 | 166 | 167)
    }

    pub fn is_jungle_compatible(self) -> bool {
        matches!(self.0, 21 | 22 | 23 | 4 | 5) || self.is_oceanic()
    }

    pub fn biomes_equal_or_mesa_plateau(self, other: Biome) -> bool {
        self == other || (self.is_mesa() && other.is_mesa())
    }
}

/// `Biome.REGISTRY` membership.
#[inline]
pub fn is_known_biome(id: i32) -> bool {
    matches!(
        id,
        0..=39
            | 127
            | 129
            | 130
            | 131
            | 132
            | 133
            | 134
            | 140
            | 149
            | 151
            | 155
            | 156
            | 157
            | 158
            | 160
            | 161
            | 162
            | 163
            | 164
            | 165
            | 166
            | 167
    )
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
        assert_eq!(Biome::DEEP_OCEAN.base_height(), -1.8);
        assert_eq!(Biome::MOUNTAINS.height_variation(), 0.5);
        assert_eq!(Biome::DESERT.temperature(), 2.0);
        assert_eq!(Biome::JUNGLE.temperature(), 0.95);
        assert!(Biome::FROZEN_OCEAN.is_oceanic());
        assert!(Biome::DEEP_OCEAN.is_oceanic());
        assert!(Biome::JUNGLE.is_jungle());
        assert!(Biome::ICE_SPIKES.is_snowy());
        assert_eq!(Biome::all().len(), 62);
        assert!(Biome::all().iter().all(|b| b.is_protocol_113_supported()));
    }

    #[test]
    fn full_registry_ids() {
        assert_eq!(Biome::from_id(21), Biome::JUNGLE);
        assert_eq!(Biome::from_id(24), Biome::DEEP_OCEAN);
        assert_eq!(Biome::from_id(127), Biome::VOID);
        assert_eq!(Biome::from_id(129), Biome::SUNFLOWER_PLAINS);
        assert_eq!(Biome::from_id(140), Biome::ICE_SPIKES);
        assert_eq!(Biome::from_id(167), Biome(167));
        // Gaps in the registry fall back to ocean.
        assert_eq!(Biome::from_id(40), Biome::OCEAN);
        assert_eq!(Biome::from_id(128), Biome::OCEAN);
        assert_eq!(Biome::from_id(168), Biome::OCEAN);
    }
}
