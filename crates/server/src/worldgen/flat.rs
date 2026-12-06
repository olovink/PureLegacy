//! Port of `net.minecraft.world.gen.ChunkGeneratorFlat`,
//! `FlatGeneratorInfo`, and `FlatLayerInfo` (Minecraft 1.12.2).
//!
//! Flat worlds have no noise; a 256-entry block cache filled from ordered
//! [`FlatLayerInfo`] layers is stamped into every column. Structure
//! generators (`village`/`stronghold`/… features keys) are parsed but not
//! applied; structure generation (`structure.*`) is not yet ported.
//!
//! Block identifiers accept numeric Bedrock ids (`1`, `3:0`), `minecraft:`
//! resource names, or short names (`bedrock`, `dirt`, `grass`, `stone`…).

// Reference port kept for parity with vanilla; not every path is wired into
// the active world generator yet.
#![allow(dead_code)]

use super::biome::Biome;
use super::block_access::GenWorld;
use super::features::{gen_dungeon, gen_lake};
use super::generator::GeneratedChunk;
use super::java_random::JavaRandom;
use super::populate::decorate_biome;
use super::primer::{ChunkPrimer, CHUNK_AREA, CHUNK_SIZE, JAVA_HEIGHT};
use crate::blocks::ids::*;

/// `net.minecraft.world.gen.FlatLayerInfo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlatLayerInfo {
    /// Flat-format version (`0..3`).
    pub version: i32,
    /// `(block id, metadata)`.
    pub layer_material: (u8, u8),
    /// Number of Y layers in this entry.
    pub layer_count: i32,
    /// Minimum Y, assigned by `FlatGeneratorInfo::update_layers`.
    pub layer_min_y: i32,
}

impl FlatLayerInfo {
    pub fn new(version: i32, height: i32, layer_material: (u8, u8)) -> Self {
        Self {
            version,
            layer_material,
            layer_count: height.max(0),
            layer_min_y: 0,
        }
    }

    /// `new FlatLayerInfo(count, block)`.
    pub fn of(count: i32, block: u8) -> Self {
        Self::new(3, count, (block, 0))
    }

    pub fn layer_count(&self) -> i32 {
        self.layer_count
    }

    pub fn layer_material(&self) -> (u8, u8) {
        self.layer_material
    }

    pub fn min_y(&self) -> i32 {
        self.layer_min_y
    }

    pub fn set_min_y(&mut self, min_y: i32) {
        self.layer_min_y = min_y;
    }

    /// `FlatLayerInfo.toString()`.
    pub fn to_flat_string(&self) -> String {
        let (block, meta) = self.layer_material;
        let mut s = if self.version >= 3 {
            block_name(block)
        } else {
            block.to_string()
        };
        if self.layer_count > 1 {
            s = if self.version >= 3 {
                format!("{}*{}", self.layer_count, s)
            } else {
                format!("{}x{}", self.layer_count, s)
            };
        }
        if meta > 0 {
            s = format!("{}:{}", s, meta);
        }
        s
    }
}

/// `net.minecraft.world.gen.FlatGeneratorInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FlatGeneratorInfo {
    pub flat_layers: Vec<FlatLayerInfo>,
    /// `worldFeatures`; deterministic ordering (reference uses `HashMap`).
    pub world_features:
        std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>,
    pub biome_to_use: i32,
}

impl FlatGeneratorInfo {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn biome(&self) -> i32 {
        self.biome_to_use
    }

    pub fn set_biome(&mut self, biome: i32) {
        self.biome_to_use = biome;
    }

    /// `FlatGeneratorInfo.updateLayers()`.
    pub fn update_layers(&mut self) {
        let mut i = 0;
        for layer in &mut self.flat_layers {
            layer.layer_min_y = i;
            i += layer.layer_count;
        }
    }

