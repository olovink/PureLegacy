// Generated block definition: Glowstone
define_block_class!(
    Glowstone,
    BlockInfo::new(
        ids::BLOCK_ID_GLOWSTONE,
        "glowstone",
        0.3,
        0.3,
        true,
        false,
        true,
        false,
        true,
        15,
        15,
        BlockMaterial::Other,
        BlockTool::None,
        &[],
        DEFAULT_FRICTION_FACTOR,
        false
    ),
    DropRule::RandomCount {
        item_id: ITEM_GLOWSTONE_DUST,
        damage: 0,
        min_count: MIN_GLOWSTONE_DUST_DROPS,
        max_count: MAX_GLOWSTONE_DUST_DROPS
    }
);
