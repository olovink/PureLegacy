// Generated block definition: MelonBlock
define_block_class!(
    MelonBlock,
    BlockInfo::new(
        ids::BLOCK_ID_MELON_BLOCK,
        "melon_block",
        1.0,
        1.0,
        true,
        false,
        true,
        false,
        true,
        0,
        15,
        BlockMaterial::Plant,
        BlockTool::None,
        &[],
        DEFAULT_FRICTION_FACTOR,
        false
    ),
    DropRule::RandomCount {
        item_id: ITEM_MELON_SLICE,
        damage: 0,
        min_count: MIN_MELON_SLICE_DROPS,
        max_count: MAX_MELON_SLICE_DROPS
    }
);
