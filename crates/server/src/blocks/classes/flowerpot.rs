// Generated block definition: FlowerPot
define_block_class!(
    FlowerPot,
    BlockInfo::new(
        ids::BLOCK_ID_FLOWER_POT,
        "flower_pot",
        0.0,
        0.0,
        true,
        false,
        true,
        false,
        true,
        0,
        0,
        BlockMaterial::Other,
        BlockTool::None,
        &[],
        DEFAULT_FRICTION_FACTOR,
        false
    ),
    DropRule::Fixed {
        item_id: ITEM_FLOWER_POT,
        damage: 0,
        count: 1
    }
);
