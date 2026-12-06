// Generated block definition: QuartzOre
define_block_class!(
    QuartzOre,
    BlockInfo::new(
        ids::BLOCK_ID_QUARTZ_ORE,
        "quartz_ore",
        3.0,
        3.0,
        true,
        true,
        false,
        false,
        true,
        0,
        15,
        BlockMaterial::Rock,
        BlockTool::Pickaxe,
        &[257, 270, 274, 278, 285],
        DEFAULT_FRICTION_FACTOR,
        false
    ),
    DropRule::Fixed {
        item_id: ITEM_QUARTZ,
        damage: 0,
        count: 1
    }
);
