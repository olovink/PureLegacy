// Generated block definition: GrassPath
define_block_class!(
    GrassPath,
    BlockInfo::new(
        ids::BLOCK_ID_GRASS_PATH,
        "grass_path",
        0.6,
        0.65,
        true,
        false,
        true,
        false,
        true,
        0,
        0,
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
