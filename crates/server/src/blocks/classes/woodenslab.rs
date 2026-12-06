// Generated block definition: WoodenSlab
define_block_class!(
    WoodenSlab,
    BlockInfo::new(
        ids::BLOCK_ID_WOODEN_SLAB,
        "wooden_slab",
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
        (0, "oak_slab"),
        (1, "spruce_slab"),
        (2, "birch_slab"),
        (3, "jungle_slab"),
        (4, "acacia_slab"),
        (5, "dark_oak_slab")
    ]
);