    /// `FlatGeneratorInfo.getDefaultFlatGenerator()`.
    pub fn default_flat_generator() -> Self {
        let mut info = Self::new();
        info.set_biome(Biome::PLAINS.id() as i32);
        info.flat_layers.push(FlatLayerInfo::of(1, BEDROCK));
        info.flat_layers.push(FlatLayerInfo::of(2, DIRT));
        info.flat_layers.push(FlatLayerInfo::of(1, GRASS));
        info.update_layers();
        info.world_features
            .insert("village".to_string(), std::collections::BTreeMap::new());
        info
    }

    /// `FlatGeneratorInfo.createFlatGeneratorFromString(flatGeneratorSettings)`.
    pub fn create_flat_generator_from_string(flat_generator_settings: Option<&str>) -> Self {
        let Some(settings) = flat_generator_settings else {
            return Self::default_flat_generator();
        };

        let parts: Vec<&str> = settings.split(';').collect(); // reference `split(";", -1)`
        let version = if parts.len() == 1 {
            0
        } else {
            parse_int(parts[0], 0)
        };

        if !(0..=3).contains(&version) {
            return Self::default_flat_generator();
        }

        let mut info = Self::new();
        let mut idx = if parts.len() == 1 { 0 } else { 1 };
        let layer_str = parts.get(idx).copied().unwrap_or("");
        idx += 1;

        let Some(layers) = layers_from_string(version, layer_str) else {
            return Self::default_flat_generator();
        };
        if layers.is_empty() {
            return Self::default_flat_generator();
        }

        info.flat_layers.extend(layers);
        info.update_layers();

        let mut biome = Biome::PLAINS.id() as i32;
        if version > 0 && parts.len() > idx {
            biome = parse_int(parts[idx], biome);
            idx += 1;
        }
        info.set_biome(biome);

        if version > 0 && parts.len() > idx {
            let features_str = parts[idx].to_lowercase();
            for s in features_str.split(',') {
                // reference `split("\\(", 2)`
                let (key, rest) = match s.split_once('(') {
                    Some((k, r)) => (k, Some(r)),
                    None => (s, None),
                };
                if key.is_empty() {
                    continue;
                }
                let mut map = std::collections::BTreeMap::new();
                if let Some(rest) = rest {
                    if rest.ends_with(')') && rest.len() > 1 {
                        let inner = &rest[..rest.len() - 1];
                        for kv in inner.split(' ') {
                            if let Some((k, v)) = kv.split_once('=') {
                                map.insert(k.to_string(), v.to_string());
                            }
                        }
                    }
                }
                info.world_features.insert(key.to_string(), map);
            }
        } else {
            info.world_features
                .insert("village".to_string(), std::collections::BTreeMap::new());
        }

        info
    }

    /// `FlatGeneratorInfo.toString()`.
    pub fn to_flat_string(&self) -> String {
        let mut s = String::new();
        s.push('3');
        s.push(';');
        for (i, layer) in self.flat_layers.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            s.push_str(&layer.to_flat_string());
        }
        s.push(';');
        s.push_str(&self.biome_to_use.to_string());
        s.push(';');
        let mut k = 0;
        for (key, map) in &self.world_features {
            if k > 0 {
                s.push(',');
            }
            k += 1;
            s.push_str(&key.to_lowercase());
            if !map.is_empty() {
                s.push('(');
                let mut j = 0;
                for (mk, mv) in map {
                    if j > 0 {
                        s.push(' ');
                    }
                    j += 1;
                    s.push_str(mk);
                    s.push('=');
                    s.push_str(mv);
                }
                s.push(')');
            }
        }
        s
    }
}

/// `net.minecraft.world.gen.ChunkGeneratorFlat`.
pub struct ChunkGeneratorFlat {
    /// `cachedBlockIDs[256]`.
    cached_blocks: [(u8, u8); 256],
    flat_world_gen_info: FlatGeneratorInfo,
    has_decoration: bool,
    has_dungeons: bool,
    water_lake: bool,
    lava_lake: bool,
    /// `worldIn.setSeaLevel(j)`.
    pub sea_level: i32,
    seed: i64,
    map_features_enabled: bool,
}

