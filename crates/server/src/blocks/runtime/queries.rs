/// Returns the concrete class registered for a legacy block ID.
#[inline]
pub fn block_class(id: u8) -> &'static dyn BlockClass {
    BLOCK_CLASSES[id as usize]
}

#[inline]
pub fn block_info(id: u8) -> BlockInfo {
    BLOCK_INFO[id as usize]
}

#[inline]
pub fn block_info_with_meta(id: u8, meta: u8) -> BlockInfo {
    block_class(id).properties_for_meta(meta)
}

#[inline]
pub fn block_name(id: u8, meta: u8) -> &'static str {
    block_class(id).name_for_meta(meta)
}

/// Whether `(id, meta)` is a state the 1.1.5 registry can represent.
///
/// Blocks with named metadata variants must use one of them. Extra bits
/// outside the mask are allowed only for blocks that use them as orientation
/// (log axis, double-plant upper half).
pub fn is_valid_state(id: u8, meta: u8) -> bool {
    let class = block_class(id);
    let names = class.meta_names();
    if names.is_empty() {
        return true;
    }
    let mask = class.meta_mask();
    let base = meta & mask;
    if base != 0 && !names.iter().any(|(m, _)| *m == base) {
        return false;
    }
    let extra = meta & !mask;
    extra == 0
        || matches!(
            class.name(),
            "log" | "log2" | "leaves" | "leaves2" | "double_plant"
        )
}

#[inline]
pub fn hardness(id: u8) -> f32 {
    BLOCK_INFO[id as usize].hardness
}

#[inline]
pub fn is_breakable(id: u8) -> bool {
    BLOCK_INFO[id as usize].is_breakable()
}

#[inline]
pub fn is_replaceable(id: u8) -> bool {
    BLOCK_INFO[id as usize].is_replaceable()
}

#[inline]
pub fn can_be_placed(id: u8) -> bool {
    BLOCK_INFO[id as usize].can_be_placed()
}

#[inline]
pub fn break_time(id: u8, _meta: u8, item: &Item) -> f32 {
    BLOCK_INFO[id as usize].break_time(item)
}

#[inline]
pub fn break_time_ticks(id: u8, _meta: u8, item: &Item) -> u32 {
    BLOCK_INFO[id as usize]
        .break_time_ticks(item)
        .max(MIN_PLAYER_BREAK_TIME_TICKS)
}

#[inline]
pub fn drops(id: u8, meta: u8) -> Vec<Item> {
    block_class(id).drops(meta)
}

#[inline]
pub fn drops_with_tool(id: u8, meta: u8, tool: &Item) -> Vec<Item> {
    block_class(id).drops_with_tool(meta, tool)
}

