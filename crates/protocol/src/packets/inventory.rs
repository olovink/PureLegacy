//! Containers, crafting, inventory actions and trades.

use crate::ids;
use crate::reader::{Reader, Result};
use crate::types::Item;
use crate::writer::Writer;

pub fn container_set_content(
    window_id: u8,
    entity_id: i64,
    slots: &[Item],
    hotbar: &[i32],
) -> Vec<u8> {
    let mut w = Writer::with_id(ids::CONTAINER_SET_CONTENT);
    // LiteCore 1.1.5 ContainerSetContentPacket layout.
    w.uvarint(window_id as u32);
    w.varint(entity_id as i32); // targetEid (putEntityId = putVarInt)
    w.uvarint(slots.len() as u32);
    for s in slots {
        s.write(&mut w);
    }
    if window_id == 0 {
        w.uvarint(hotbar.len() as u32);
        for &h in hotbar {
            w.varint(h);
        }
    } else {
        w.uvarint(0);
    }
    w.into_vec()
}

pub fn container_set_slot(
    window_id: u8,
    slot: i32,
    hotbar_slot: i32,
    item: &Item,
    selected_slot: i32,
) -> Vec<u8> {
    let mut w = Writer::with_id(ids::CONTAINER_SET_SLOT);
    w.u8(window_id);
    w.varint(slot);
    w.varint(hotbar_slot);
    item.write(&mut w);
    w.varint(selected_slot);
    w.into_vec()
}

pub fn container_open(
    window_id: u8,
    window_type: u8,
    x: i32,
    y: i32,
    z: i32,
    entity_unique_id: i64,
) -> Vec<u8> {
    let mut w = Writer::with_id(ids::CONTAINER_OPEN);
    w.u8(window_id);
    w.u8(window_type);
    w.block_pos(x, y, z);
    w.varlong(entity_unique_id);
    w.into_vec()
}

pub fn container_close(window_id: u8) -> Vec<u8> {
    let mut w = Writer::with_id(ids::CONTAINER_CLOSE);
    w.u8(window_id);
    w.into_vec()
}

pub fn crafting_data() -> Vec<u8> {
    // The small vanilla starter set is enough for the first progression
    // loop and, unlike an empty recipe table, lets 1.1.x clients open the
    // crafting screen with usable recipes.
    let recipes = [
        CraftingRecipe::Shapeless {
            input: vec![Item::new(17, 0, 1)],
            output: vec![Item::new(5, 0, 4)],
            uuid: *b"pl-log-recipe-01",
        },
        CraftingRecipe::Shapeless {
            input: vec![Item::new(5, 0, 2)],
            output: vec![Item::new(280, 0, 4)],
            uuid: *b"pl-stk-recipe-01",
        },
        CraftingRecipe::Shaped {
            width: 2,
            height: 2,
            input: vec![Item::new(5, 0, 1); 4],
            output: vec![Item::new(58, 0, 1)],
            uuid: *b"purelegacy-wb-01",
        },
    ];
    crafting_data_full(&recipes, true)
}

#[derive(Debug, Clone)]
pub struct PlayerActionInput {
    pub entity_runtime_id: u64,
    pub action: i32,
    pub position: (i32, i32, i32),
    pub face: i32,
}

pub fn parse_player_action(payload: &[u8]) -> Result<PlayerActionInput> {
    let mut r = Reader::new(payload);
    let entity_runtime_id = r.uvarlong()?;
    let action = r.varint()?;
    let (x, y, z) = r.block_pos()?;
    let face = r.varint().unwrap_or(0);
    Ok(PlayerActionInput {
        entity_runtime_id,
        action,
        position: (x, y, z),
        face,
    })
}

pub fn parse_remove_block(payload: &[u8]) -> Result<(i32, i32, i32)> {
    let mut r = Reader::new(payload);
    r.block_pos()
}

#[derive(Debug, Clone)]
pub struct UseItemInput {
    pub position: (i32, i32, i32),
    pub block_id: i32,
    pub face: i32,
    pub click: (f32, f32, f32),
    pub player: (f32, f32, f32),
    pub item: Item,
}

pub fn parse_use_item(payload: &[u8]) -> Result<UseItemInput> {
    let mut r = Reader::new(payload);
    let (x, y, z) = r.block_pos()?;
    let block_id = r.varint()?;
    let face = r.varint()?;
    let click = r.vec3f()?;
    let player = r.vec3f()?;
    let _slot = r.varint().ok();
    let item = Item::read(&mut r).unwrap_or(Item::AIR);
    Ok(UseItemInput {
        position: (x, y, z),
        block_id,
        face,
        click,
        player,
        item,
    })
}