impl ChunkGeneratorFlat {
    /// `ChunkGeneratorFlat(world, seed, generateStructures, flatGeneratorSettings)`.
    pub fn new(
        seed: i64,
        generate_structures: bool,
        flat_generator_settings: Option<&str>,
    ) -> Self {
        let flat_world_gen_info =
            FlatGeneratorInfo::create_flat_generator_from_string(flat_generator_settings);

        let water_lake = flat_world_gen_info.world_features.contains_key("lake");
        let lava_lake = flat_world_gen_info.world_features.contains_key("lava_lake");
        let has_dungeons = flat_world_gen_info.world_features.contains_key("dungeon");
        // `mapFeaturesEnabled`-gated structure keys are parsed; structures are
        // not yet generated. Keep `generateStructures` for API parity.
        let _ = generate_structures;

        let mut cached_blocks = [(AIR, 0u8); 256];
        let mut j = 0i32;
        let mut k = 0i32;
        let mut flag = true;

        for layer in &flat_world_gen_info.flat_layers {
            let mut i = layer.layer_min_y;
            while i < layer.layer_min_y + layer.layer_count {
                if i >= 0 && (i as usize) < cached_blocks.len() {
                    let (block, meta) = layer.layer_material;
                    if block != AIR {
                        flag = false;
                        cached_blocks[i as usize] = (block, meta & METADATA_MASK);
                    }
                }
                i += 1;
            }
            if layer.layer_material.0 == AIR {
                k += layer.layer_count;
            } else {
                j += layer.layer_count + k;
                k = 0;
            }
        }

        // `hasDecoration = flag && biome != VOID ? false : containsKey("decoration")`
        // (no `Biomes.VOID` in protocol-113; `flag` alone gates).
        let has_decoration = !flag
            && flat_world_gen_info
                .world_features
                .contains_key("decoration");

        Self {
            cached_blocks,
            flat_world_gen_info,
            has_decoration,
            has_dungeons,
            water_lake,
            lava_lake,
            sea_level: j,
            seed,
            map_features_enabled: generate_structures,
        }
    }

    pub fn flat_world_gen_info(&self) -> &FlatGeneratorInfo {
        &self.flat_world_gen_info
    }

    /// `ChunkGeneratorFlat.provideChunk`.
    pub fn generate_chunk(&self, _chunk_x: i32, _chunk_z: i32) -> GeneratedChunk {
        let mut primer = ChunkPrimer::new();

        for (y, state) in self.cached_blocks.iter().enumerate() {
            if *state != (AIR, 0) {
                for j in 0..CHUNK_SIZE {
                    for k in 0..CHUNK_SIZE {
                        primer.set_state(j, y as i32, k, state.0, state.1);
                    }
                }
            }
        }
        // structureGenerators run here in reference; not yet ported.

        let biome = Biome::from_raw_id(self.flat_world_gen_info.biome_to_use);
        let biome_id = biome.id();

        let mut blocks = vec![(0u8, 0u8); CHUNK_AREA * JAVA_HEIGHT as usize];
        let mut heights = [0i32; 256];
        let mut biome_ids = vec![0u8; 256];
        let max_out = crate::world::WORLD_HEIGHT as usize;

        for lz in 0..16usize {
            for lx in 0..16usize {
                let index = lz * 16 + lx;
                biome_ids[index] = biome_id;
                let base_idx = index * max_out;
                let mut height = 0i32;
                for y in 0..max_out {
                    let state = primer.get_state(lx as i32, y as i32, lz as i32);
                    if state.0 != AIR && state.0 != WATER {
                        height = y as i32 + 1;
                    }
                    blocks[base_idx + y] = state;
                }
                heights[index] = height;
            }
        }

        GeneratedChunk {
            blocks,
            biomes: biome_ids,
            heights: heights.to_vec(),
        }
    }

