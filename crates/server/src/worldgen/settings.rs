//! Port of `net.minecraft.world.gen.ChunkGeneratorSettings` (Minecraft 1.12.2).
//!
//! A [`ChunkGeneratorSettingsFactory`] starts at vanilla defaults and can be
//! adjusted field-by-field or from a JSON string (the `generatorOptions` /
//! custom-world string), then [`ChunkGeneratorSettingsFactory::build`] produces
//! an immutable [`ChunkGeneratorSettings`]. Unknown JSON keys are ignored;
//! invalid JSON falls back to defaults, matching the reference `Serializer`.
//!
//! `use_*` structure toggles are carried through for parity and gate the
//! deterministic structure stage in `populate`. `mapFeaturesEnabled` gates
//! structure placement at the call site.

/// Vanilla `Biomes.HELL` id, used by the reference `fixedBiome` remap.
#[allow(dead_code)]
const BIOME_HELL_ID: i32 = 8;
/// Vanilla upper bound checked by the reference `fixedBiome` remap.
#[allow(dead_code)]
const FIXED_BIOME_MAX_EXCLUSIVE: i32 = 38;

/// `net.minecraft.world.gen.ChunkGeneratorSettings.Factory`: mutable vanilla
/// defaults + JSON parsing, producing [`ChunkGeneratorSettings`].
#[derive(Clone, Debug, PartialEq)]
pub struct ChunkGeneratorSettingsFactory {
    pub coordinate_scale: f32,
    pub height_scale: f32,
    pub upper_limit_scale: f32,
    pub lower_limit_scale: f32,
    pub depth_noise_scale_x: f32,
    pub depth_noise_scale_z: f32,
    /// Carried for parity; vanilla 1.12.2 parses it but does not use it.
    pub depth_noise_scale_exponent: f32,
    pub main_noise_scale_x: f32,
    pub main_noise_scale_y: f32,
    pub main_noise_scale_z: f32,
    pub base_size: f32,
    pub stretch_y: f32,
    pub biome_depth_weight: f32,
    pub biome_depth_offset: f32,
    pub biome_scale_weight: f32,
    pub biome_scale_offset: f32,
    pub sea_level: i32,
    pub use_caves: bool,
    pub use_dungeons: bool,
    pub dungeon_chance: i32,
    pub use_strongholds: bool,
    pub use_villages: bool,
    pub use_mine_shafts: bool,
    pub use_temples: bool,
    pub use_monuments: bool,
    /// JSON key `useMansions`.
    pub use_mansions: bool,
    pub use_ravines: bool,
    pub use_water_lakes: bool,
    pub water_lake_chance: i32,
    pub use_lava_lakes: bool,
    pub lava_lake_chance: i32,
    pub use_lava_oceans: bool,
    pub fixed_biome: i32,
    pub biome_size: i32,
    pub river_size: i32,
    pub dirt_size: i32,
    pub dirt_count: i32,
    pub dirt_min_height: i32,
    pub dirt_max_height: i32,
    pub gravel_size: i32,
    pub gravel_count: i32,
    pub gravel_min_height: i32,
    pub gravel_max_height: i32,
    pub granite_size: i32,
    pub granite_count: i32,
    pub granite_min_height: i32,
    pub granite_max_height: i32,
    pub diorite_size: i32,
    pub diorite_count: i32,
    pub diorite_min_height: i32,
    pub diorite_max_height: i32,
    pub andesite_size: i32,
    pub andesite_count: i32,
    pub andesite_min_height: i32,
    pub andesite_max_height: i32,
    pub coal_size: i32,
    pub coal_count: i32,
    pub coal_min_height: i32,
    pub coal_max_height: i32,
    pub iron_size: i32,
    pub iron_count: i32,
    pub iron_min_height: i32,
    pub iron_max_height: i32,
    pub gold_size: i32,
    pub gold_count: i32,
    pub gold_min_height: i32,
    pub gold_max_height: i32,
    pub redstone_size: i32,
    pub redstone_count: i32,
    pub redstone_min_height: i32,
    pub redstone_max_height: i32,
    pub diamond_size: i32,
    pub diamond_count: i32,
    pub diamond_min_height: i32,
    pub diamond_max_height: i32,
    pub lapis_size: i32,
    pub lapis_count: i32,
    pub lapis_center_height: i32,
    pub lapis_spread: i32,
}

