//! Per-block metadata and breaking logic for Bedrock 1.1.5 / protocol 113.
//!
//! `classes` contains one concrete type for every legacy id 0..255. Their
//! property constants form the lookup table used by existing gameplay code.
//! Breaking uses PocketMine-MP 1.1.x `Block::getBreakTime()` semantics.

use protocol::types::Item;
use rand::Rng;

const AIR_BLOCK_ID: u8 = 0;
const ITEM_ID_AIR: i32 = 0;
const UNBREAKABLE_HARDNESS: f32 = -1.0;
const MAX_LIGHT_FILTER: u8 = 15;
const MIN_PLAYER_BREAK_TIME_TICKS: u32 = 1;
pub(super) const LOW_TWO_METADATA_BITS_MASK: u8 = 0b0011;
const SINGLE_ITEM_DROP_COUNT: u8 = 1;
const MAX_LEAF_DROP_TYPES: usize = 2;
const GAME_TICKS_PER_SECOND: f32 = 20.0;
const DEFAULT_FRICTION_FACTOR: f32 = 0.6;
const DEFAULT_MATERIAL_SPEED: f32 = 1.0;
const DEFAULT_TOOL_SPEED_MULTIPLIER: f32 = 1.0;
const WOODEN_MATERIAL_SPEED: f32 = 2.0;
const STONE_MATERIAL_SPEED: f32 = 4.0;
const IRON_MATERIAL_SPEED: f32 = 6.0;
const DIAMOND_MATERIAL_SPEED: f32 = 8.0;
const GOLD_MATERIAL_SPEED: f32 = 12.0;
const SWORD_AND_WEB_MATERIAL_SPEED: f32 = 15.0;
const SHEARS_WOOL_MATERIAL_SPEED: f32 = 4.8;
const SHEARS_LEAVES_MATERIAL_SPEED: f32 = 6.0;
const SWORD_PLANT_MATERIAL_SPEED: f32 = 1.5;
const BREAK_BASE_HARDNESS_MULTIPLIER: f32 = 1.5;
const INCORRECT_TOOL_BREAK_PENALTY: f32 = 3.33;
const SHEARS_BREAK_SPEED_MULTIPLIER: f32 = 15.0;
const SWORD_BREAK_SPEED_MULTIPLIER: f32 = 0.5;
const WOODEN_TOOL_SPEED_MULTIPLIER: f32 = 2.0;
const GOLD_TOOL_SPEED_MULTIPLIER: f32 = 12.0;
const STONE_TOOL_SPEED_MULTIPLIER: f32 = 4.0;
const IRON_TOOL_SPEED_MULTIPLIER: f32 = 6.0;
const DIAMOND_TOOL_SPEED_MULTIPLIER: f32 = 8.0;
const MAX_SHEARS_DURABILITY: u16 = 239;
const MAX_WOODEN_TOOL_DURABILITY: u16 = 60;
const MAX_GOLD_TOOL_DURABILITY: u16 = 33;
const MAX_STONE_TOOL_DURABILITY: u16 = 132;
const MAX_IRON_TOOL_DURABILITY: u16 = 251;
const MAX_DIAMOND_TOOL_DURABILITY: u16 = 1562;

const IRON_SHOVEL_ITEM_ID: i32 = 256;
const WOODEN_SHOVEL_ITEM_ID: i32 = 269;
const STONE_SHOVEL_ITEM_ID: i32 = 273;
const DIAMOND_SHOVEL_ITEM_ID: i32 = 277;
const GOLD_SHOVEL_ITEM_ID: i32 = 284;
const IRON_PICKAXE_ITEM_ID: i32 = 257;
const WOODEN_PICKAXE_ITEM_ID: i32 = 270;
const STONE_PICKAXE_ITEM_ID: i32 = 274;
const DIAMOND_PICKAXE_ITEM_ID: i32 = 278;
const GOLD_PICKAXE_ITEM_ID: i32 = 285;
const IRON_AXE_ITEM_ID: i32 = 258;
const WOODEN_AXE_ITEM_ID: i32 = 271;
const STONE_AXE_ITEM_ID: i32 = 275;
const DIAMOND_AXE_ITEM_ID: i32 = 279;
const GOLD_AXE_ITEM_ID: i32 = 286;
const IRON_SWORD_ITEM_ID: i32 = 267;
const WOODEN_SWORD_ITEM_ID: i32 = 268;
const STONE_SWORD_ITEM_ID: i32 = 272;
const DIAMOND_SWORD_ITEM_ID: i32 = 276;
const GOLD_SWORD_ITEM_ID: i32 = 283;
const SHEARS_ITEM_ID: i32 = 359;
const WOODEN_HOE_ITEM_ID: i32 = 290;
const STONE_HOE_ITEM_ID: i32 = 291;
const IRON_HOE_ITEM_ID: i32 = 292;
const DIAMOND_HOE_ITEM_ID: i32 = 293;
const GOLD_HOE_ITEM_ID: i32 = 294;