#[derive(Debug, Clone)]
pub struct ContainerCloseInput {
    pub window_id: u8,
}

pub fn parse_container_close(payload: &[u8]) -> Result<ContainerCloseInput> {
    let mut r = Reader::new(payload);
    Ok(ContainerCloseInput { window_id: r.u8()? })
}

#[derive(Debug, Clone)]
pub struct ContainerSetSlotInput {
    pub window_id: u8,
    pub slot: i32,
    pub hotbar_slot: i32,
    pub item: Item,
    pub selected_slot: i32,
}

pub fn parse_container_set_slot(payload: &[u8]) -> Result<ContainerSetSlotInput> {
    let mut r = Reader::new(payload);
    Ok(ContainerSetSlotInput {
        window_id: r.u8()?,
        slot: r.varint()?,
        hotbar_slot: r.varint()?,
        item: Item::read(&mut r)?,
        selected_slot: r.varint().unwrap_or(0),
    })
}

#[derive(Debug, Clone, Copy)]
pub struct ItemFrameDropItemInput {
    pub position: (i32, i32, i32),
}

pub fn parse_item_frame_drop_item(payload: &[u8]) -> Result<ItemFrameDropItemInput> {
    let mut r = Reader::new(payload);
    Ok(ItemFrameDropItemInput {
        position: r.block_pos()?,
    })
}

#[derive(Debug, Clone)]
pub struct CraftingEventInput {
    pub window_id: u8,
    pub recipe_type: i32,
    pub recipe_id: i32,
    pub uuid: [u8; 16],
    pub input: Vec<Item>,
    pub output: Vec<Item>,
}

pub fn parse_crafting_event(payload: &[u8]) -> Result<CraftingEventInput> {
    let mut r = Reader::new(payload);
    let window_id = r.u8()?;
    let recipe_type = r.varint()?;
    // MCPE 1.1.5 CraftingEvent id is a UUID (16 bytes)
    let uuid = r.uuid_wire()?;
    let input_count = r.uvarint()? as usize;
    let mut input = Vec::new();
    for _ in 0..input_count.min(128) {
        input.push(Item::read(&mut r)?);
    }
    let output_count = r.uvarint()? as usize;
    let mut output = Vec::new();
    for _ in 0..output_count.min(128) {
        output.push(Item::read(&mut r)?);
    }
    Ok(CraftingEventInput {
        window_id,
        recipe_type,
        recipe_id: 0,
        uuid,
        input,
        output,
    })
}

#[derive(Debug, Clone)]
pub struct PurchaseReceiptInput {
    pub receipts: Vec<String>,
}

pub fn parse_purchase_receipt(payload: &[u8]) -> Result<PurchaseReceiptInput> {
    let mut r = Reader::new(payload);
    let n = r.uvarint()? as usize;
    let mut entries = Vec::new();
    for _ in 0..n.min(32) {
        entries.push(r.string()?);
    }
    Ok(PurchaseReceiptInput { receipts: entries })
}

#[derive(Debug, Clone)]
pub struct InventoryActionInput {
    pub action_id: u32,
    pub item: Item,
    pub enchantment_id: i32,
    pub enchantment_level: i32,
}

pub fn parse_inventory_action(payload: &[u8]) -> Result<InventoryActionInput> {
    let mut r = Reader::new(payload);
    Ok(InventoryActionInput {
        action_id: r.uvarint()?,
        item: Item::read(&mut r)?,
        enchantment_id: r.varint().unwrap_or(0),
        enchantment_level: r.varint().unwrap_or(0),
    })
}

/// `ContainerSetDataPacket` (0x33).
pub fn container_set_data(window_id: u8, property: i32, value: i32) -> Vec<u8> {
    let mut w = Writer::with_id(ids::CONTAINER_SET_DATA);
    w.u8(window_id);
    w.varint(property);
    w.varint(value);
    w.into_vec()
}

pub fn parse_container_set_data(payload: &[u8]) -> Result<(u8, i32, i32)> {
    let mut r = Reader::new(payload);
    let window_id = r.u8()?;
    let property = r.varint()?;
    let value = r.varint()?;
    Ok((window_id, property, value))
}

/// `ReplaceItemInSlotPacket` (0x48).
pub fn replace_item_in_slot(item: &Item) -> Vec<u8> {
    let mut w = Writer::with_id(ids::REPLACE_ITEM_IN_SLOT);
    item.write(&mut w);
    w.into_vec()
}

// ---- GameRulesChanged (0x49) --------------------------------------------

/// `AddItemPacket` (0x4b).
pub fn add_item(item: &Item) -> Vec<u8> {
    let mut w = Writer::with_id(ids::ADD_ITEM);
    item.write(&mut w);
    w.into_vec()
}

