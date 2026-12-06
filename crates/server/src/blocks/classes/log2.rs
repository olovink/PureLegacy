// Generated block definition: Log2
define_block_class!(
    Log2,
    BlockInfo::new(
        ids::BLOCK_ID_LOG2,
        "log2",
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
    1,
    &[(0, "acacia_log"), (1, "dark_oak_log")]
);
