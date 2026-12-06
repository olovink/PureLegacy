// Generated block definition: DoubleStoneSlab
define_block_class!(
    DoubleStoneSlab,
    BlockInfo::new(
        ids::BLOCK_ID_DOUBLE_STONE_SLAB,
        "double_stone_slab",
        0.0,
        6.0,
        true,
        false,
        true,
        false,
        true,
        0,
        0,
        BlockMaterial::Rock,
        BlockTool::Pickaxe,
        &[257, 270, 274, 278, 285],
        DEFAULT_FRICTION_FACTOR,
        false
    ),
    DropRule::SelfDrop,
    7,
    &[
        (0, "double_stone_slab"),
        (1, "double_sandstone_slab"),
        (2, "double_wooden_slab"),
        (3, "double_cobblestone_slab"),
        (4, "double_brick_slab"),
        (5, "double_stone_brick_slab"),
        (6, "double_nether_brick_slab"),
        (7, "double_quartz_slab")
    ]
);
