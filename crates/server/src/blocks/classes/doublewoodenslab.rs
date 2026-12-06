// Generated block definition: DoubleWoodenSlab
define_block_class!(
    DoubleWoodenSlab,
    BlockInfo::new(
        ids::BLOCK_ID_DOUBLE_WOODEN_SLAB,
        "double_wooden_slab",
        2.0,
        3.0,
        true,
        false,
        true,
        false,
        true,
        0,
        0,
        BlockMaterial::Wood,
        BlockTool::None,
        &[],
        DEFAULT_FRICTION_FACTOR,
        false
    ),
    DropRule::SelfDrop,
    7,
    &[
        (0, "double_oak_slab"),
        (1, "double_spruce_slab"),
        (2, "double_birch_slab"),
        (3, "double_jungle_slab"),
        (4, "double_acacia_slab"),
        (5, "double_dark_oak_slab")
    ]
);
