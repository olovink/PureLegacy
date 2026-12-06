// Generated block definition: DiamondOre
define_block_class!(
    DiamondOre,
    BlockInfo::new(
        ids::BLOCK_ID_DIAMOND_ORE,
        "diamond_ore",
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
        item_id: ITEM_DIAMOND,
        damage: 0,
        count: 1
    }
);