// ---- BossEvent (0x4c) ----------------------------------------------------

/// Parameters for [`update_trade`].
#[derive(Debug, Clone, Copy)]
pub struct UpdateTradeInput<'a> {
    pub window_id: u8,
    pub window_type: u8,
    pub varint1: i32,
    pub varint2: i32,
    pub is_willing: bool,
    pub trader_eid: i64,
    pub player_eid: i64,
    pub display_name: &'a str,
    pub offers: &'a [u8],
}

/// `UpdateTradePacket` (0x51). `offers` is raw NBT trade-list payload appended verbatim.
pub fn update_trade(input: UpdateTradeInput<'_>) -> Vec<u8> {
    let UpdateTradeInput {
        window_id,
        window_type,
        varint1,
        varint2,
        is_willing,
        trader_eid,
        player_eid,
        display_name,
        offers,
    } = input;
    let mut w = Writer::with_id(ids::UPDATE_TRADE);
    w.u8(window_id);
    w.u8(window_type);
    w.varint(varint1);
    w.varint(varint2);
    w.bool(is_willing);
    w.varlong(trader_eid);
    w.varlong(player_eid);
    w.string(display_name);
    w.bytes(offers);
    w.into_vec()
}

/// `UpdateEquipPacket` (0x52). `namedtag` is raw NBT payload appended verbatim.
pub fn update_equip(
    window_id: u8,
    window_type: u8,
    window_slot_count: i32,
    entity_unique_id: i64,
    namedtag: &[u8],
) -> Vec<u8> {
    let mut w = Writer::with_id(ids::UPDATE_EQUIP);
    w.u8(window_id);
    w.u8(window_type);
    w.varint(window_slot_count);
    w.varlong(entity_unique_id);
    w.bytes(namedtag);
    w.into_vec()
}

pub const CRAFTING_ENTRY_SHAPELESS: i32 = 0;

pub const CRAFTING_ENTRY_SHAPED: i32 = 1;

pub const CRAFTING_ENTRY_FURNACE: i32 = 2;

pub const CRAFTING_ENTRY_FURNACE_DATA: i32 = 3;

pub const CRAFTING_ENTRY_MULTI: i32 = 4;

pub const CRAFTING_ENTRY_SHULKER_BOX: i32 = 5;

/// One `CraftingData` recipe entry.
#[derive(Debug, Clone, PartialEq)]
pub enum CraftingRecipe {
    /// type 0. `output` usually has one result; count is written on the wire.
    Shapeless {
        input: Vec<Item>,
        output: Vec<Item>,
        uuid: [u8; 16],
    },
    /// type 1. `input` length must equal `width * height`.
    Shaped {
        width: i32,
        height: i32,
        input: Vec<Item>,
        output: Vec<Item>,
        uuid: [u8; 16],
    },
    /// type 2. Furnace recipe without input damage.
    Furnace { input_id: i32, output: Item },
    /// type 3. Furnace recipe with input damage.
    FurnaceData {
        input_id: i32,
        input_damage: i32,
        output: Item,
    },
    /// type 4. Multi recipe (UUID only).
    Multi { uuid: [u8; 16] },
    /// type 5. Shulker-box recipe (same body as shapeless).
    ShulkerBox {
        input: Vec<Item>,
        output: Vec<Item>,
        uuid: [u8; 16],
    },
}

/// `CraftingDataPacket` (0x35), full layout: `recipeCount`, entries, `cleanRecipes`.
pub fn crafting_data_full(entries: &[CraftingRecipe], clean_recipes: bool) -> Vec<u8> {
    let mut w = Writer::with_id(ids::CRAFTING_DATA);
    w.uvarint(entries.len() as u32);
    for e in entries {
        match e {
            CraftingRecipe::Shapeless {
                input,
                output,
                uuid,
            } => {
                w.varint(CRAFTING_ENTRY_SHAPELESS);
                write_shapeless_body(&mut w, input, output, uuid);
            }
            CraftingRecipe::Shaped {
                width,
                height,
                input,
                output,
                uuid,
            } => {
                w.varint(CRAFTING_ENTRY_SHAPED);
                w.varint(*width);
                w.varint(*height);
                for item in input {
                    item.write(&mut w);
                }
                write_output(&mut w, output);
                w.uuid_wire(uuid);
            }
            CraftingRecipe::Furnace { input_id, output } => {
                w.varint(CRAFTING_ENTRY_FURNACE);
                w.varint(*input_id);
                output.write(&mut w);
            }
            CraftingRecipe::FurnaceData {
                input_id,
                input_damage,
                output,
            } => {
                w.varint(CRAFTING_ENTRY_FURNACE_DATA);
                w.varint(*input_id);
                w.varint(*input_damage);
                output.write(&mut w);
            }
            CraftingRecipe::Multi { uuid } => {
                w.varint(CRAFTING_ENTRY_MULTI);
                w.uuid_wire(uuid);
            }
            CraftingRecipe::ShulkerBox {
                input,
                output,
                uuid,
            } => {
                w.varint(CRAFTING_ENTRY_SHULKER_BOX);
                write_shapeless_body(&mut w, input, output, uuid);
            }
        }
    }
    w.bool(clean_recipes);
    w.into_vec()
}

