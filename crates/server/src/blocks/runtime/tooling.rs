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