    /// `ChunkGeneratorFlat.populate`.
    pub fn populate(&mut self, world: &mut impl GenWorld, chunk_x: i32, chunk_z: i32) {
        let i = chunk_x * 16;
        let j = chunk_z * 16;
        let biome = world.biome(i + 16, j + 16);
        let flag = if self.map_features_enabled && self.has_decoration {
            super::structures::generate_village(world, self.seed, chunk_x, chunk_z)
        } else {
            false
        };

        let mut rand = JavaRandom::new(self.seed);
        let k = rand
            .next_long()
            .wrapping_div(2)
            .wrapping_mul(2)
            .wrapping_add(1);
        let l = rand
            .next_long()
            .wrapping_div(2)
            .wrapping_mul(2)
            .wrapping_add(1);
        rand.set_seed(
            (chunk_x as i64)
                .wrapping_mul(k)
                .wrapping_add(chunk_z as i64)
                .wrapping_mul(l)
                ^ self.seed,
        );

        if self.water_lake && !flag && rand.next_int_bounded(4) == 0 {
            let dx = rand.next_int_bounded(16) + 8;
            let dy = rand.next_int_bounded(256);
            let dz = rand.next_int_bounded(16) + 8;
            gen_lake(world, &mut rand, i + dx, dy, j + dz, WATER);
        }

        if self.lava_lake && !flag && rand.next_int_bounded(8) == 0 {
            let dx = rand.next_int_bounded(16) + 8;
            let inner = rand.next_int_bounded(248);
            let dy = rand.next_int_bounded(inner + 8);
            let dz = rand.next_int_bounded(16) + 8;
            if dy < world.sea_level() || rand.next_int_bounded(10) == 0 {
                gen_lake(world, &mut rand, i + dx, dy, j + dz, LAVA);
            }
        }

        if self.has_dungeons {
            for _ in 0..8 {
                let dx = rand.next_int_bounded(16) + 8;
                let dy = rand.next_int_bounded(256);
                let dz = rand.next_int_bounded(16) + 8;
                gen_dungeon(world, &mut rand, i + dx, dy, j + dz);
            }
        }

        if self.has_decoration {
            decorate_biome(
                world,
                &mut rand,
                biome,
                i,
                j,
                &super::settings::ChunkGeneratorSettings::default(),
            );
        }
    }
}

fn parse_int(s: &str, default: i32) -> i32 {
    s.trim().parse::<i32>().unwrap_or(default)
}

fn layers_from_string(version: i32, s: &str) -> Option<Vec<FlatLayerInfo>> {
    if s.is_empty() {
        return None;
    }
    let mut list = Vec::new();
    let mut i = 0i32;
    for entry in s.split(',') {
        let layer = layer_from_string(version, entry, i)?;
        i += layer.layer_count;
        list.push(layer);
    }
    Some(list)
}

fn layer_from_string(version: i32, s: &str, accumulated: i32) -> Option<FlatLayerInfo> {
    // reference: version >= 3 split on "*", else split on "x".
    let split_char = if version >= 3 { '*' } else { 'x' };
    let parts: Vec<&str> = s.splitn(2, split_char).collect();
    let mut count = 1i32;
    if parts.len() == 2 {
        count = parts[0].trim().parse::<i32>().ok()?;
        if accumulated + count >= 256 {
            count = 256 - accumulated;
        }
        if count < 0 {
            count = 0;
        }
    }
    let block_part = parts[parts.len() - 1];

    let (block, mut meta);
    if version < 3 {
        let bp: Vec<&str> = block_part.splitn(2, ':').collect();
        let id = bp[0].trim().parse::<u32>().ok()? as u8;
        meta = if bp.len() > 1 {
            bp[1].trim().parse::<i32>().ok()?
        } else {
            0
        };
        block = id;
    } else {
        // version 3: `name[:meta]`, `namespace:name[:meta]`, `name`.
        let bp: Vec<&str> = block_part.splitn(3, ':').collect();
        let (name, name_meta_idx) = if bp.len() > 1 && !is_namespace(bp[0]) {
            (bp[0].to_string(), 1usize)
        } else if bp.len() >= 2 {
            (format!("{}:{}", bp[0], bp[1]), 2usize)
        } else {
            (bp[0].to_string(), 1usize)
        };
        let Some(id) = block_from_name(&name) else {
            return None;
        };
        meta = if bp.len() > name_meta_idx {
            bp[name_meta_idx].trim().parse::<i32>().ok()?
        } else {
            0
        };
        block = id;
    }

    if block == AIR {
        meta = 0;
    }
    if !(0..=15).contains(&meta) {
        meta = 0;
    }

    let mut layer = FlatLayerInfo::new(version, count, (block, meta as u8));
    layer.layer_min_y = accumulated;
    Some(layer)
}