pub(super) const ITEM_DIRT: i32 = 3;
pub(super) const ITEM_COBBLESTONE: i32 = 4;
pub(super) const ITEM_FURNACE: i32 = 61;
pub(super) const ITEM_COAL: i32 = 263;
pub(super) const ITEM_DIAMOND: i32 = 264;
pub(super) const ITEM_SNOWBALL: i32 = 332;
pub(super) const ITEM_CLAY_BALL: i32 = 337;
pub(super) const ITEM_SUGAR_CANE: i32 = 338;
pub(super) const ITEM_GLOWSTONE_DUST: i32 = 348;
pub(super) const ITEM_LAPIS_DYE: i32 = 351;
pub(super) const ITEM_MELON_SLICE: i32 = 360;
pub(super) const ITEM_FLOWER_POT: i32 = 390;
pub(super) const ITEM_LOG: i32 = 17;
pub(super) const ITEM_REDSTONE_TORCH: i32 = 76;
pub(super) const ITEM_REDSTONE_DUST: i32 = 331;
pub(super) const ITEM_EMERALD: i32 = 388;
pub(super) const ITEM_QUARTZ: i32 = 406;
pub(super) const ITEM_SAPLING: i32 = 6;
pub(super) const ITEM_APPLE: i32 = 260;
pub(super) const LEAF_SAPLING_DROP_CHANCE: u32 = 20;
pub(super) const OAK_LEAF_APPLE_DROP_CHANCE: u32 = 200;
pub(super) const MIN_REDSTONE_DROPS: u8 = 4;
pub(super) const MAX_REDSTONE_DROPS: u8 = 5;
pub(super) const MIN_GLOWSTONE_DUST_DROPS: u8 = 2;
pub(super) const MAX_GLOWSTONE_DUST_DROPS: u8 = 4;
pub(super) const MIN_MELON_SLICE_DROPS: u8 = 3;
pub(super) const MAX_MELON_SLICE_DROPS: u8 = 7;

pub mod classes;
pub mod ids;
#[path = "blocks/materials.rs"]
mod materials;
pub use classes::{BLOCK_CLASSES, BLOCK_INFO};

/// A concrete class for one legacy block ID, following PocketMine's
/// per-block class model. Properties are constant and metadata-independent;
/// blocks with state variants can add metadata-aware methods on their type.
pub trait BlockClass: Sync {
    fn properties(&self) -> BlockInfo;

