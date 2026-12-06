// Generated block definition: LitRedstoneOre
define_block_class!(
    LitRedstoneOre,
    BlockInfo::new(
        ids::BLOCK_ID_LIT_REDSTONE_ORE,
        "lit_redstone_ore",
        3.0,
        3.0,
        true,
        false,
        true,
        false,
        true,
        9,
        15,
        BlockMaterial::Rock,
        BlockTool::Pickaxe,
        &[257, 278],
        DEFAULT_FRICTION_FACTOR,
        false
    ),
    DropRule::RandomCount {
        item_id: ITEM_REDSTONE_DUST,
        damage: 0,
        min_count: MIN_REDSTONE_DROPS,
        max_count: MAX_REDSTONE_DROPS
    }
);
