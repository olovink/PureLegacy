// Generated block definition: CoalOre
define_block_class!(
    CoalOre,
    BlockInfo::new(
        ids::BLOCK_ID_COAL_ORE,
        "coal_ore",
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
        item_id: ITEM_COAL,
        damage: 0,
        count: 1
    }
);
