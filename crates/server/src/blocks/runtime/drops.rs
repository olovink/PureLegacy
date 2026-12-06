#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropRule {
    SelfDrop,
    None,
    Fixed {
        item_id: i32,
        damage: i16,
        count: u8,
    },
    PreserveMetadata {
        item_id: i32,
        metadata_mask: u8,
        count: u8,
    },
    RandomCount {
        item_id: i32,
        damage: i16,
        min_count: u8,
        max_count: u8,
    },
    Leaves {
        sapling_item_id: i32,
        sapling_meta_offset: u8,
        apple_drop_chance: Option<u32>,
    },
}

pub(super) fn apply_drop_rule(rule: DropRule, properties: BlockInfo, meta: u8) -> Vec<Item> {
    if !properties.is_breakable() {
        return Vec::new();
    }

    let drop = match rule {
        DropRule::None => return Vec::new(),
        DropRule::SelfDrop => Item::new(properties.id as i32, meta as i16, 1),
        DropRule::Fixed {
            item_id,
            damage,
            count,
        } => Item::new(item_id, damage, count),
        DropRule::PreserveMetadata {
            item_id,
            metadata_mask,
            count,
        } => Item::new(item_id, (meta & metadata_mask) as i16, count),
        DropRule::RandomCount {
            item_id,
            damage,
            min_count,
            max_count,
        } => Item::new(
            item_id,
            damage,
            rand::thread_rng().gen_range(min_count..=max_count) as u8,
        ),
        DropRule::Leaves { .. } => return Vec::new(),
    };
    vec![drop]
}

pub(super) fn apply_drop_rule_with_tool(
    rule: DropRule,
    properties: BlockInfo,
    meta: u8,
    tool: &Item,
) -> Vec<Item> {
    if !properties.is_breakable() {
        return Vec::new();
    }

    if let DropRule::Leaves {
        sapling_item_id,
        sapling_meta_offset,
        apple_drop_chance,
    } = rule
    {
        if tool.id == SHEARS_ITEM_ID {
            return vec![Item::new(
                properties.id as i32,
                (meta & LOW_TWO_METADATA_BITS_MASK) as i16,
                SINGLE_ITEM_DROP_COUNT,
            )];
        }

        let mut rng = rand::thread_rng();
        let mut drops = Vec::with_capacity(MAX_LEAF_DROP_TYPES);
        if rng.gen_range(0..LEAF_SAPLING_DROP_CHANCE) == 0 {
            drops.push(Item::new(
                sapling_item_id,
                (meta & LOW_TWO_METADATA_BITS_MASK) as i16 + sapling_meta_offset as i16,
                SINGLE_ITEM_DROP_COUNT,
            ));
        }
        if (meta & LOW_TWO_METADATA_BITS_MASK) == 0
            && apple_drop_chance.is_some_and(|chance| rng.gen_range(0..chance) == 0)
        {
            drops.push(Item::new(ITEM_APPLE, 0, SINGLE_ITEM_DROP_COUNT));
        }
        return drops;
    }

    if properties.can_harvest_with(tool) {
        apply_drop_rule(rule, properties, meta)
    } else {
        Vec::new()
    }
}

