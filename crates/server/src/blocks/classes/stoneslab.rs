// Generated block definition: StoneSlab
define_block_class!(
    StoneSlab,
    BlockInfo::new(
        ids::BLOCK_ID_STONE_SLAB,
        "stone_slab",
        2.0,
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
        (0, "stone_slab"),
        (1, "sandstone_slab"),
        (2, "wooden_slab"),
        (3, "cobblestone_slab"),
        (4, "brick_slab"),
        (5, "stone_brick_slab"),
        (6, "nether_brick_slab"),
        (7, "quartz_slab")
    ]
);
