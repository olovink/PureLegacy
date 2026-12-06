// Generated block definition: Tallgrass
define_block_class!(
    Tallgrass,
    BlockInfo::new(
        ids::BLOCK_ID_TALLGRASS,
        "tallgrass",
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
    3,
    &[(0, "dead_shrub"), (1, "grass"), (2, "fern")]
);
