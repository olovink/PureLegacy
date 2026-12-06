// Generated block definition: LitFurnace
define_block_class!(
    LitFurnace,
    BlockInfo::new(
        ids::BLOCK_ID_LIT_FURNACE,
        "lit_furnace",
        3.5,
        3.5,
        true,
        false,
        true,
        false,
        true,
        13,
        15,
        BlockMaterial::Rock,
        BlockTool::Pickaxe,
        &[257, 270, 274, 278, 285],
        DEFAULT_FRICTION_FACTOR,
        false
    ),
    DropRule::Fixed {
        item_id: ITEM_FURNACE,
        damage: 0,
        count: 1
    }
);
