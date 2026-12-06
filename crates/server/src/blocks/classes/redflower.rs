// Generated block definition: RedFlower
define_block_class!(
    RedFlower,
    BlockInfo::new(
        ids::BLOCK_ID_RED_FLOWER,
        "red_flower",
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
    7,
    &[
        (0, "poppy"),
        (1, "blue_orchid"),
        (2, "allium"),
        (3, "azure_bluet"),
        (4, "red_tulip"),
        (5, "orange_tulip"),
        (6, "white_tulip"),
        (7, "pink_tulip"),
        (8, "oxeye_daisy")
    ]
);