    fn name_for_meta(&self, _meta: u8) -> &'static str {
        self.properties().name
    }

    fn properties_for_meta(&self, meta: u8) -> BlockInfo {
        let mut properties = self.properties();
        properties.name = self.name_for_meta(meta);
        properties
    }

    fn id(&self) -> u8 {
        self.properties().id
    }

    fn name(&self) -> &'static str {
        self.properties().name
    }

    fn hardness(&self) -> f32 {
        self.properties().hardness
    }

    fn blast_resistance(&self) -> f32 {
        self.properties().blast_resistance
    }

    fn is_diggable(&self) -> bool {
        self.properties().diggable
    }

    fn is_breakable(&self) -> bool {
        self.properties().is_breakable()
    }

    fn can_be_broken_with(&self, item: &Item) -> bool {
        self.properties().can_be_broken_with(item)
    }

    fn can_be_broken_with_meta(&self, meta: u8, item: &Item) -> bool {
        self.properties_for_meta(meta).can_be_broken_with(item)
    }

    fn can_harvest_with(&self, item: &Item) -> bool {
        self.properties().can_harvest_with(item)
    }

    fn can_harvest_with_meta(&self, meta: u8, item: &Item) -> bool {
        self.properties_for_meta(meta).can_harvest_with(item)
    }

    fn break_time(&self, item: &Item) -> f32 {
        self.properties().break_time(item)
    }

    fn break_time_for_meta(&self, meta: u8, item: &Item) -> f32 {
        self.properties_for_meta(meta).break_time(item)
    }

    fn break_time_ticks(&self, item: &Item) -> u32 {
        self.properties().break_time_ticks(item)
    }

    fn break_time_ticks_for_meta(&self, meta: u8, item: &Item) -> u32 {
        self.properties_for_meta(meta).break_time_ticks(item)
    }

    fn is_air(&self) -> bool {
        self.properties().is_air()
    }

    fn is_replaceable(&self) -> bool {
        self.properties().is_replaceable()
    }

    fn can_be_placed(&self) -> bool {
        self.properties().can_be_placed()
    }

    fn is_solid(&self) -> bool {
        self.properties().is_solid()
    }

    fn is_transparent(&self) -> bool {
        self.properties().is_transparent()
    }

    fn light_level(&self) -> u8 {
        self.properties().light_level
    }

    fn light_filter(&self) -> u8 {
        self.properties().light_filter
    }

    fn material(&self) -> BlockMaterial {
        self.properties().material
    }

    fn tool_type(&self) -> BlockTool {
        self.properties().tool_type
    }

    fn material_speed(&self, item_id: i32) -> f32 {
        self.properties().material_speed(item_id)
    }

    fn friction_factor(&self) -> f32 {
        self.properties().friction_factor
    }

    fn ticks_randomly(&self) -> bool {
        self.properties().ticks_randomly
    }

    /// Items dropped by this block class. Blocks with special drops override
    /// the class rule generated in `classes.rs`.
    fn drops(&self, meta: u8) -> Vec<Item>;

    fn drops_with_tool(&self, meta: u8, tool: &Item) -> Vec<Item> {
        if self.can_harvest_with(tool) {
            self.drops(meta)
        } else {
            Vec::new()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropRule {
    SelfDrop,
    None,
    Fixed {
        item_id: i32,
        damage: i16,
        count: u8,
    },
    PreserveMetadata {
        item_id: i32,
        metadata_mask: u8,
        count: u8,
    },
    RandomCount {
        item_id: i32,
        damage: i16,
        min_count: u8,
        max_count: u8,
    },
    Leaves {
        sapling_item_id: i32,
        sapling_meta_offset: u8,
        apple_drop_chance: Option<u32>,
    },
}

pub(super) fn apply_drop_rule(rule: DropRule, properties: BlockInfo, meta: u8) -> Vec<Item> {
    if !properties.is_breakable() {
        return Vec::new();
    }

    let drop = match rule {
        DropRule::None => return Vec::new(),
        DropRule::SelfDrop => Item::new(properties.id as i32, meta as i16, 1),
        DropRule::Fixed {
            item_id,
            damage,
            count,
        } => Item::new(item_id, damage, count),
        DropRule::PreserveMetadata {
            item_id,
            metadata_mask,
            count,
        } => Item::new(item_id, (meta & metadata_mask) as i16, count),
        DropRule::RandomCount {
            item_id,
            damage,
            min_count,
            max_count,
        } => Item::new(
            item_id,
            damage,
            rand::thread_rng().gen_range(min_count..=max_count) as u8,
        ),
        DropRule::Leaves { .. } => return Vec::new(),
    };
    vec![drop]
}

pub(super) fn apply_drop_rule_with_tool(
    rule: DropRule,
    properties: BlockInfo,
    meta: u8,
    tool: &Item,
) -> Vec<Item> {
    if !properties.is_breakable() {
        return Vec::new();
    }

    if let DropRule::Leaves {
        sapling_item_id,
        sapling_meta_offset,
        apple_drop_chance,
    } = rule
    {
        if tool.id == SHEARS_ITEM_ID {
            return vec![Item::new(
                properties.id as i32,
                (meta & LOW_TWO_METADATA_BITS_MASK) as i16,
                SINGLE_ITEM_DROP_COUNT,
            )];
        }

        let mut rng = rand::thread_rng();
        let mut drops = Vec::with_capacity(MAX_LEAF_DROP_TYPES);
        if rng.gen_range(0..LEAF_SAPLING_DROP_CHANCE) == 0 {
            drops.push(Item::new(
                sapling_item_id,
                (meta & LOW_TWO_METADATA_BITS_MASK) as i16 + sapling_meta_offset as i16,
                SINGLE_ITEM_DROP_COUNT,
            ));
        }
        if (meta & LOW_TWO_METADATA_BITS_MASK) == 0
            && apple_drop_chance.is_some_and(|chance| rng.gen_range(0..chance) == 0)
        {
            drops.push(Item::new(ITEM_APPLE, 0, SINGLE_ITEM_DROP_COUNT));
        }
        return drops;
    }

    if properties.can_harvest_with(tool) {
        apply_drop_rule(rule, properties, meta)
    } else {
        Vec::new()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockMaterial {
    Rock,
    Dirt,
    Wood,
    Plant,
    Leaves,
    Melon,
    Web,
    Wool,
    Other,
}

impl BlockMaterial {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Rock => "rock",
            Self::Dirt => "dirt",
            Self::Wood => "wood",
            Self::Plant => "plant",
            Self::Leaves => "leaves",
            Self::Melon => "melon",
            Self::Web => "web",
            Self::Wool => "wool",
            Self::Other => "other",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockTool {
    None,
    Sword,
    Shovel,
    Pickaxe,
    Axe,
    Shears,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolKind {
    None,
    Sword,
    Shovel,
    Pickaxe,
    Axe,
    Shears,
    Hoe,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ToolTier {
    Wooden,
    Gold,
    Stone,
    Iron,
    Diamond,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToolInfo {
    pub kind: ToolKind,
    pub tier: Option<ToolTier>,
    pub is_sword: bool,
    pub is_shears: bool,
}

impl ToolInfo {
    pub const fn none() -> Self {
        Self {
            kind: ToolKind::None,
            tier: None,
            is_sword: false,
            is_shears: false,
        }
    }

    pub fn for_item(item: &Item) -> Self {
        if item.is_air() {
            return Self::none();
        }

        let (kind, tier) = match item.id {
            // Shovels
            IRON_SHOVEL_ITEM_ID => (ToolKind::Shovel, Some(ToolTier::Iron)),
            WOODEN_SHOVEL_ITEM_ID => (ToolKind::Shovel, Some(ToolTier::Wooden)),
            STONE_SHOVEL_ITEM_ID => (ToolKind::Shovel, Some(ToolTier::Stone)),
            DIAMOND_SHOVEL_ITEM_ID => (ToolKind::Shovel, Some(ToolTier::Diamond)),
            GOLD_SHOVEL_ITEM_ID => (ToolKind::Shovel, Some(ToolTier::Gold)),
            // Pickaxes
            IRON_PICKAXE_ITEM_ID => (ToolKind::Pickaxe, Some(ToolTier::Iron)),
            WOODEN_PICKAXE_ITEM_ID => (ToolKind::Pickaxe, Some(ToolTier::Wooden)),
            STONE_PICKAXE_ITEM_ID => (ToolKind::Pickaxe, Some(ToolTier::Stone)),
            DIAMOND_PICKAXE_ITEM_ID => (ToolKind::Pickaxe, Some(ToolTier::Diamond)),
            GOLD_PICKAXE_ITEM_ID => (ToolKind::Pickaxe, Some(ToolTier::Gold)),
            // Axes
            IRON_AXE_ITEM_ID => (ToolKind::Axe, Some(ToolTier::Iron)),
            WOODEN_AXE_ITEM_ID => (ToolKind::Axe, Some(ToolTier::Wooden)),
            STONE_AXE_ITEM_ID => (ToolKind::Axe, Some(ToolTier::Stone)),
            DIAMOND_AXE_ITEM_ID => (ToolKind::Axe, Some(ToolTier::Diamond)),
            GOLD_AXE_ITEM_ID => (ToolKind::Axe, Some(ToolTier::Gold)),
            // Swords
            IRON_SWORD_ITEM_ID => (ToolKind::Sword, Some(ToolTier::Iron)),
            WOODEN_SWORD_ITEM_ID => (ToolKind::Sword, Some(ToolTier::Wooden)),
            STONE_SWORD_ITEM_ID => (ToolKind::Sword, Some(ToolTier::Stone)),
            DIAMOND_SWORD_ITEM_ID => (ToolKind::Sword, Some(ToolTier::Diamond)),
            GOLD_SWORD_ITEM_ID => (ToolKind::Sword, Some(ToolTier::Gold)),
            // Shears
            SHEARS_ITEM_ID => (ToolKind::Shears, None),
            // Hoes (not break-time speed tools, but still `PocketMine Tool::useOn()` durability)
            WOODEN_HOE_ITEM_ID => (ToolKind::Hoe, Some(ToolTier::Wooden)),
            STONE_HOE_ITEM_ID => (ToolKind::Hoe, Some(ToolTier::Stone)),
            IRON_HOE_ITEM_ID => (ToolKind::Hoe, Some(ToolTier::Iron)),
            DIAMOND_HOE_ITEM_ID => (ToolKind::Hoe, Some(ToolTier::Diamond)),
            GOLD_HOE_ITEM_ID => (ToolKind::Hoe, Some(ToolTier::Gold)),
            _ => (ToolKind::None, None),
        };

        Self {
            kind,
            tier,
            is_sword: kind == ToolKind::Sword,
            is_shears: kind == ToolKind::Shears,
        }
    }

    pub fn is_tool(self) -> bool {
        !matches!(self.kind, ToolKind::None)
    }

    /// `PocketMine-MP Tool::getMaxDurability()`.
    pub fn max_durability(self) -> Option<u16> {
        match self.kind {
            ToolKind::None => None,
            ToolKind::Shears => Some(MAX_SHEARS_DURABILITY),
            ToolKind::Sword
            | ToolKind::Shovel
            | ToolKind::Pickaxe
            | ToolKind::Axe
            | ToolKind::Hoe => match self.tier {
                Some(ToolTier::Wooden) => Some(MAX_WOODEN_TOOL_DURABILITY),
                Some(ToolTier::Gold) => Some(MAX_GOLD_TOOL_DURABILITY),
                Some(ToolTier::Stone) => Some(MAX_STONE_TOOL_DURABILITY),
                Some(ToolTier::Iron) => Some(MAX_IRON_TOOL_DURABILITY),
                Some(ToolTier::Diamond) => Some(MAX_DIAMOND_TOOL_DURABILITY),
                None => None,
            },
        }
    }

    fn tier_multiplier(self) -> f32 {
        match self.tier {
            Some(ToolTier::Wooden) => WOODEN_TOOL_SPEED_MULTIPLIER,
            Some(ToolTier::Gold) => GOLD_TOOL_SPEED_MULTIPLIER,
            Some(ToolTier::Stone) => STONE_TOOL_SPEED_MULTIPLIER,
            Some(ToolTier::Iron) => IRON_TOOL_SPEED_MULTIPLIER,
            Some(ToolTier::Diamond) => DIAMOND_TOOL_SPEED_MULTIPLIER,
            None => DEFAULT_TOOL_SPEED_MULTIPLIER,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct BlockInfo {
    pub id: u8,
    pub name: &'static str,
    /// Java/PocketMine hardness. `-1` means unbreakable.
    pub hardness: f32,
    /// Blast resistance. `-1` means infinite.
    pub blast_resistance: f32,
    pub diggable: bool,
    pub solid: bool,
    pub transparent: bool,
    pub replaceable: bool,
    pub can_be_placed: bool,
    pub light_level: u8,
    pub light_filter: u8,
    pub material: BlockMaterial,
    pub tool_type: BlockTool,
    /// Exact harvest-tool item ids, generated from Bedrock `harvestTools`.
    pub harvest_tools: &'static [u16],
    pub friction_factor: f32,
    pub ticks_randomly: bool,
}

impl BlockInfo {
    #[allow(clippy::too_many_arguments)]
    pub const fn new(
        id: u8,
        name: &'static str,
        hardness: f32,
        blast_resistance: f32,
        diggable: bool,
        solid: bool,
        transparent: bool,
        replaceable: bool,
        can_be_placed: bool,
        light_level: u8,
        light_filter: u8,
        material: BlockMaterial,
        tool_type: BlockTool,
        harvest_tools: &'static [u16],
        friction_factor: f32,
        ticks_randomly: bool,
    ) -> Self {
        Self {
            id,
            name,
            hardness,
            blast_resistance,
            diggable,
            solid,
            transparent,
            replaceable,
            can_be_placed,
            light_level,
            light_filter,
            material,
            tool_type,
            harvest_tools,
            friction_factor,
            ticks_randomly,
        }
    }

    pub const fn unknown(id: u8) -> Self {
        Self::new(
            id,
            "unknown",
            0.0,
            0.0,
            false,
            false,
            true,
            false,
            true,
            0,
            MAX_LIGHT_FILTER,
            BlockMaterial::Other,
            BlockTool::None,
            &[],
            DEFAULT_FRICTION_FACTOR,
            false,
        )
    }

    /// `Block::isBreakable()`. Air/liquids/unknown and unbreakable blocks are excluded.
    pub fn is_breakable(self) -> bool {
        self.diggable
            && self.id != AIR_BLOCK_ID
            && self.hardness != UNBREAKABLE_HARDNESS
            && self.hardness.is_finite()
    }

    /// `Block::canBeBrokenWith()` in PocketMine: hardness `-1` cannot be broken.
    pub fn can_be_broken_with(self, _item: &Item) -> bool {
        self.is_breakable()
    }

    pub fn is_air(self) -> bool {
        self.id == AIR_BLOCK_ID
    }

    pub fn is_replaceable(self) -> bool {
        self.replaceable
    }

    pub fn is_solid(self) -> bool {
        self.solid
    }

    pub fn is_transparent(self) -> bool {
        self.transparent
    }

    /// `Block::canBePlaced()`.
    pub fn can_be_placed(self) -> bool {
        self.can_be_placed && self.id != AIR_BLOCK_ID
    }

    /// Material mining-speed multiplier for `item_id` (PocketMine
    /// `materials.json` tables). Informational; `break_time` intentionally
    /// uses tool tier only, matching PocketMine `Block::getBreakTime`.
    pub fn material_speed(self, item_id: i32) -> f32 {
        materials::raw_material_speed(self.material, item_id)
    }

    /// `Block::canHarvestBlock()` / `harvestTools`.
    pub fn can_harvest_with(self, item: &Item) -> bool {
        if !self.is_breakable() {
            return false;
        }
        if self.harvest_tools.is_empty() {
            return true;
        }
        item.id > ITEM_ID_AIR && self.harvest_tools.contains(&(item.id as u16))
    }

    /// `Block::getBreakTime(Item $item)`.
    ///
    /// `seconds`, not ticks. Use [`break_time_ticks`] for `PlayerAction`.
    pub fn break_time(self, item: &Item) -> f32 {
        let tool = ToolInfo::for_item(item);
        let mut base = self.hardness * BREAK_BASE_HARDNESS_MULTIPLIER;

        if !self.can_be_broken_with(item) {
            base *= INCORRECT_TOOL_BREAK_PENALTY;
        } else {
            if self.tool_type == BlockTool::Shears && tool.is_shears {
                base /= SHEARS_BREAK_SPEED_MULTIPLIER;
            } else if matches!(
                (self.tool_type, tool.kind),
                (BlockTool::Pickaxe, ToolKind::Pickaxe)
                    | (BlockTool::Axe, ToolKind::Axe)
                    | (BlockTool::Shovel, ToolKind::Shovel)
            ) {
                base /= tool.tier_multiplier();
            }

            // PocketMine `Block::getBreakTime` uses tool tier only; exact tool
            // ids decide harvestability (`can_harvest_with`). Material speed
            // tables are exposed separately via `material_speed`, not applied
            // here, to avoid double-applying `Tool::TYPE_*` and material speed.
        }

        if tool.is_sword {
            base *= SWORD_BREAK_SPEED_MULTIPLIER;
        }

        if !base.is_finite() {
            return 0.0;
        }
        base.max(0.0)
    }

    pub fn break_time_ticks(self, item: &Item) -> u32 {
        (self.break_time(item) * GAME_TICKS_PER_SECOND)
            .ceil()
            .max(0.0) as u32
    }
}

/// Returns the concrete class registered for a legacy block ID.
#[inline]
pub fn block_class(id: u8) -> &'static dyn BlockClass {
    BLOCK_CLASSES[id as usize]
}

#[inline]
pub fn block_info(id: u8) -> BlockInfo {
    BLOCK_INFO[id as usize]
}

#[inline]
pub fn block_info_with_meta(id: u8, meta: u8) -> BlockInfo {
    block_class(id).properties_for_meta(meta)
}

#[inline]
pub fn block_name(id: u8, meta: u8) -> &'static str {
    block_class(id).name_for_meta(meta)
}

#[inline]
pub fn hardness(id: u8) -> f32 {
    BLOCK_INFO[id as usize].hardness
}

#[inline]
pub fn is_breakable(id: u8) -> bool {
    BLOCK_INFO[id as usize].is_breakable()
}

#[inline]
pub fn is_replaceable(id: u8) -> bool {
    BLOCK_INFO[id as usize].is_replaceable()
}

#[inline]
pub fn can_be_placed(id: u8) -> bool {
    BLOCK_INFO[id as usize].can_be_placed()
}

#[inline]
pub fn break_time(id: u8, _meta: u8, item: &Item) -> f32 {
    BLOCK_INFO[id as usize].break_time(item)
}

#[inline]
pub fn break_time_ticks(id: u8, _meta: u8, item: &Item) -> u32 {
    BLOCK_INFO[id as usize]
        .break_time_ticks(item)
        .max(MIN_PLAYER_BREAK_TIME_TICKS)
}

#[inline]
pub fn drops(id: u8, meta: u8) -> Vec<Item> {
    block_class(id).drops(meta)
}

#[inline]
pub fn drops_with_tool(id: u8, meta: u8, tool: &Item) -> Vec<Item> {
    block_class(id).drops_with_tool(meta, tool)
}

#[cfg(test)]
mod tests {
    use super::*;
    use protocol::types::Item;

    fn tool(id: i32) -> Item {
        Item::new(id, 0, 1)
    }

    #[test]
    fn registry_covers_all_256_legacy_ids() {
        for id in 0..=255u8 {
            let info = block_info(id);
            assert_eq!(info.id, id, "id mismatch for {id}");
            assert!(!info.name.is_empty(), "empty name for {id}");
            assert!(
                info.hardness == UNBREAKABLE_HARDNESS || info.hardness.is_finite(),
                "bad hardness for {id}"
            );
            assert!(info.friction_factor.is_finite());
        }
        // PMMP 1.1.5 leaves 253/254 unassigned; 255 is structure_block.
        assert_eq!(block_info(253).name, "unknown");
        assert_eq!(block_info(254).name, "unknown");
        assert!(!block_info(253).is_breakable());
        assert_eq!(block_info(255).name, "structure_block");
    }

    #[test]
    fn known_blocks_have_expected_metadata() {
        let stone = block_info(1);
        assert_eq!(stone.name, "stone");
        assert_eq!(stone.hardness, 1.5);
        assert_eq!(stone.material, BlockMaterial::Rock);
        assert_eq!(stone.tool_type, BlockTool::Pickaxe);
        assert!(stone.solid && !stone.transparent && stone.diggable);
        assert!(stone.can_be_placed() && !stone.is_replaceable());
        assert_eq!(stone.harvest_tools, &[257, 270, 274, 278, 285]);

        let air = block_info(0);
        assert!(air.is_air() && !air.is_breakable());
        assert!(air.is_replaceable() && air.is_transparent() && !air.is_solid());
        assert!(!air.can_be_placed(), "air cannot be placed");

        let bedrock = block_info(7);
        assert_eq!(bedrock.hardness, -1.0);
        assert!(!bedrock.is_breakable());
    }

    #[test]
    fn break_time_matches_pocketmine_semantics() {
        let stone = block_info(1); // hardness 1.5
                                   // Bare hand: hardness * 1.5.
        assert_eq!(stone.break_time(&Item::AIR), 2.25);
        // Matching tool divides by tool tier speed.
        assert_eq!(stone.break_time(&tool(274)), 0.5625); // stone pickaxe /4
        assert_eq!(stone.break_time(&tool(270)), 1.125); // wooden pickaxe /2
        assert_eq!(stone.break_time(&tool(285)), 0.1875); // gold pickaxe /12
                                                          // Wrong tool type does not speed up breaking (tier-only PMMP semantics).
        assert_eq!(stone.break_time(&tool(269)), 2.25); // wooden shovel
                                                        // Swords halve break time regardless of block.
        assert_eq!(stone.break_time(&tool(272)), 1.125); // stone sword

        let dirt = block_info(3); // hardness 0.5, no tool type
        assert_eq!(dirt.break_time(&Item::AIR), 0.75);

        let snow = block_info(78); // snow_layer, shovel
        let shovel = tool(269); // wooden shovel, tier speed 2
        assert!((snow.break_time(&shovel) - (0.2 * 1.5 / 2.0)).abs() < 1e-6);

        // Instant-break plants.
        assert_eq!(block_info(31).break_time(&Item::AIR), 0.0); // tallgrass
        assert_eq!(block_info(31).break_time_ticks(&Item::AIR), 0);
    }

    #[test]
    fn break_time_ticks_is_ceil_and_clamped() {
        let stone = block_info(1);
        // 2.25 s * 20 = 45 ticks.
        assert_eq!(stone.break_time_ticks(&Item::AIR), 45);
        // Unbreakables clamp `break_time` to zero; the method emits 0 ticks,
        // the free `break_time_ticks` fn clamps to >=1.
        assert_eq!(block_info(7).break_time(&Item::AIR), 0.0);
        assert_eq!(block_info(7).break_time_ticks(&Item::AIR), 0);
        assert_eq!(break_time_ticks(1, 0, &Item::AIR), 45);
        assert_eq!(break_time_ticks(7, 0, &Item::AIR), 1);
        assert_eq!(break_time_ticks(31, 0, &Item::AIR), 1);
    }

    #[test]
    fn harvest_tools_gate_drops_not_break_time() {
        let stone = block_info(1);
        assert!(!stone.can_harvest_with(&Item::AIR));
        assert!(stone.can_harvest_with(&tool(270))); // wooden pickaxe
        assert!(!stone.can_harvest_with(&tool(269))); // shovel
                                                      // Blocks without explicit harvestTools are harvestable with anything.
        assert!(block_info(3).can_harvest_with(&Item::AIR)); // dirt
                                                             // Unbreakable blocks are never harvestable.
        assert!(!block_info(7).can_harvest_with(&tool(278)));
    }

    #[test]
    fn material_speed_table_is_available_but_not_applied_to_break_time() {
        let stone = block_info(1); // Rock
        assert_eq!(stone.material_speed(274), 4.0); // stone pickaxe on rock
        assert_eq!(stone.material_speed(285), 12.0); // gold pickaxe on rock
        assert_eq!(stone.material_speed(0), 1.0);
        assert_eq!(block_info(3).material_speed(269), 2.0); // dirt + wooden shovel
                                                            // break_time uses tier only.
        assert_eq!(stone.break_time(&tool(274)), 2.25 / 4.0);
    }

    #[test]
    fn tool_info_tiers_and_durability() {
        assert_eq!(ToolInfo::for_item(&Item::AIR), ToolInfo::none());
        assert!(!ToolInfo::none().is_tool());

        let stone_pick = ToolInfo::for_item(&tool(274));
        assert_eq!(stone_pick.kind, ToolKind::Pickaxe);
        assert_eq!(stone_pick.tier, Some(ToolTier::Stone));
        assert_eq!(stone_pick.max_durability(), Some(132));

        assert_eq!(ToolInfo::for_item(&tool(283)).max_durability(), Some(33)); // gold sword
        assert_eq!(ToolInfo::for_item(&tool(276)).max_durability(), Some(1562)); // diamond sword
        assert_eq!(ToolInfo::for_item(&tool(359)).max_durability(), Some(239)); // shears
        assert!(ToolInfo::for_item(&tool(359)).is_shears);
        assert!(ToolInfo::for_item(&tool(267)).is_sword); // iron sword
        assert!(ToolInfo::for_item(&tool(292)).is_tool()); // iron hoe
        assert_eq!(ToolInfo::for_item(&tool(1)).max_durability(), None);
    }

    #[test]
    fn replaceable_and_placeable_blocks() {
        assert!(block_info(9).is_replaceable()); // water
        assert!(block_info(31).is_replaceable()); // tallgrass
        assert!(block_info(78).is_replaceable()); // snow_layer
        assert!(!block_info(1).is_replaceable()); // stone
        assert!(block_info(1).can_be_placed());
    }
}