fn is_namespace(s: &str) -> bool {
    !s.is_empty() && !s.contains(' ') && !s.starts_with(|c: char| c.is_ascii_digit())
}

/// `Block.getBlockFromName` (protocol-113 subset).
fn block_from_name(name: &str) -> Option<u8> {
    // numeric id string
    if let Ok(id) = name.trim().parse::<u32>() {
        return Some(id as u8);
    }
    let raw = name.to_lowercase();
    let short = raw
        .strip_prefix("minecraft:")
        .unwrap_or(raw.as_str())
        .to_string();
    Some(match short.as_str() {
        "air" | "cave_air" | "void_air" => AIR,
        "stone" => STONE,
        "grass" | "grass_block" => GRASS,
        "dirt" => DIRT,
        "cobblestone" => COBBLESTONE,
        "planks" | "wooden_planks" | "oak_planks" => PLANKS,
        "bedrock" => BEDROCK,
        "flowing_water" => FLOWING_WATER,
        "water" => WATER,
        "flowing_lava" => FLOWING_LAVA,
        "lava" => LAVA,
        "sand" => SAND,
        "gravel" => GRAVEL,
        "gold_ore" => GOLD_ORE,
        "iron_ore" => IRON_ORE,
        "coal_ore" => COAL_ORE,
        "log" | "oak_log" => LOG,
        "leaves" | "oak_leaves" => LEAVES,
        "glass" => GLASS,
        "lapis_ore" => LAPIS_ORE,
        "lapis_block" => LAPIS_BLOCK,
        "sandstone" => SANDSTONE,
        "wool" => WOOL,
        "gold_block" => GOLD_BLOCK,
        "iron_block" => IRON_BLOCK,
        "brick_block" | "bricks" => BRICK_BLOCK,
        "tnt" => TNT,
        "bookshelf" => BOOKSHELF,
        "mossy_cobblestone" => MOSSY_COBBLESTONE,
        "obsidian" => OBSIDIAN,
        "mob_spawner" => MOB_SPAWNER,
        "chest" => CHEST,
        "diamond_ore" => DIAMOND_ORE,
        "diamond_block" => DIAMOND_BLOCK,
        "crafting_table" | "workbench" => CRAFTING_TABLE,
        "furnace" => FURNACE,
        "ice" => ICE,
        "snow" => SNOW,
        "snow_layer" => SNOW_LAYER,
        "cactus" => CACTUS,
        "clay" => CLAY,
        "jukebox" => JUKEBOX,
        "pumpkin" => PUMPKIN,
        "netherrack" => NETHERRACK,
        "soul_sand" => SOUL_SAND,
        "glowstone" => GLOWSTONE,
        "portal" | "nether_portal" => PORTAL,
        "lit_pumpkin" | "jack_o_lantern" => LIT_PUMPKIN,
        "stained_glass" => STAINED_GLASS,
        "mycelium" => MYCELIUM,
        "waterlily" | "lily_pad" => WATERLILY,
        "hardened_clay" => HARDENED_CLAY,
        "stained_hardened_clay" | "stained_clay" => STAINED_HARDENED_CLAY,
        "end_stone" => END_STONE,
        "end_portal" => END_PORTAL,
        "end_portal_frame" => END_PORTAL_FRAME,
        "emerald_ore" => EMERALD_ORE,
        "emerald_block" => EMERALD_BLOCK,
        "beacon" => BEACON,
        "quartz_ore" => QUARTZ_ORE,
        "quartz_block" => QUARTZ_BLOCK,
        "prismarine" => PRISMARINE,
        "sea_lantern" => SEA_LANTERN,
        "hay_block" | "hay_bale" => HAY_BLOCK,
        "redstone_block" => REDSTONE_BLOCK,
        "packed_ice" => PACKED_ICE,
        "grass_path" => GRASS_PATH,
        "purpur_block" => PURPUR_BLOCK,
        "end_bricks" | "end_stone_bricks" => END_BRICKS,
        "red_nether_brick" => RED_NETHER_BRICK,
        "magma" => MAGMA,
        "nether_wart_block" => NETHER_WART_BLOCK,
        _ => return None,
    })
}

