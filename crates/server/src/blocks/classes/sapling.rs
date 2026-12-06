// Generated block definition: Sapling
define_block_class!(
    Sapling,
    BlockInfo::new(
        ids::BLOCK_ID_SAPLING,
        "sapling",
        0.0,
        0.0,
        true,
        false,
        true,
        true,
        true,
        0,
        0,
        BlockMaterial::Plant,
        BlockTool::None,
        &[],
        DEFAULT_FRICTION_FACTOR,
        false
    ),
    DropRule::SelfDrop,
    7,
    &[
        (0, "oak_sapling"),
        (1, "spruce_sapling"),
        (2, "birch_sapling"),
        (3, "jungle_sapling"),
        (4, "acacia_sapling"),
        (5, "dark_oak_sapling")
    ]
);
