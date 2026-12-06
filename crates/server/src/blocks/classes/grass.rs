// Generated block definition: Grass
define_block_class!(
    Grass,
    BlockInfo::new(
        ids::BLOCK_ID_GRASS,
        "grass",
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
        item_id: ITEM_DIRT,
        damage: 0,
        count: 1
    }
);
