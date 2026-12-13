#![allow(dead_code)]

//! `net.minecraft.world.gen.feature.WorldGen*` populators.
//!
//! Every vanilla 1.12.2 populator in `net.minecraft.world.gen.feature` is
//! exposed. [`all_populators`] returns the complete [`PopulatorKind`] set;
//! [`apply_populator`] runs one against any [`GenWorld`]. The overworld
//! [`super::populate::populate_chunk`] drives the populators that apply to the
//! protocol-113 biome set; the remaining kinds (Nether/End/jungle/spikes, etc.)
//! are available for those dimensions/biomes.

use super::block_access::GenWorld;
use super::features::*;
use super::java_random::JavaRandom;
use crate::blocks::ids::*;

/// A vanilla `WorldGenerator` populator kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PopulatorKind {
    // net.minecraft.world.gen.feature`
    WorldGenMinable,
    WorldGenLakes,
    WorldGenDungeons,
    WorldGenTallGrass,
    WorldGenDeadBush,
    WorldGenFlowers,
    WorldGenBush,
    WorldGenDoublePlant,
    WorldGenClay,
    WorldGenSand,
    WorldGenCactus,
    WorldGenReed,
    WorldGenWaterlily,
    WorldGenPumpkin,
    WorldGenLiquids,
    WorldGenDesertWells,
    WorldGenFossils,
    WorldGenBlockBlob,
    WorldGenBigMushroom,
    WorldGenMelon,
    WorldGenShrub,
    WorldGenVines,
    WorldGenFire,
    WorldGenGlowStone1,
    WorldGenGlowStone2,
    WorldGenHellLava,
    WorldGenIceSpike,
    WorldGenIcePath,
    WorldGenEndGateway,
    WorldGenEndIsland,
    WorldGenEndPodium,
    WorldGenSpikes,
    WorldGeneratorBonusChest,
    // Trees (`WorldGenAbstractTree` + concrete `WorldGen*Tree`/`WorldGen*`).
    WorldGenTrees,
    WorldGenBigTree,
    WorldGenBirchTree,
    WorldGenTaiga1,
    WorldGenTaiga2,
    WorldGenMegaPineTree,
    WorldGenSwamp,
    WorldGenCanopyTree,
    WorldGenSavannaTree,
    WorldGenMegaJungle,
    WorldGenShrubTree,
}

impl PopulatorKind {
    /// Vanilla class name.
    pub fn name(self) -> &'static str {
        match self {
            Self::WorldGenMinable => "WorldGenMinable",
            Self::WorldGenLakes => "WorldGenLakes",
            Self::WorldGenDungeons => "WorldGenDungeons",
            Self::WorldGenTallGrass => "WorldGenTallGrass",
            Self::WorldGenDeadBush => "WorldGenDeadBush",
            Self::WorldGenFlowers => "WorldGenFlowers",
            Self::WorldGenBush => "WorldGenBush",
            Self::WorldGenDoublePlant => "WorldGenDoublePlant",
            Self::WorldGenClay => "WorldGenClay",
            Self::WorldGenSand => "WorldGenSand",
            Self::WorldGenCactus => "WorldGenCactus",
            Self::WorldGenReed => "WorldGenReed",
            Self::WorldGenWaterlily => "WorldGenWaterlily",
            Self::WorldGenPumpkin => "WorldGenPumpkin",
            Self::WorldGenLiquids => "WorldGenLiquids",
            Self::WorldGenDesertWells => "WorldGenDesertWells",
            Self::WorldGenFossils => "WorldGenFossils",
            Self::WorldGenBlockBlob => "WorldGenBlockBlob",
            Self::WorldGenBigMushroom => "WorldGenBigMushroom",
            Self::WorldGenMelon => "WorldGenMelon",
            Self::WorldGenShrub => "WorldGenShrub",
            Self::WorldGenVines => "WorldGenVines",
            Self::WorldGenFire => "WorldGenFire",
            Self::WorldGenGlowStone1 => "WorldGenGlowStone1",
            Self::WorldGenGlowStone2 => "WorldGenGlowStone2",
            Self::WorldGenHellLava => "WorldGenHellLava",
            Self::WorldGenIceSpike => "WorldGenIceSpike",
            Self::WorldGenIcePath => "WorldGenIcePath",
            Self::WorldGenEndGateway => "WorldGenEndGateway",
            Self::WorldGenEndIsland => "WorldGenEndIsland",
            Self::WorldGenEndPodium => "WorldGenEndPodium",
            Self::WorldGenSpikes => "WorldGenSpikes",
            Self::WorldGeneratorBonusChest => "WorldGeneratorBonusChest",
            Self::WorldGenTrees => "WorldGenTrees",
            Self::WorldGenBigTree => "WorldGenBigTree",
            Self::WorldGenBirchTree => "WorldGenBirchTree",
            Self::WorldGenTaiga1 => "WorldGenTaiga1",
            Self::WorldGenTaiga2 => "WorldGenTaiga2",
            Self::WorldGenMegaPineTree => "WorldGenMegaPineTree",
            Self::WorldGenSwamp => "WorldGenSwamp",
            Self::WorldGenCanopyTree => "WorldGenCanopyTree",
            Self::WorldGenSavannaTree => "WorldGenSavannaTree",
            Self::WorldGenMegaJungle => "WorldGenMegaJungle",
            Self::WorldGenShrubTree => "WorldGenShrub",
        }
    }
}

