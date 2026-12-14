
    fn tool(id: i32) -> Item {
        Item::new(id, 0, 1)
    }

    #[test]
    fn registry_covers_all_256_legacy_ids() {
        for id in 0..=255u8 {
            let info = block_info(id);
            assert_eq!(info.id, id, "id mismatch for {id}");
            assert!(!info.name.is_empty(), "empty name for {id}");
            assert!(
                info.hardness == UNBREAKABLE_HARDNESS || info.hardness.is_finite(),
                "bad hardness for {id}"
            );
            assert!(info.friction_factor.is_finite());
        }
        // PMMP 1.1.5 leaves 253/254 unassigned; 255 is structure_block.
        assert_eq!(block_info(253).name, "unknown");
        assert_eq!(block_info(254).name, "unknown");
        assert!(!block_info(253).is_breakable());
        assert_eq!(block_info(255).name, "structure_block");
    }

    #[test]
    fn emissive_blocks_match_vanilla_light_levels() {
        use crate::blocks::ids::*;
        // Emitters.
        assert_eq!(block_info(GLOWSTONE).light_level, 15);
        assert_eq!(block_info(TORCH).light_level, 14);
        assert_eq!(block_info(LAVA).light_level, 15);
        assert_eq!(block_info(FIRE).light_level, 15);
        assert_eq!(block_info(LIT_PUMPKIN).light_level, 15);
        assert_eq!(block_info(SEA_LANTERN).light_level, 15);
        assert_eq!(block_info(BEACON).light_level, 15);
        assert_eq!(block_info(END_PORTAL).light_level, 15);
        assert_eq!(block_info(END_GATEWAY).light_level, 15);
        assert_eq!(block_info(LIT_REDSTONE_LAMP).light_level, 15);
        assert_eq!(block_info(LIT_FURNACE).light_level, 13);
        assert_eq!(block_info(LIT_REDSTONE_ORE).light_level, 9);
        assert_eq!(block_info(REDSTONE_TORCH).light_level, 7);
        assert_eq!(block_info(PORTAL).light_level, 11);
        assert_eq!(block_info(END_ROD).light_level, 14);
        assert_eq!(block_info(MAGMA).light_level, 3);
        assert_eq!(block_info(ENDER_CHEST).light_level, 7);
        // Non-emitters that must stay dark.
        assert_eq!(block_info(FURNACE).light_level, 0);
        assert_eq!(block_info(UNLIT_REDSTONE_TORCH).light_level, 0);
        assert_eq!(block_info(REDSTONE_LAMP).light_level, 0);
        assert_eq!(block_info(REDSTONE_ORE).light_level, 0);
    }

    #[test]
    fn known_blocks_have_expected_metadata() {
        let stone = block_info(1);
        assert_eq!(stone.name, "stone");
        assert_eq!(stone.hardness, 1.5);
        assert_eq!(stone.material, BlockMaterial::Rock);
        assert_eq!(stone.tool_type, BlockTool::Pickaxe);
        assert!(stone.solid && !stone.transparent && stone.diggable);
        assert!(stone.can_be_placed() && !stone.is_replaceable());
        assert_eq!(stone.harvest_tools, &[257, 270, 274, 278, 285]);

        let air = block_info(0);
        assert!(air.is_air() && !air.is_breakable());
        assert!(air.is_replaceable() && air.is_transparent() && !air.is_solid());
        assert!(!air.can_be_placed(), "air cannot be placed");

        let bedrock = block_info(7);
        assert_eq!(bedrock.hardness, -1.0);
        assert!(!bedrock.is_breakable());
    }

    #[test]
    fn double_plant_drops_only_from_the_upper_half() {
        use crate::blocks::ids::DOUBLE_PLANT;
        let shears = tool(359);
        // Lower half never drops, even for flowers.
        assert!(drops_with_tool(DOUBLE_PLANT, 0, &Item::AIR).is_empty());
        assert!(drops_with_tool(DOUBLE_PLANT, 4, &shears).is_empty());
        // Upper flower half drops the matching flower item.
        assert_eq!(
            drops_with_tool(DOUBLE_PLANT, 8 | 4, &Item::AIR),
            vec![Item::new(DOUBLE_PLANT as i32, 4, 1)]
        );
        // Shears keep tall grass/fern; bare hands drop at most seeds.
        assert_eq!(
            drops_with_tool(DOUBLE_PLANT, 8 | 3, &shears),
            vec![Item::new(DOUBLE_PLANT as i32, 3, 1)]
        );
        let bare = drops_with_tool(DOUBLE_PLANT, 8 | 2, &Item::AIR);
        assert!(bare.is_empty() || bare[0].id == 295);
    }

    #[test]
    fn break_time_matches_pocketmine_semantics() {
        let stone = block_info(1); // hardness 1.5
                                   // Bare hand: hardness * 1.5.
        assert_eq!(stone.break_time(&Item::AIR), 2.25);
        // Matching tool divides by tool tier speed.
        assert_eq!(stone.break_time(&tool(274)), 0.5625); // stone pickaxe /4
        assert_eq!(stone.break_time(&tool(270)), 1.125); // wooden pickaxe /2
        assert_eq!(stone.break_time(&tool(285)), 0.1875); // gold pickaxe /12
                                                          // Wrong tool type does not speed up breaking (tier-only PMMP semantics).
        assert_eq!(stone.break_time(&tool(269)), 2.25); // wooden shovel
                                                        // Swords halve break time regardless of block.
        assert_eq!(stone.break_time(&tool(272)), 1.125); // stone sword

        let dirt = block_info(3); // hardness 0.5, no tool type
        assert_eq!(dirt.break_time(&Item::AIR), 0.75);

        let snow = block_info(78); // snow_layer, shovel
        let shovel = tool(269); // wooden shovel, tier speed 2
        assert!((snow.break_time(&shovel) - (0.2 * 1.5 / 2.0)).abs() < 1e-6);

        // Instant-break plants.
        assert_eq!(block_info(31).break_time(&Item::AIR), 0.0); // tallgrass
        assert_eq!(block_info(31).break_time_ticks(&Item::AIR), 0);
    }

    #[test]
    fn break_time_ticks_is_ceil_and_clamped() {
        let stone = block_info(1);
        // 2.25 s * 20 = 45 ticks.
        assert_eq!(stone.break_time_ticks(&Item::AIR), 45);
        // Unbreakables clamp `break_time` to zero; the method emits 0 ticks,
        // the free `break_time_ticks` fn clamps to >=1.
        assert_eq!(block_info(7).break_time(&Item::AIR), 0.0);
        assert_eq!(block_info(7).break_time_ticks(&Item::AIR), 0);
        assert_eq!(break_time_ticks(1, 0, &Item::AIR), 45);
        assert_eq!(break_time_ticks(7, 0, &Item::AIR), 1);
        assert_eq!(break_time_ticks(31, 0, &Item::AIR), 1);
    }

    #[test]
    fn harvest_tools_gate_drops_not_break_time() {
        let stone = block_info(1);
        assert!(!stone.can_harvest_with(&Item::AIR));
        assert!(stone.can_harvest_with(&tool(270))); // wooden pickaxe
        assert!(!stone.can_harvest_with(&tool(269))); // shovel
                                                      // Blocks without explicit harvestTools are harvestable with anything.
        assert!(block_info(3).can_harvest_with(&Item::AIR)); // dirt
                                                             // Unbreakable blocks are never harvestable.
        assert!(!block_info(7).can_harvest_with(&tool(278)));
    }

    #[test]
    fn material_speed_table_is_available_but_not_applied_to_break_time() {
        let stone = block_info(1); // Rock
        assert_eq!(stone.material_speed(274), 4.0); // stone pickaxe on rock
        assert_eq!(stone.material_speed(285), 12.0); // gold pickaxe on rock
        assert_eq!(stone.material_speed(0), 1.0);
        assert_eq!(block_info(3).material_speed(269), 2.0); // dirt + wooden shovel
                                                            // break_time uses tier only.
        assert_eq!(stone.break_time(&tool(274)), 2.25 / 4.0);
    }

    #[test]
    fn tool_info_tiers_and_durability() {
        assert_eq!(ToolInfo::for_item(&Item::AIR), ToolInfo::none());
        assert!(!ToolInfo::none().is_tool());

        let stone_pick = ToolInfo::for_item(&tool(274));
        assert_eq!(stone_pick.kind, ToolKind::Pickaxe);
        assert_eq!(stone_pick.tier, Some(ToolTier::Stone));
        assert_eq!(stone_pick.max_durability(), Some(132));

        assert_eq!(ToolInfo::for_item(&tool(283)).max_durability(), Some(33)); // gold sword
        assert_eq!(ToolInfo::for_item(&tool(276)).max_durability(), Some(1562)); // diamond sword
        assert_eq!(ToolInfo::for_item(&tool(359)).max_durability(), Some(239)); // shears
        assert!(ToolInfo::for_item(&tool(359)).is_shears);
        assert!(ToolInfo::for_item(&tool(267)).is_sword); // iron sword
        assert!(ToolInfo::for_item(&tool(292)).is_tool()); // iron hoe
        assert_eq!(ToolInfo::for_item(&tool(1)).max_durability(), None);
    }

    #[test]
    fn replaceable_and_placeable_blocks() {
        assert!(block_info(9).is_replaceable()); // water
        assert!(block_info(31).is_replaceable()); // tallgrass
        assert!(block_info(78).is_replaceable()); // snow_layer
        assert!(!block_info(1).is_replaceable()); // stone
        assert!(block_info(1).can_be_placed());
    }
