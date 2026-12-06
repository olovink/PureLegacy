// Generated block definition: EmeraldOre
define_block_class!(
    EmeraldOre,
    BlockInfo::new(
        ids::BLOCK_ID_EMERALD_ORE,
        "emerald_ore",
        3.0,
        3.0,
        true,
        true,
        false,
        false,
        true,
        0,
        15,
        BlockMaterial::Rock,
        BlockTool::Pickaxe,
        &[257, 278],
        DEFAULT_FRICTION_FACTOR,
        false
    ),
    DropRule::Fixed {
        item_id: ITEM_EMERALD,
        damage: 0,
        count: 1
    }
);
