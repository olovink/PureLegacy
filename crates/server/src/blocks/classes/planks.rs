// Generated block definition: Planks
define_block_class!(
    Planks,
    BlockInfo::new(
        ids::BLOCK_ID_PLANKS,
        "planks",
        2.0,
        3.0,
        true,
        true,
        false,
        false,
        true,
        0,
        15,
        BlockMaterial::Wood,
        BlockTool::None,
        &[],
        DEFAULT_FRICTION_FACTOR,
        false
    ),
    DropRule::SelfDrop,
    7,
    &[
        (0, "oak_planks"),
        (1, "spruce_planks"),
        (2, "birch_planks"),
        (3, "jungle_planks"),
        (4, "acacia_planks"),
        (5, "dark_oak_planks")
    ]
);
