// Generated block definition: UnlitRedstoneTorch
define_block_class!(
    UnlitRedstoneTorch,
    BlockInfo::new(
        ids::BLOCK_ID_UNLIT_REDSTONE_TORCH,
        "unlit_redstone_torch",
        0.0,
        0.0,
        true,
        false,
        true,
        true,
        true,
        7,
        0,
        BlockMaterial::Other,
        BlockTool::None,
        &[],
        DEFAULT_FRICTION_FACTOR,
        false
    ),
    DropRule::Fixed {
        item_id: ITEM_REDSTONE_TORCH,
        damage: 0,
        count: 1
    }
);
