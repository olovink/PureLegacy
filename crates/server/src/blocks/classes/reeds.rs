// Generated block definition: Reeds
define_block_class!(
    Reeds,
    BlockInfo::new(
        ids::BLOCK_ID_REEDS,
        "reeds",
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
    DropRule::Fixed {
        item_id: ITEM_SUGAR_CANE,
        damage: 0,
        count: 1
    }
);
