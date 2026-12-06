// Generated block definition: Snow
define_block_class!(
    Snow,
    BlockInfo::new(
        ids::BLOCK_ID_SNOW,
        "snow",
        0.2,
        0.2,
        true,
        true,
        false,
        false,
        true,
        0,
        15,
        BlockMaterial::Dirt,
        BlockTool::Shovel,
        &[256, 269, 273, 277, 284],
        DEFAULT_FRICTION_FACTOR,
        false
    ),
    DropRule::Fixed {
        item_id: ITEM_SNOWBALL,
        damage: 0,
        count: 4
    }
);
