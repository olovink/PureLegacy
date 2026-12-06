// Generated block definition: LapisOre
define_block_class!(
    LapisOre,
    BlockInfo::new(
        ids::BLOCK_ID_LAPIS_ORE,
        "lapis_ore",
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
        &[257, 274, 278],
        DEFAULT_FRICTION_FACTOR,
        false
    ),
    DropRule::Fixed {
        item_id: ITEM_LAPIS_DYE,
        damage: 4,
        count: 1
    }
);
