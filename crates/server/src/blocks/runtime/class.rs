pub trait BlockClass: Sync {
    fn properties(&self) -> BlockInfo;

    fn name_for_meta(&self, _meta: u8) -> &'static str {
        self.properties().name
    }

    /// Named metadata variants of this block (e.g. all wool colours).
    fn meta_names(&self) -> &'static [(u8, &'static str)] {
        &[]
    }

    /// Mask selecting the metadata bits that carry a named variant.
    fn meta_mask(&self) -> u8 {
        0
    }

    fn properties_for_meta(&self, meta: u8) -> BlockInfo {
        let mut properties = self.properties();
        properties.name = self.name_for_meta(meta);
        properties
    }

    fn id(&self) -> u8 {
        self.properties().id
    }

    fn name(&self) -> &'static str {
        self.properties().name
    }

    fn hardness(&self) -> f32 {
        self.properties().hardness
    }

    fn blast_resistance(&self) -> f32 {
        self.properties().blast_resistance
    }

    fn is_diggable(&self) -> bool {
        self.properties().diggable
    }

    fn is_breakable(&self) -> bool {
        self.properties().is_breakable()
    }

    fn can_be_broken_with(&self, item: &Item) -> bool {
        self.properties().can_be_broken_with(item)
    }

    fn can_be_broken_with_meta(&self, meta: u8, item: &Item) -> bool {
        self.properties_for_meta(meta).can_be_broken_with(item)
    }

    fn can_harvest_with(&self, item: &Item) -> bool {
        self.properties().can_harvest_with(item)
    }

    fn can_harvest_with_meta(&self, meta: u8, item: &Item) -> bool {
        self.properties_for_meta(meta).can_harvest_with(item)
    }

    fn break_time(&self, item: &Item) -> f32 {
        self.properties().break_time(item)
    }

    fn break_time_for_meta(&self, meta: u8, item: &Item) -> f32 {
        self.properties_for_meta(meta).break_time(item)
    }

    fn break_time_ticks(&self, item: &Item) -> u32 {
        self.properties().break_time_ticks(item)
    }

    fn break_time_ticks_for_meta(&self, meta: u8, item: &Item) -> u32 {
        self.properties_for_meta(meta).break_time_ticks(item)
    }

    fn is_air(&self) -> bool {
        self.properties().is_air()
    }

    fn is_replaceable(&self) -> bool {
        self.properties().is_replaceable()
    }

    fn can_be_placed(&self) -> bool {
        self.properties().can_be_placed()
    }

    fn is_solid(&self) -> bool {
        self.properties().is_solid()
    }

    fn is_transparent(&self) -> bool {
        self.properties().is_transparent()
    }

    fn light_level(&self) -> u8 {
        self.properties().light_level
    }

    fn light_filter(&self) -> u8 {
        self.properties().light_filter
    }

    fn material(&self) -> BlockMaterial {
        self.properties().material
    }

    fn tool_type(&self) -> BlockTool {
        self.properties().tool_type
    }

    fn material_speed(&self, item_id: i32) -> f32 {
        self.properties().material_speed(item_id)
    }

    fn friction_factor(&self) -> f32 {
        self.properties().friction_factor
    }

    fn ticks_randomly(&self) -> bool {
        self.properties().ticks_randomly
    }

    /// Items dropped by this block class. Blocks with special drops override
    /// the class rule generated in `classes.rs`.
    fn drops(&self, meta: u8) -> Vec<Item>;

    fn drops_with_tool(&self, meta: u8, tool: &Item) -> Vec<Item> {
        if self.can_harvest_with(tool) {
            self.drops(meta)
        } else {
            Vec::new()
        }
    }
}

