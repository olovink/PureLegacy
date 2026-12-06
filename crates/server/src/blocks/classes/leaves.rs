// Generated block definition: Leaves
define_block_class!(
    Leaves,
    BlockInfo::new(
        ids::BLOCK_ID_LEAVES,
        "leaves",
        0.2,
        0.0,
        true,
        false,
        true,
        false,
        true,
        0,
        1,
        BlockMaterial::Plant,
        BlockTool::None,
        &[],
        DEFAULT_FRICTION_FACTOR,
        false
    ),
    DropRule::Leaves {
        sapling_item_id: ITEM_SAPLING,
        sapling_meta_offset: 0,
        apple_drop_chance: Some(OAK_LEAF_APPLE_DROP_CHANCE)
    },
    3,
    &[
        (0, "oak_leaves"),
        (1, "spruce_leaves"),
        (2, "birch_leaves"),
        (3, "jungle_leaves")
    ]
);
