// Generated block definition: Stone
define_block_class!(
    Stone,
    BlockInfo::new(
        ids::BLOCK_ID_STONE,
        "stone",
        1.5,
        6.0,
        true,
        true,
        false,
        false,
        true,
        0,
        15,
        BlockMaterial::Rock,
        BlockTool::Pickaxe,
        &[257, 270, 274, 278, 285],
        DEFAULT_FRICTION_FACTOR,
        false
    ),
    DropRule::Fixed {
        item_id: ITEM_COBBLESTONE,
        damage: 0,
        count: 1
    }
);