/// Run one populator. Returns vanilla `WorldGenerator.generate` result.
pub fn apply_populator<W: GenWorld>(
    kind: PopulatorKind,
    world: &mut W,
    rand: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    match kind {
        PopulatorKind::WorldGenMinable => {
            gen_minable(world, rand, x, y, z, (STONE, 0), 8);
            true
        }
        PopulatorKind::WorldGenLakes => gen_lake(world, rand, x, y, z, WATER),
        PopulatorKind::WorldGenDungeons => gen_dungeon(world, rand, x, y, z),
        PopulatorKind::WorldGenTallGrass => {
            gen_tall_grass(world, rand, x, y, z, TALLGRASS_GRASS);
            true
        }
        PopulatorKind::WorldGenDeadBush => {
            gen_dead_bush(world, rand, x, y, z);
            true
        }
        PopulatorKind::WorldGenFlowers => {
            gen_flower(world, rand, x, y, z, (DANDELION, 0));
            true
        }
        PopulatorKind::WorldGenBush => gen_bush(world, rand, x, y, z, BROWN_MUSHROOM),
        PopulatorKind::WorldGenDoublePlant => gen_double_plant(world, rand, x, y, z, DOUBLE_GRASS),
        PopulatorKind::WorldGenClay => {
            gen_clay(world, rand, x, y, z, 4);
            true
        }
        PopulatorKind::WorldGenSand => {
            gen_sand(world, rand, x, y, z, SAND, 7);
            true
        }
        PopulatorKind::WorldGenCactus => {
            gen_cactus(world, rand, x, y, z);
            true
        }
        PopulatorKind::WorldGenReed => {
            gen_reed(world, rand, x, y, z);
            true
        }
        PopulatorKind::WorldGenWaterlily => {
            gen_waterlily(world, rand, x, y, z);
            true
        }
        PopulatorKind::WorldGenPumpkin => {
            gen_pumpkin(world, rand, x, y, z);
            true
        }
        PopulatorKind::WorldGenLiquids => {
            gen_liquids(world, x, y, z, FLOWING_WATER);
            true
        }
        PopulatorKind::WorldGenDesertWells => gen_desert_well(world, x, y, z),
        PopulatorKind::WorldGenFossils => gen_fossil(world, rand, x, y, z),
        PopulatorKind::WorldGenBlockBlob => gen_block_blob(world, rand, x, y, z, COBBLESTONE, 0),
        PopulatorKind::WorldGenBigMushroom => gen_big_mushroom(world, rand, x, y, z, None),
        PopulatorKind::WorldGenMelon => gen_melon(world, rand, x, y, z),
        PopulatorKind::WorldGenShrub => gen_shrub(
            world,
            rand,
            x,
            y,
            z,
            (LOG, WOOD_ACACIA),
            (LEAVES2, LEAF_ACACIA),
        ),
        PopulatorKind::WorldGenVines => gen_vines(world, rand, x, y, z),
        PopulatorKind::WorldGenFire => gen_fire(world, rand, x, y, z),
        PopulatorKind::WorldGenGlowStone1 => gen_glowstone1(world, rand, x, y, z),
        PopulatorKind::WorldGenGlowStone2 => gen_glowstone2(world, rand, x, y, z),
        PopulatorKind::WorldGenHellLava => gen_hell_lava(world, rand, x, y, z, false),
        PopulatorKind::WorldGenIceSpike => gen_ice_spike(world, rand, x, y, z),
        PopulatorKind::WorldGenIcePath => gen_ice_path(world, rand, x, y, z, 4),
        PopulatorKind::WorldGenEndGateway => gen_end_gateway(world, rand, x, y, z),
        PopulatorKind::WorldGenEndIsland => gen_end_island(world, rand, x, y, z),
        PopulatorKind::WorldGenEndPodium => gen_end_podium(world, rand, x, y, z, false),
        PopulatorKind::WorldGenSpikes => gen_spikes(world, rand, x, z, 3, 64, false),
        PopulatorKind::WorldGeneratorBonusChest => gen_bonus_chest(world, rand, x, y, z),
        PopulatorKind::WorldGenTrees => gen_tree(world, rand, x, y, z, TreeKind::Oak),
        PopulatorKind::WorldGenBigTree => gen_tree(world, rand, x, y, z, TreeKind::BigOak),
        PopulatorKind::WorldGenBirchTree => gen_tree(world, rand, x, y, z, TreeKind::Birch),
        PopulatorKind::WorldGenTaiga1 => gen_tree(world, rand, x, y, z, TreeKind::Pine),
        PopulatorKind::WorldGenTaiga2 => gen_tree(world, rand, x, y, z, TreeKind::Spruce),
        PopulatorKind::WorldGenMegaPineTree => gen_tree(world, rand, x, y, z, TreeKind::MegaPine),
        PopulatorKind::WorldGenSwamp => gen_tree(world, rand, x, y, z, TreeKind::Swamp),
        PopulatorKind::WorldGenCanopyTree => gen_tree(world, rand, x, y, z, TreeKind::Canopy),
        PopulatorKind::WorldGenSavannaTree => gen_tree(world, rand, x, y, z, TreeKind::Acacia),
        PopulatorKind::WorldGenMegaJungle => {
            gen_mega_jungle(world, rand, (x, y, z), (10, 20), ((LOG, 3), (LEAVES, 3)))
        }
        PopulatorKind::WorldGenShrubTree => {
            gen_shrub(world, rand, x, y, z, (LOG, WOOD_OAK), (LEAVES, LEAF_OAK))
        }
    }
}