/// Immutable built settings, `net.minecraft.world.gen.ChunkGeneratorSettings`.
pub type ChunkGeneratorSettings = ChunkGeneratorSettingsFactory;

impl Default for ChunkGeneratorSettingsFactory {
    fn default() -> Self {
        let mut f = Self::empty();
        f.set_defaults();
        f
    }
}

impl ChunkGeneratorSettingsFactory {
    /// A zeroed factory; call [`Self::set_defaults`]. Kept separate so `Default`
    /// can call it without recursing.
    fn empty() -> Self {
        Self {
            coordinate_scale: 0.0,
            height_scale: 0.0,
            upper_limit_scale: 0.0,
            lower_limit_scale: 0.0,
            depth_noise_scale_x: 0.0,
            depth_noise_scale_z: 0.0,
            depth_noise_scale_exponent: 0.0,
            main_noise_scale_x: 0.0,
            main_noise_scale_y: 0.0,
            main_noise_scale_z: 0.0,
            base_size: 0.0,
            stretch_y: 0.0,
            biome_depth_weight: 0.0,
            biome_depth_offset: 0.0,
            biome_scale_weight: 0.0,
            biome_scale_offset: 0.0,
            sea_level: 0,
            use_caves: false,
            use_dungeons: false,
            dungeon_chance: 0,
            use_strongholds: false,
            use_villages: false,
            use_mine_shafts: false,
            use_temples: false,
            use_monuments: false,
            use_mansions: false,
            use_ravines: false,
            use_water_lakes: false,
            water_lake_chance: 0,
            use_lava_lakes: false,
            lava_lake_chance: 0,
            use_lava_oceans: false,
            fixed_biome: 0,
            biome_size: 0,
            river_size: 0,
            dirt_size: 0,
            dirt_count: 0,
            dirt_min_height: 0,
            dirt_max_height: 0,
            gravel_size: 0,
            gravel_count: 0,
            gravel_min_height: 0,
            gravel_max_height: 0,
            granite_size: 0,
            granite_count: 0,
            granite_min_height: 0,
            granite_max_height: 0,
            diorite_size: 0,
            diorite_count: 0,
            diorite_min_height: 0,
            diorite_max_height: 0,
            andesite_size: 0,
            andesite_count: 0,
            andesite_min_height: 0,
            andesite_max_height: 0,
            coal_size: 0,
            coal_count: 0,
            coal_min_height: 0,
            coal_max_height: 0,
            iron_size: 0,
            iron_count: 0,
            iron_min_height: 0,
            iron_max_height: 0,
            gold_size: 0,
            gold_count: 0,
            gold_min_height: 0,
            gold_max_height: 0,
            redstone_size: 0,
            redstone_count: 0,
            redstone_min_height: 0,
            redstone_max_height: 0,
            diamond_size: 0,
            diamond_count: 0,
            diamond_min_height: 0,
            diamond_max_height: 0,
            lapis_size: 0,
            lapis_count: 0,
            lapis_center_height: 0,
            lapis_spread: 0,
        }
    }

