// Generated block definition: DoublePlant
define_block_class!(
    DoublePlant,
    BlockInfo::new(
        ids::BLOCK_ID_DOUBLE_PLANT,
        "double_plant",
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
    DropRule::DoublePlant,
    7,
    &[
        (0, "sunflower"),
        (1, "lilac"),
        (2, "double_tallgrass"),
        (3, "large_fern"),
        (4, "rose_bush"),
        (5, "peony")
    ]
);