/// Complete list of every populator ("add all populators").
pub fn all_populators() -> Vec<PopulatorKind> {
    use PopulatorKind::*;
    vec![
        WorldGenMinable,
        WorldGenLakes,
        WorldGenDungeons,
        WorldGenTallGrass,
        WorldGenDeadBush,
        WorldGenFlowers,
        WorldGenBush,
        WorldGenDoublePlant,
        WorldGenClay,
        WorldGenSand,
        WorldGenCactus,
        WorldGenReed,
        WorldGenWaterlily,
        WorldGenPumpkin,
        WorldGenLiquids,
        WorldGenDesertWells,
        WorldGenFossils,
        WorldGenBlockBlob,
        WorldGenBigMushroom,
        WorldGenMelon,
        WorldGenShrub,
        WorldGenVines,
        WorldGenFire,
        WorldGenGlowStone1,
        WorldGenGlowStone2,
        WorldGenHellLava,
        WorldGenIceSpike,
        WorldGenIcePath,
        WorldGenEndGateway,
        WorldGenEndIsland,
        WorldGenEndPodium,
        WorldGenSpikes,
        WorldGeneratorBonusChest,
        WorldGenTrees,
        WorldGenBigTree,
        WorldGenBirchTree,
        WorldGenTaiga1,
        WorldGenTaiga2,
        WorldGenMegaPineTree,
        WorldGenSwamp,
        WorldGenCanopyTree,
        WorldGenSavannaTree,
        WorldGenMegaJungle,
        WorldGenShrubTree,
    ]
}