fn block_name(id: u8) -> String {
    match id {
        AIR => "minecraft:air".to_string(),
        STONE => "minecraft:stone".to_string(),
        GRASS => "minecraft:grass".to_string(),
        DIRT => "minecraft:dirt".to_string(),
        COBBLESTONE => "minecraft:cobblestone".to_string(),
        BEDROCK => "minecraft:bedrock".to_string(),
        WATER => "minecraft:water".to_string(),
        LAVA => "minecraft:lava".to_string(),
        SAND => "minecraft:sand".to_string(),
        GRAVEL => "minecraft:gravel".to_string(),
        GOLD_ORE => "minecraft:gold_ore".to_string(),
        IRON_ORE => "minecraft:iron_ore".to_string(),
        COAL_ORE => "minecraft:coal_ore".to_string(),
        LOG => "minecraft:log".to_string(),
        LEAVES => "minecraft:leaves".to_string(),
        GLASS => "minecraft:glass".to_string(),
        SANDSTONE => "minecraft:sandstone".to_string(),
        WOOL => "minecraft:wool".to_string(),
        GOLD_BLOCK => "minecraft:gold_block".to_string(),
        IRON_BLOCK => "minecraft:iron_block".to_string(),
        OBSIDIAN => "minecraft:obsidian".to_string(),
        DIAMOND_ORE => "minecraft:diamond_ore".to_string(),
        DIAMOND_BLOCK => "minecraft:diamond_block".to_string(),
        ICE => "minecraft:ice".to_string(),
        SNOW => "minecraft:snow".to_string(),
        CLAY => "minecraft:clay".to_string(),
        NETHERRACK => "minecraft:netherrack".to_string(),
        SOUL_SAND => "minecraft:soul_sand".to_string(),
        GLOWSTONE => "minecraft:glowstone".to_string(),
        MYCELIUM => "minecraft:mycelium".to_string(),
        END_STONE => "minecraft:end_stone".to_string(),
        HARDENED_CLAY => "minecraft:hardened_clay".to_string(),
        _ => crate::blocks::block_info(id).name.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_flat_is_bedrock_dirt_grass_plains() {
        let info = FlatGeneratorInfo::default_flat_generator();
        assert_eq!(info.biome(), Biome::PLAINS.id() as i32);
        assert_eq!(info.flat_layers.len(), 3);
        assert_eq!(info.flat_layers[0].layer_material.0, BEDROCK);
        assert_eq!(info.flat_layers[0].min_y(), 0);
        assert_eq!(info.flat_layers[1].min_y(), 1);
        assert_eq!(info.flat_layers[1].layer_count(), 2);
        assert_eq!(info.flat_layers[2].min_y(), 3);
        assert_eq!(info.flat_layers[2].layer_material.0, GRASS);
        assert!(info.world_features.contains_key("village"));
    }

    #[test]
    fn null_settings_yields_default() {
        assert_eq!(
            FlatGeneratorInfo::create_flat_generator_from_string(None),
            FlatGeneratorInfo::default_flat_generator()
        );
    }

    #[test]
    fn parses_version3_customized_preset() {
        // version3 format is `count*block` (count first).
        let s = "3;7,2*3,2;1;decoration,lake";
        let info = FlatGeneratorInfo::create_flat_generator_from_string(Some(s));
        assert_eq!(info.flat_layers.len(), 3);
        assert_eq!(info.flat_layers[0].layer_material.0, BEDROCK); // id 7
        assert_eq!(info.flat_layers[1].layer_count(), 2);
        assert_eq!(info.flat_layers[1].layer_material.0, DIRT); // id 3
        assert_eq!(info.flat_layers[2].layer_material.0, GRASS); // id 2
        assert_eq!(info.biome(), 1);
        assert!(info.world_features.contains_key("decoration"));
        assert!(info.world_features.contains_key("lake"));
    }

    #[test]
    fn parses_named_blocks_and_features_map() {
        let s =
            "3;minecraft:bedrock,5*minecraft:stone,minecraft:grass;4;village(size=2),stronghold";
        let info = FlatGeneratorInfo::create_flat_generator_from_string(Some(s));
        assert_eq!(info.flat_layers[0].layer_material.0, BEDROCK);
        assert_eq!(info.flat_layers[1].layer_material.0, STONE);
        assert_eq!(info.flat_layers[1].layer_count(), 5);
        assert_eq!(info.flat_layers[2].layer_material.0, GRASS);
        assert_eq!(info.biome(), 4);
        let v = info.world_features.get("village").unwrap();
        assert_eq!(v.get("size").map(String::as_str), Some("2"));
        assert!(info.world_features.contains_key("stronghold"));
    }

    #[test]
    fn invalid_layers_falls_back_to_default() {
        let info = FlatGeneratorInfo::create_flat_generator_from_string(Some("3;not_a_block;1"));
        assert_eq!(info, FlatGeneratorInfo::default_flat_generator());
    }

    #[test]
    fn bad_version_falls_back_to_default() {
        let info = FlatGeneratorInfo::create_flat_generator_from_string(Some("9;1;1"));
        assert_eq!(info, FlatGeneratorInfo::default_flat_generator());
    }

    #[test]
    fn flat_string_round_trip() {
        let s = "3;minecraft:bedrock,2*minecraft:dirt,minecraft:grass;1;decoration";
        let info = FlatGeneratorInfo::create_flat_generator_from_string(Some(s));
        let printed = info.to_flat_string();
        let reparsed = FlatGeneratorInfo::create_flat_generator_from_string(Some(&printed));
        assert_eq!(reparsed.flat_layers, info.flat_layers);
        assert_eq!(reparsed.biome(), info.biome());
    }

    #[test]
    fn flat_chunk_is_stamped_and_sea_level_set() {
        let gen = ChunkGeneratorFlat::new(0, false, None);
        // default preset: bedrock(1)+dirt(2)+grass(1); `j` -> seaLevel 4
        assert_eq!(gen.sea_level, 4);
        let chunk = gen.generate_chunk(0, 0);
        let col = chunk.column(0, 0);
        assert_eq!(col[0].0, BEDROCK);
        assert_eq!(col[1].0, DIRT);
        assert_eq!(col[3].0, GRASS);
        assert_eq!(col[4].0, AIR);
        assert_eq!(chunk.heights[0], 4);
        assert_eq!(chunk.biome_at(0, 0), Biome::PLAINS);
        // every column identical
        assert_eq!(chunk.column(5, 7), chunk.column(0, 0));
    }

    #[test]
    fn customized_flat_chunk_height() {
        let gen = ChunkGeneratorFlat::new(0, false, Some("3;1*7,3*3,2;1;;"));
        let chunk = gen.generate_chunk(3, -2);
        let col = chunk.column(0, 0);
        assert_eq!(col[0].0, BEDROCK);
        assert_eq!(col[1].0, DIRT);
        assert_eq!(col[2].0, DIRT);
        assert_eq!(col[3].0, DIRT);
        assert_eq!(col[4].0, GRASS);
        assert_eq!(col[5].0, AIR);
        assert_eq!(chunk.heights[0], 5);
    }
}
