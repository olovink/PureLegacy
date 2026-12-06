// Generated block definition: Wool
define_block_class!(
    Wool,
    BlockInfo::new(
        ids::BLOCK_ID_WOOL,
        "wool",
        0.8,
        0.8,
        true,
        true,
        false,
        false,
        true,
        0,
        15,
        BlockMaterial::Wool,
        BlockTool::None,
        &[],
        DEFAULT_FRICTION_FACTOR,
        false
    ),
    DropRule::SelfDrop,
    15,
    &[
        (0, "white_wool"),
        (1, "orange_wool"),
        (2, "magenta_wool"),
        (3, "light_blue_wool"),
        (4, "yellow_wool"),
        (5, "lime_wool"),
        (6, "pink_wool"),
        (7, "gray_wool"),
        (8, "light_gray_wool"),
        (9, "cyan_wool"),
        (10, "purple_wool"),
        (11, "blue_wool"),
        (12, "brown_wool"),
        (13, "green_wool"),
        (14, "red_wool"),
        (15, "black_wool")
    ]
);