fn write_shapeless_body(w: &mut Writer, input: &[Item], output: &[Item], uuid: &[u8; 16]) {
    w.uvarint(input.len() as u32);
    for item in input {
        item.write(w);
    }
    write_output(w, output);
    w.uuid_wire(uuid);
}

fn write_output(w: &mut Writer, output: &[Item]) {
    w.uvarint(output.len() as u32);
    for item in output {
        item.write(w);
    }
}

/// `CraftingDataPacket` (0x35) parser (full layout).
pub fn parse_crafting_data(payload: &[u8]) -> Result<(Vec<CraftingRecipe>, bool)> {
    let mut r = Reader::new(payload);
    let count = r.uvarint()? as usize;
    let mut entries = Vec::with_capacity(count.min(1024));
    for _ in 0..count {
        let entry_type = r.varint()?;
        match entry_type {
            CRAFTING_ENTRY_SHAPELESS | CRAFTING_ENTRY_SHULKER_BOX => {
                let input = read_item_list(&mut r)?;
                let output = read_item_list(&mut r)?;
                let uuid = r.uuid_wire()?;
                if entry_type == CRAFTING_ENTRY_SHAPELESS {
                    entries.push(CraftingRecipe::Shapeless {
                        input,
                        output,
                        uuid,
                    });
                } else {
                    entries.push(CraftingRecipe::ShulkerBox {
                        input,
                        output,
                        uuid,
                    });
                }
            }
            CRAFTING_ENTRY_SHAPED => {
                let width = r.varint()?;
                let height = r.varint()?;
                let cells = (width.max(0) as usize).saturating_mul(height.max(0) as usize);
                let mut input = Vec::with_capacity(cells.min(4096));
                for _ in 0..cells {
                    input.push(Item::read(&mut r)?);
                }
                let output = read_item_list(&mut r)?;
                let uuid = r.uuid_wire()?;
                entries.push(CraftingRecipe::Shaped {
                    width,
                    height,
                    input,
                    output,
                    uuid,
                });
            }
            CRAFTING_ENTRY_FURNACE => {
                let input_id = r.varint()?;
                let output = Item::read(&mut r)?;
                entries.push(CraftingRecipe::Furnace { input_id, output });
            }
            CRAFTING_ENTRY_FURNACE_DATA => {
                let input_id = r.varint()?;
                let input_damage = r.varint()?;
                let output = Item::read(&mut r)?;
                entries.push(CraftingRecipe::FurnaceData {
                    input_id,
                    input_damage,
                    output,
                });
            }
            CRAFTING_ENTRY_MULTI => {
                let uuid = r.uuid_wire()?;
                entries.push(CraftingRecipe::Multi { uuid });
            }
            _ => {
                return Err(crate::reader::ProtoError::Msg(format!(
                    "unknown crafting recipe type {entry_type}"
                )))
            }
        }
    }
    let clean_recipes = r.bool()?;
    Ok((entries, clean_recipes))
}

fn read_item_list(r: &mut Reader<'_>) -> Result<Vec<Item>> {
    let count = r.uvarint()? as usize;
    let mut items = Vec::with_capacity(count.min(4096));
    for _ in 0..count {
        items.push(Item::read(r)?);
    }
    Ok(items)
}

// ============================================================================
// InventoryAction (0x2f, legacy S->C).
// Reference: PocketMine-MP 1.6.2 `InventoryActionPacket`.
// ============================================================================

pub const INVENTORY_ACTION_GIVE_ITEM: u32 = 0;

pub const INVENTORY_ACTION_ENCHANT_ITEM: u32 = 2;

/// `InventoryActionPacket` (0x2f) builder.
pub fn inventory_action(
    action_id: u32,
    item: &Item,
    enchantment_id: i32,
    enchantment_level: i32,
) -> Vec<u8> {
    let mut w = Writer::with_id(ids::INVENTORY_ACTION);
    w.uvarint(action_id);
    item.write(&mut w);
    w.varint(enchantment_id);
    w.varint(enchantment_level);
    w.into_vec()
}
