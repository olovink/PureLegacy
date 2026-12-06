// Generated block definition: Farmland
define_block_class!(
    Farmland,
    BlockInfo::new(
        ids::BLOCK_ID_FARMLAND,
        "farmland",
        0.6,
        0.6,
        true,
        false,
        true,
        false,
        true,
        0,
        0,
        BlockMaterial::Dirt,
        BlockTool::None,
        &[],
        DEFAULT_FRICTION_FACTOR,
        false
    ),
    DropRule::Fixed {
        item_id: ITEM_DIRT,
        damage: 0,
        count: 1
    }
);