    /// `Factory.setDefaults()`, exactly the vanilla 1.12.2 values.
    pub fn set_defaults(&mut self) {
        self.coordinate_scale = 684.412;
        self.height_scale = 684.412;
        self.upper_limit_scale = 512.0;
        self.lower_limit_scale = 512.0;
        self.depth_noise_scale_x = 200.0;
        self.depth_noise_scale_z = 200.0;
        self.depth_noise_scale_exponent = 0.5;
        self.main_noise_scale_x = 80.0;
        self.main_noise_scale_y = 160.0;
        self.main_noise_scale_z = 80.0;
        self.base_size = 8.5;
        self.stretch_y = 12.0;
        self.biome_depth_weight = 1.0;
        self.biome_depth_offset = 0.0;
        self.biome_scale_weight = 1.0;
        self.biome_scale_offset = 0.0;
        self.sea_level = 63;
        self.use_caves = true;
        self.use_dungeons = true;
        self.dungeon_chance = 8;
        self.use_strongholds = true;
        self.use_villages = true;
        self.use_mine_shafts = true;
        self.use_temples = true;
        self.use_monuments = true;
        self.use_mansions = true;
        self.use_ravines = true;
        self.use_water_lakes = true;
        self.water_lake_chance = 4;
        self.use_lava_lakes = true;
        self.lava_lake_chance = 80;
        self.use_lava_oceans = false;
        self.fixed_biome = -1;
        self.biome_size = 4;
        self.river_size = 4;
        self.dirt_size = 33;
        self.dirt_count = 10;
        self.dirt_min_height = 0;
        self.dirt_max_height = 256;
        self.gravel_size = 33;
        self.gravel_count = 8;
        self.gravel_min_height = 0;
        self.gravel_max_height = 256;
        self.granite_size = 33;
        self.granite_count = 10;
        self.granite_min_height = 0;
        self.granite_max_height = 80;
        self.diorite_size = 33;
        self.diorite_count = 10;
        self.diorite_min_height = 0;
        self.diorite_max_height = 80;
        self.andesite_size = 33;
        self.andesite_count = 10;
        self.andesite_min_height = 0;
        self.andesite_max_height = 80;
        self.coal_size = 17;
        self.coal_count = 20;
        self.coal_min_height = 0;
        self.coal_max_height = 128;
        self.iron_size = 9;
        self.iron_count = 20;
        self.iron_min_height = 0;
        self.iron_max_height = 64;
        self.gold_size = 9;
        self.gold_count = 2;
        self.gold_min_height = 0;
        self.gold_max_height = 32;
        self.redstone_size = 8;
        self.redstone_count = 8;
        self.redstone_min_height = 0;
        self.redstone_max_height = 16;
        self.diamond_size = 8;
        self.diamond_count = 1;
        self.diamond_min_height = 0;
        self.diamond_max_height = 16;
        self.lapis_size = 7;
        self.lapis_count = 1;
        self.lapis_center_height = 16;
        self.lapis_spread = 16;
    }

