// Generated block definition: Clay
define_block_class!(
    Clay,
    BlockInfo::new(
        ids::BLOCK_ID_CLAY,
        "clay",
        0.6,
        0.6,
        true,
        true,
        false,
        false,
        true,
        0,
        15,
        BlockMaterial::Dirt,
        BlockTool::None,
        &[],
        DEFAULT_FRICTION_FACTOR,
        false
    ),
    DropRule::Fixed {
        item_id: ITEM_CLAY_BALL,
        damage: 0,
        count: 4
    }
);
