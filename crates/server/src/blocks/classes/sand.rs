// Generated block definition: Sand
define_block_class!(
    Sand,
    BlockInfo::new(
        ids::BLOCK_ID_SAND,
        "sand",
        0.5,
        0.5,
        true,
        true,
        false,
        false,
        true,
        0,
        15,
        BlockMaterial::Dirt,
        BlockTool::None,
        &[],
        DEFAULT_FRICTION_FACTOR,
        false
    ),
    DropRule::SelfDrop,
    1,
    &[(0, "sand"), (1, "red_sand")]
);