    /// `Factory.jsonToFactory`: empty string or invalid JSON -> defaults.
    #[allow(dead_code)]
    pub fn json_to_factory(json: &str) -> Self {
        let mut factory = Self::default();
        if json.trim().is_empty() {
            return factory;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else {
            return factory;
        };
        let Some(object) = value.as_object() else {
            return factory;
        };

        factory.coordinate_scale = get_f32(object, "coordinateScale", factory.coordinate_scale);
        factory.height_scale = get_f32(object, "heightScale", factory.height_scale);
        factory.lower_limit_scale = get_f32(object, "lowerLimitScale", factory.lower_limit_scale);
        factory.upper_limit_scale = get_f32(object, "upperLimitScale", factory.upper_limit_scale);
        factory.depth_noise_scale_x =
            get_f32(object, "depthNoiseScaleX", factory.depth_noise_scale_x);
        factory.depth_noise_scale_z =
            get_f32(object, "depthNoiseScaleZ", factory.depth_noise_scale_z);
        factory.depth_noise_scale_exponent = get_f32(
            object,
            "depthNoiseScaleExponent",
            factory.depth_noise_scale_exponent,
        );
        factory.main_noise_scale_x = get_f32(object, "mainNoiseScaleX", factory.main_noise_scale_x);
        factory.main_noise_scale_y = get_f32(object, "mainNoiseScaleY", factory.main_noise_scale_y);
        factory.main_noise_scale_z = get_f32(object, "mainNoiseScaleZ", factory.main_noise_scale_z);
        factory.base_size = get_f32(object, "baseSize", factory.base_size);
        factory.stretch_y = get_f32(object, "stretchY", factory.stretch_y);
        factory.biome_depth_weight =
            get_f32(object, "biomeDepthWeight", factory.biome_depth_weight);
        factory.biome_depth_offset =
            get_f32(object, "biomeDepthOffset", factory.biome_depth_offset);
        factory.biome_scale_weight =
            get_f32(object, "biomeScaleWeight", factory.biome_scale_weight);
        factory.biome_scale_offset =
            get_f32(object, "biomeScaleOffset", factory.biome_scale_offset);
        factory.sea_level = get_i32(object, "seaLevel", factory.sea_level);
        factory.use_caves = get_bool(object, "useCaves", factory.use_caves);
        factory.use_dungeons = get_bool(object, "useDungeons", factory.use_dungeons);
        factory.dungeon_chance = get_i32(object, "dungeonChance", factory.dungeon_chance);
        factory.use_strongholds = get_bool(object, "useStrongholds", factory.use_strongholds);
        factory.use_villages = get_bool(object, "useVillages", factory.use_villages);
        factory.use_mine_shafts = get_bool(object, "useMineShafts", factory.use_mine_shafts);
        factory.use_temples = get_bool(object, "useTemples", factory.use_temples);
        factory.use_monuments = get_bool(object, "useMonuments", factory.use_monuments);
        factory.use_mansions = get_bool(object, "useMansions", factory.use_mansions);
        factory.use_ravines = get_bool(object, "useRavines", factory.use_ravines);
        factory.use_water_lakes = get_bool(object, "useWaterLakes", factory.use_water_lakes);
        factory.water_lake_chance = get_i32(object, "waterLakeChance", factory.water_lake_chance);
        factory.use_lava_lakes = get_bool(object, "useLavaLakes", factory.use_lava_lakes);
        factory.lava_lake_chance = get_i32(object, "lavaLakeChance", factory.lava_lake_chance);
        factory.use_lava_oceans = get_bool(object, "useLavaOceans", factory.use_lava_oceans);

        // Reference `fixedBiome` remap: shift past HELL/END when in range.
        let mut fixed_biome = get_i32(object, "fixedBiome", factory.fixed_biome);
        if (-1..FIXED_BIOME_MAX_EXCLUSIVE).contains(&fixed_biome) {
            if fixed_biome >= BIOME_HELL_ID {
                fixed_biome += 2;
            }
        } else {
            fixed_biome = -1;
        }
        factory.fixed_biome = fixed_biome;

        factory.biome_size = get_i32(object, "biomeSize", factory.biome_size);
        factory.river_size = get_i32(object, "riverSize", factory.river_size);
        factory.dirt_size = get_i32(object, "dirtSize", factory.dirt_size);
        factory.dirt_count = get_i32(object, "dirtCount", factory.dirt_count);
        factory.dirt_min_height = get_i32(object, "dirtMinHeight", factory.dirt_min_height);
        factory.dirt_max_height = get_i32(object, "dirtMaxHeight", factory.dirt_max_height);
        factory.gravel_size = get_i32(object, "gravelSize", factory.gravel_size);
        factory.gravel_count = get_i32(object, "gravelCount", factory.gravel_count);
        factory.gravel_min_height = get_i32(object, "gravelMinHeight", factory.gravel_min_height);
        factory.gravel_max_height = get_i32(object, "gravelMaxHeight", factory.gravel_max_height);
        factory.granite_size = get_i32(object, "graniteSize", factory.granite_size);
        factory.granite_count = get_i32(object, "graniteCount", factory.granite_count);
        factory.granite_min_height =
            get_i32(object, "graniteMinHeight", factory.granite_min_height);
        factory.granite_max_height =
            get_i32(object, "graniteMaxHeight", factory.granite_max_height);
        factory.diorite_size = get_i32(object, "dioriteSize", factory.diorite_size);
        factory.diorite_count = get_i32(object, "dioriteCount", factory.diorite_count);
        factory.diorite_min_height =
            get_i32(object, "dioriteMinHeight", factory.diorite_min_height);
        factory.diorite_max_height =
            get_i32(object, "dioriteMaxHeight", factory.diorite_max_height);
        factory.andesite_size = get_i32(object, "andesiteSize", factory.andesite_size);
        factory.andesite_count = get_i32(object, "andesiteCount", factory.andesite_count);
        factory.andesite_min_height =
            get_i32(object, "andesiteMinHeight", factory.andesite_min_height);
        factory.andesite_max_height =
            get_i32(object, "andesiteMaxHeight", factory.andesite_max_height);
        factory.coal_size = get_i32(object, "coalSize", factory.coal_size);
        factory.coal_count = get_i32(object, "coalCount", factory.coal_count);
        factory.coal_min_height = get_i32(object, "coalMinHeight", factory.coal_min_height);
        factory.coal_max_height = get_i32(object, "coalMaxHeight", factory.coal_max_height);
        factory.iron_size = get_i32(object, "ironSize", factory.iron_size);
        factory.iron_count = get_i32(object, "ironCount", factory.iron_count);
        factory.iron_min_height = get_i32(object, "ironMinHeight", factory.iron_min_height);
        factory.iron_max_height = get_i32(object, "ironMaxHeight", factory.iron_max_height);
        factory.gold_size = get_i32(object, "goldSize", factory.gold_size);
        factory.gold_count = get_i32(object, "goldCount", factory.gold_count);
        factory.gold_min_height = get_i32(object, "goldMinHeight", factory.gold_min_height);
        factory.gold_max_height = get_i32(object, "goldMaxHeight", factory.gold_max_height);
        factory.redstone_size = get_i32(object, "redstoneSize", factory.redstone_size);
        factory.redstone_count = get_i32(object, "redstoneCount", factory.redstone_count);
        factory.redstone_min_height =
            get_i32(object, "redstoneMinHeight", factory.redstone_min_height);
        factory.redstone_max_height =
            get_i32(object, "redstoneMaxHeight", factory.redstone_max_height);
        factory.diamond_size = get_i32(object, "diamondSize", factory.diamond_size);
        factory.diamond_count = get_i32(object, "diamondCount", factory.diamond_count);
        factory.diamond_min_height =
            get_i32(object, "diamondMinHeight", factory.diamond_min_height);
        factory.diamond_max_height =
            get_i32(object, "diamondMaxHeight", factory.diamond_max_height);
        factory.lapis_size = get_i32(object, "lapisSize", factory.lapis_size);
        factory.lapis_count = get_i32(object, "lapisCount", factory.lapis_count);
        factory.lapis_center_height =
            get_i32(object, "lapisCenterHeight", factory.lapis_center_height);
        factory.lapis_spread = get_i32(object, "lapisSpread", factory.lapis_spread);

        factory
    }

    /// `Factory.build()`.
    #[allow(dead_code)]
    pub fn build(self) -> ChunkGeneratorSettings {
        self
    }

    /// `Factory.toString()`: full JSON round-trip with vanilla key names.
    #[allow(dead_code)]
    pub fn to_json_string(&self) -> String {
        self.to_json().to_string()
    }

    fn to_json(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert("coordinateScale".into(), self.coordinate_scale.into());
        o.insert("heightScale".into(), self.height_scale.into());
        o.insert("lowerLimitScale".into(), self.lower_limit_scale.into());
        o.insert("upperLimitScale".into(), self.upper_limit_scale.into());
        o.insert("depthNoiseScaleX".into(), self.depth_noise_scale_x.into());
        o.insert("depthNoiseScaleZ".into(), self.depth_noise_scale_z.into());
        o.insert(
            "depthNoiseScaleExponent".into(),
            self.depth_noise_scale_exponent.into(),
        );
        o.insert("mainNoiseScaleX".into(), self.main_noise_scale_x.into());
        o.insert("mainNoiseScaleY".into(), self.main_noise_scale_y.into());
        o.insert("mainNoiseScaleZ".into(), self.main_noise_scale_z.into());
        o.insert("baseSize".into(), self.base_size.into());
        o.insert("stretchY".into(), self.stretch_y.into());
        o.insert("biomeDepthWeight".into(), self.biome_depth_weight.into());
        o.insert("biomeDepthOffset".into(), self.biome_depth_offset.into());
        o.insert("biomeScaleWeight".into(), self.biome_scale_weight.into());
        o.insert("biomeScaleOffset".into(), self.biome_scale_offset.into());
        o.insert("seaLevel".into(), self.sea_level.into());
        o.insert("useCaves".into(), self.use_caves.into());
        o.insert("useDungeons".into(), self.use_dungeons.into());
        o.insert("dungeonChance".into(), self.dungeon_chance.into());
        o.insert("useStrongholds".into(), self.use_strongholds.into());
        o.insert("useVillages".into(), self.use_villages.into());
        o.insert("useMineShafts".into(), self.use_mine_shafts.into());
        o.insert("useTemples".into(), self.use_temples.into());
        o.insert("useMonuments".into(), self.use_monuments.into());
        o.insert("useMansions".into(), self.use_mansions.into());
        o.insert("useRavines".into(), self.use_ravines.into());
        o.insert("useWaterLakes".into(), self.use_water_lakes.into());
        o.insert("waterLakeChance".into(), self.water_lake_chance.into());
        o.insert("useLavaLakes".into(), self.use_lava_lakes.into());
        o.insert("lavaLakeChance".into(), self.lava_lake_chance.into());
        o.insert("useLavaOceans".into(), self.use_lava_oceans.into());
        o.insert("fixedBiome".into(), self.fixed_biome.into());
        o.insert("biomeSize".into(), self.biome_size.into());
        o.insert("riverSize".into(), self.river_size.into());
        o.insert("dirtSize".into(), self.dirt_size.into());
        o.insert("dirtCount".into(), self.dirt_count.into());
        o.insert("dirtMinHeight".into(), self.dirt_min_height.into());
        o.insert("dirtMaxHeight".into(), self.dirt_max_height.into());
        o.insert("gravelSize".into(), self.gravel_size.into());
        o.insert("gravelCount".into(), self.gravel_count.into());
        o.insert("gravelMinHeight".into(), self.gravel_min_height.into());
        o.insert("gravelMaxHeight".into(), self.gravel_max_height.into());
        o.insert("graniteSize".into(), self.granite_size.into());
        o.insert("graniteCount".into(), self.granite_count.into());
        o.insert("graniteMinHeight".into(), self.granite_min_height.into());
        o.insert("graniteMaxHeight".into(), self.granite_max_height.into());
        o.insert("dioriteSize".into(), self.diorite_size.into());
        o.insert("dioriteCount".into(), self.diorite_count.into());
        o.insert("dioriteMinHeight".into(), self.diorite_min_height.into());
        o.insert("dioriteMaxHeight".into(), self.diorite_max_height.into());
        o.insert("andesiteSize".into(), self.andesite_size.into());
        o.insert("andesiteCount".into(), self.andesite_count.into());
        o.insert("andesiteMinHeight".into(), self.andesite_min_height.into());
        o.insert("andesiteMaxHeight".into(), self.andesite_max_height.into());
        o.insert("coalSize".into(), self.coal_size.into());
        o.insert("coalCount".into(), self.coal_count.into());
        o.insert("coalMinHeight".into(), self.coal_min_height.into());
        o.insert("coalMaxHeight".into(), self.coal_max_height.into());
        o.insert("ironSize".into(), self.iron_size.into());
        o.insert("ironCount".into(), self.iron_count.into());
        o.insert("ironMinHeight".into(), self.iron_min_height.into());
        o.insert("ironMaxHeight".into(), self.iron_max_height.into());
        o.insert("goldSize".into(), self.gold_size.into());
        o.insert("goldCount".into(), self.gold_count.into());
        o.insert("goldMinHeight".into(), self.gold_min_height.into());
        o.insert("goldMaxHeight".into(), self.gold_max_height.into());
        o.insert("redstoneSize".into(), self.redstone_size.into());
        o.insert("redstoneCount".into(), self.redstone_count.into());
        o.insert("redstoneMinHeight".into(), self.redstone_min_height.into());
        o.insert("redstoneMaxHeight".into(), self.redstone_max_height.into());
        o.insert("diamondSize".into(), self.diamond_size.into());
        o.insert("diamondCount".into(), self.diamond_count.into());
        o.insert("diamondMinHeight".into(), self.diamond_min_height.into());
        o.insert("diamondMaxHeight".into(), self.diamond_max_height.into());
        o.insert("lapisSize".into(), self.lapis_size.into());
        o.insert("lapisCount".into(), self.lapis_count.into());
        o.insert("lapisCenterHeight".into(), self.lapis_center_height.into());
        o.insert("lapisSpread".into(), self.lapis_spread.into());
        serde_json::Value::Object(o)
    }
}

/// `JsonUtils.getFloat`: number or numeric string, invalid -> default.
#[allow(dead_code)]
fn get_f32(object: &serde_json::Map<String, serde_json::Value>, key: &str, default: f32) -> f32 {
    match object.get(key) {
        Some(v) => json_f64(v).map(|n| n as f32).unwrap_or(default),
        None => default,
    }
}

/// `JsonUtils.getInt`: truncates toward zero, numeric string, invalid -> default.
#[allow(dead_code)]
fn get_i32(object: &serde_json::Map<String, serde_json::Value>, key: &str, default: i32) -> i32 {
    match object.get(key) {
        Some(v) => json_f64(v).map(|n| n as i32).unwrap_or(default),
        None => default,
    }
}

/// `JsonUtils.getBoolean`: `Boolean.parseBoolean` on strings, invalid -> default.
#[allow(dead_code)]
fn get_bool(object: &serde_json::Map<String, serde_json::Value>, key: &str, default: bool) -> bool {
    match object.get(key) {
        Some(serde_json::Value::Bool(b)) => *b,
        Some(serde_json::Value::String(s)) => s.eq_ignore_ascii_case("true"),
        Some(v) => v.as_bool().unwrap_or(default),
        None => default,
    }
}

fn json_f64(v: &serde_json::Value) -> Option<f64> {
    if let Some(n) = v.as_f64() {
        return Some(n);
    }
    if let Some(s) = v.as_str() {
        return s.trim().parse::<f64>().ok();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_vanilla_1122() {
        let s = ChunkGeneratorSettings::default();
        assert_eq!(s.coordinate_scale, 684.412);
        assert_eq!(s.height_scale, 684.412);
        assert_eq!(s.upper_limit_scale, 512.0);
        assert_eq!(s.lower_limit_scale, 512.0);
        assert_eq!(s.depth_noise_scale_x, 200.0);
        assert_eq!(s.depth_noise_scale_z, 200.0);
        assert_eq!(s.depth_noise_scale_exponent, 0.5);
        assert_eq!(s.main_noise_scale_x, 80.0);
        assert_eq!(s.main_noise_scale_y, 160.0);
        assert_eq!(s.main_noise_scale_z, 80.0);
        assert_eq!(s.base_size, 8.5);
        assert_eq!(s.stretch_y, 12.0);
        assert_eq!(s.biome_depth_weight, 1.0);
        assert_eq!(s.biome_depth_offset, 0.0);
        assert_eq!(s.biome_scale_weight, 1.0);
        assert_eq!(s.biome_scale_offset, 0.0);
        assert_eq!(s.sea_level, 63);
        assert!(s.use_caves);
        assert!(s.use_dungeons);
        assert_eq!(s.dungeon_chance, 8);
        assert!(s.use_strongholds);
        assert!(s.use_villages);
        assert!(s.use_mine_shafts);
        assert!(s.use_temples);
        assert!(s.use_monuments);
        assert!(s.use_mansions);
        assert!(s.use_ravines);
        assert!(s.use_water_lakes);
        assert_eq!(s.water_lake_chance, 4);
        assert!(s.use_lava_lakes);
        assert_eq!(s.lava_lake_chance, 80);
        assert!(!s.use_lava_oceans);
        assert_eq!(s.fixed_biome, -1);
        assert_eq!(s.biome_size, 4);
        assert_eq!(s.river_size, 4);
        assert_eq!(s.dirt_size, 33);
        assert_eq!(s.dirt_count, 10);
        assert_eq!(s.dirt_min_height, 0);
        assert_eq!(s.dirt_max_height, 256);
        assert_eq!(s.gravel_size, 33);
        assert_eq!(s.gravel_count, 8);
        assert_eq!(s.gravel_max_height, 256);
        assert_eq!(s.granite_size, 33);
        assert_eq!(s.granite_count, 10);
        assert_eq!(s.granite_max_height, 80);
        assert_eq!(s.diorite_size, 33);
        assert_eq!(s.diorite_max_height, 80);
        assert_eq!(s.andesite_size, 33);
        assert_eq!(s.andesite_max_height, 80);
        assert_eq!(s.coal_size, 17);
        assert_eq!(s.coal_count, 20);
        assert_eq!(s.coal_max_height, 128);
        assert_eq!(s.iron_size, 9);
        assert_eq!(s.iron_count, 20);
        assert_eq!(s.iron_max_height, 64);
        assert_eq!(s.gold_size, 9);
        assert_eq!(s.gold_count, 2);
        assert_eq!(s.gold_max_height, 32);
        assert_eq!(s.redstone_size, 8);
        assert_eq!(s.redstone_count, 8);
        assert_eq!(s.redstone_max_height, 16);
        assert_eq!(s.diamond_size, 8);
        assert_eq!(s.diamond_count, 1);
        assert_eq!(s.diamond_max_height, 16);
        assert_eq!(s.lapis_size, 7);
        assert_eq!(s.lapis_count, 1);
        assert_eq!(s.lapis_center_height, 16);
        assert_eq!(s.lapis_spread, 16);
    }

    #[test]
    fn empty_or_invalid_json_yields_defaults() {
        let d = ChunkGeneratorSettings::default();
        assert_eq!(
            ChunkGeneratorSettingsFactory::json_to_factory("").build(),
            d
        );
        assert_eq!(
            ChunkGeneratorSettingsFactory::json_to_factory("   ").build(),
            d
        );
        assert_eq!(
            ChunkGeneratorSettingsFactory::json_to_factory("not json").build(),
            d
        );
        assert_eq!(
            ChunkGeneratorSettingsFactory::json_to_factory("[1,2]").build(),
            d
        );
        assert_eq!(
            ChunkGeneratorSettingsFactory::json_to_factory("{}").build(),
            d
        );
    }

    #[test]
    fn json_reads_known_keys_and_ignores_unknown() {
        let s = ChunkGeneratorSettingsFactory::json_to_factory(
            r#"{"coordinateScale":100.0,"seaLevel":50,"useCaves":false,"dungeonChance":3,
                "unknownKey":123,"coalCount":42,"useMansions":false,"lapisSpread":8}"#,
        )
        .build();
        assert_eq!(s.coordinate_scale, 100.0);
        assert_eq!(s.sea_level, 50);
        assert!(!s.use_caves);
        assert_eq!(s.dungeon_chance, 3);
        assert_eq!(s.coal_count, 42);
        assert!(!s.use_mansions);
        assert_eq!(s.lapis_spread, 8);
        // untouched fields keep defaults
        assert_eq!(s.height_scale, 684.412);
        assert!(s.use_ravines);
    }

    #[test]
    fn fixed_biome_remap_matches_reference() {
        // in range, >= HELL(8) shifted +2
        let s = ChunkGeneratorSettingsFactory::json_to_factory(r#"{"fixedBiome":4}"#).build();
        assert_eq!(s.fixed_biome, 4);
        let s = ChunkGeneratorSettingsFactory::json_to_factory(r#"{"fixedBiome":8}"#).build();
        assert_eq!(s.fixed_biome, 10);
        // out of range -> -1
        let s = ChunkGeneratorSettingsFactory::json_to_factory(r#"{"fixedBiome":38}"#).build();
        assert_eq!(s.fixed_biome, -1);
        let s = ChunkGeneratorSettingsFactory::json_to_factory(r#"{"fixedBiome":-5}"#).build();
        assert_eq!(s.fixed_biome, -1);
    }

    #[test]
    fn json_round_trip() {
        let f = ChunkGeneratorSettingsFactory {
            sea_level: 72,
            use_lava_oceans: true,
            coal_count: 33,
            ..Default::default()
        };
        let json = f.to_json_string();
        let back = ChunkGeneratorSettingsFactory::json_to_factory(&json).build();
        assert_eq!(back.sea_level, 72);
        assert!(back.use_lava_oceans);
        assert_eq!(back.coal_count, 33);
    }
}
