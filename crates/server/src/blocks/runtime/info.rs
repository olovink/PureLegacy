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

