// Generated block definition: Leaves2
define_block_class!(
    Leaves2,
    BlockInfo::new(
        ids::BLOCK_ID_LEAVES2,
        "leaves2",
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
        sapling_meta_offset: 4,
        apple_drop_chance: None
    },
    1,
    &[(0, "acacia_leaves"), (1, "dark_oak_leaves")]
);
