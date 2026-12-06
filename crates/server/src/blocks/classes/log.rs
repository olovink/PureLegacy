// Generated block definition: Log
define_block_class!(
    Log,
    BlockInfo::new(
        ids::BLOCK_ID_LOG,
        "log",
        2.0,
        0.0,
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
    DropRule::PreserveMetadata {
        item_id: ITEM_LOG,
        metadata_mask: LOW_TWO_METADATA_BITS_MASK,
        count: 1
    },
    3,
    &[
        (0, "oak_log"),
        (1, "spruce_log"),
        (2, "birch_log"),
        (3, "jungle_log")
    ]
);
