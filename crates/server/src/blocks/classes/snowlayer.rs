// Generated block definition: SnowLayer
define_block_class!(
    SnowLayer,
    BlockInfo::new(
        ids::BLOCK_ID_SNOW_LAYER,
        "snow_layer",
        0.2,
        0.1,
        true,
        false,
        true,
        true,
        true,
        0,
        0,
        BlockMaterial::Dirt,
        BlockTool::Shovel,
        &[256, 269, 273, 277, 284],
        DEFAULT_FRICTION_FACTOR,
        false
    ),
    DropRule::Fixed {
        item_id: ITEM_SNOWBALL,
        damage: 0,
        count: 1
    }
);
