//! Concrete legacy block classes and their PMMP 1.1.x properties.
//! Generated from the project registry; each protocol ID has a distinct type.

use super::{
    ids, BlockClass, BlockInfo, BlockMaterial, BlockTool, DropRule, DEFAULT_FRICTION_FACTOR,
    ITEM_CLAY_BALL, ITEM_COAL, ITEM_COBBLESTONE, ITEM_DIAMOND, ITEM_DIRT, ITEM_EMERALD,
    ITEM_FLOWER_POT, ITEM_FURNACE, ITEM_GLOWSTONE_DUST, ITEM_LAPIS_DYE, ITEM_LOG, ITEM_MELON_SLICE,
    ITEM_QUARTZ, ITEM_REDSTONE_DUST, ITEM_REDSTONE_TORCH, ITEM_SAPLING, ITEM_SNOWBALL,
    ITEM_SUGAR_CANE, LOW_TWO_METADATA_BITS_MASK, MAX_GLOWSTONE_DUST_DROPS, MAX_MELON_SLICE_DROPS,
    MAX_REDSTONE_DROPS, MIN_GLOWSTONE_DUST_DROPS, MIN_MELON_SLICE_DROPS, MIN_REDSTONE_DROPS,
    OAK_LEAF_APPLE_DROP_CHANCE,
};

macro_rules! define_block_class {
    ($class:ident, $properties:expr) => {
        define_block_class!($class, $properties, DropRule::SelfDrop, 0, &[]);
    };
    ($class:ident, $properties:expr, $drop_rule:expr) => {
        define_block_class!($class, $properties, $drop_rule, 0, &[]);
    };
    ($class:ident, $properties:expr, $drop_rule:expr, $meta_mask:expr, $meta_names:expr) => {
        #[derive(Clone, Copy, Debug, Default)]
        pub struct $class;

        impl $class {
            pub const PROPERTIES: BlockInfo = $properties;
            pub const DROP_RULE: DropRule = $drop_rule;
            pub const META_MASK: u8 = $meta_mask;
            pub const META_NAMES: &'static [(u8, &'static str)] = $meta_names;

            pub fn properties(&self) -> BlockInfo {
                Self::PROPERTIES
            }

            pub fn properties_for_meta(&self, meta: u8) -> BlockInfo {
                <Self as BlockClass>::properties_for_meta(self, meta)
            }

            pub fn id(&self) -> u8 {
                Self::PROPERTIES.id
            }

            pub fn name(&self) -> &'static str {
                Self::PROPERTIES.name
            }

            pub fn name_for_meta(&self, meta: u8) -> &'static str {
                <Self as BlockClass>::name_for_meta(self, meta)
            }

            pub fn hardness(&self) -> f32 {
                Self::PROPERTIES.hardness
            }

            pub fn blast_resistance(&self) -> f32 {
                Self::PROPERTIES.blast_resistance
            }

            pub fn is_diggable(&self) -> bool {
                Self::PROPERTIES.diggable
            }

            pub fn is_breakable(&self) -> bool {
                <Self as BlockClass>::is_breakable(self)
            }

            pub fn can_be_broken_with(&self, item: &protocol::types::Item) -> bool {
                <Self as BlockClass>::can_be_broken_with(self, item)
            }

            pub fn can_be_broken_with_meta(&self, meta: u8, item: &protocol::types::Item) -> bool {
                <Self as BlockClass>::can_be_broken_with_meta(self, meta, item)
            }

            pub fn can_harvest_with(&self, item: &protocol::types::Item) -> bool {
                <Self as BlockClass>::can_harvest_with(self, item)
            }

            pub fn can_harvest_with_meta(&self, meta: u8, item: &protocol::types::Item) -> bool {
                <Self as BlockClass>::can_harvest_with_meta(self, meta, item)
            }

            pub fn break_time(&self, item: &protocol::types::Item) -> f32 {
                <Self as BlockClass>::break_time(self, item)
            }

            pub fn break_time_for_meta(&self, meta: u8, item: &protocol::types::Item) -> f32 {
                <Self as BlockClass>::break_time_for_meta(self, meta, item)
            }

            pub fn break_time_ticks(&self, item: &protocol::types::Item) -> u32 {
                <Self as BlockClass>::break_time_ticks(self, item)
            }

            pub fn break_time_ticks_for_meta(&self, meta: u8, item: &protocol::types::Item) -> u32 {
                <Self as BlockClass>::break_time_ticks_for_meta(self, meta, item)
            }

            pub fn is_air(&self) -> bool {
                Self::PROPERTIES.is_air()
            }

            pub fn is_replaceable(&self) -> bool {
                Self::PROPERTIES.is_replaceable()
            }

            pub fn can_be_placed(&self) -> bool {
                Self::PROPERTIES.can_be_placed()
            }

            pub fn is_solid(&self) -> bool {
                Self::PROPERTIES.solid
            }

            pub fn is_transparent(&self) -> bool {
                Self::PROPERTIES.transparent
            }

            pub fn light_level(&self) -> u8 {
                Self::PROPERTIES.light_level
            }

            pub fn light_filter(&self) -> u8 {
                Self::PROPERTIES.light_filter
            }

            pub fn material(&self) -> BlockMaterial {
                Self::PROPERTIES.material
            }

            pub fn tool_type(&self) -> BlockTool {
                Self::PROPERTIES.tool_type
            }

            pub fn material_speed(&self, item_id: i32) -> f32 {
                Self::PROPERTIES.material_speed(item_id)
            }

            pub fn friction_factor(&self) -> f32 {
                Self::PROPERTIES.friction_factor
            }

            pub fn ticks_randomly(&self) -> bool {
                Self::PROPERTIES.ticks_randomly
            }

            pub fn drops(&self, meta: u8) -> Vec<protocol::types::Item> {
                <Self as BlockClass>::drops(self, meta)
            }

            pub fn drops_with_tool(
                &self,
                meta: u8,
                tool: &protocol::types::Item,
            ) -> Vec<protocol::types::Item> {
                <Self as BlockClass>::drops_with_tool(self, meta, tool)
            }
        }

        impl BlockClass for $class {
            fn properties(&self) -> BlockInfo {
                Self::PROPERTIES
            }

            fn meta_names(&self) -> &'static [(u8, &'static str)] {
                Self::META_NAMES
            }

            fn meta_mask(&self) -> u8 {
                Self::META_MASK
            }

            fn name_for_meta(&self, meta: u8) -> &'static str {
                let variant = meta & Self::META_MASK;
                Self::META_NAMES
                    .iter()
                    .find(|(metadata, _)| *metadata == variant)
                    .map(|(_, name)| *name)
                    .unwrap_or(Self::PROPERTIES.name)
            }

            fn drops(&self, meta: u8) -> Vec<protocol::types::Item> {
                super::apply_drop_rule(Self::DROP_RULE, Self::PROPERTIES, meta)
            }

            fn drops_with_tool(
                &self,
                meta: u8,
                tool: &protocol::types::Item,
            ) -> Vec<protocol::types::Item> {
                super::apply_drop_rule_with_tool(Self::DROP_RULE, Self::PROPERTIES, meta, tool)
            }
        }
    };
}

include!("classes/air.rs");
include!("classes/stone.rs");
include!("classes/grass.rs");
include!("classes/dirt.rs");
include!("classes/cobblestone.rs");
include!("classes/planks.rs");
include!("classes/sapling.rs");
include!("classes/bedrock.rs");
include!("classes/flowingwater.rs");
include!("classes/water.rs");
include!("classes/flowinglava.rs");
include!("classes/lava.rs");
include!("classes/sand.rs");
include!("classes/gravel.rs");
include!("classes/goldore.rs");
include!("classes/ironore.rs");
include!("classes/coalore.rs");
include!("classes/log.rs");
include!("classes/leaves.rs");
include!("classes/sponge.rs");
include!("classes/glass.rs");
include!("classes/lapisore.rs");
include!("classes/lapisblock.rs");
include!("classes/dispenser.rs");
include!("classes/sandstone.rs");
include!("classes/noteblock.rs");
include!("classes/bed.rs");
include!("classes/goldenrail.rs");
include!("classes/detectorrail.rs");
include!("classes/stickypiston.rs");
include!("classes/web.rs");
include!("classes/tallgrass.rs");
include!("classes/deadbush.rs");
include!("classes/piston.rs");
include!("classes/pistonhead.rs");
include!("classes/wool.rs");
include!("classes/pistonextension.rs");
include!("classes/yellowflower.rs");
include!("classes/redflower.rs");
include!("classes/brownmushroom.rs");
include!("classes/redmushroom.rs");
include!("classes/goldblock.rs");
include!("classes/ironblock.rs");
include!("classes/doublestoneslab.rs");
include!("classes/stoneslab.rs");
include!("classes/brickblock.rs");
include!("classes/tnt.rs");
include!("classes/bookshelf.rs");
include!("classes/mossycobblestone.rs");
include!("classes/obsidian.rs");
include!("classes/torch.rs");
include!("classes/fire.rs");
include!("classes/mobspawner.rs");
include!("classes/oakstairs.rs");
include!("classes/chest.rs");
include!("classes/redstonewire.rs");
include!("classes/diamondore.rs");
include!("classes/diamondblock.rs");
include!("classes/craftingtable.rs");
include!("classes/wheat.rs");
include!("classes/farmland.rs");
include!("classes/furnace.rs");
include!("classes/litfurnace.rs");
include!("classes/standingsign.rs");
include!("classes/woodendoor.rs");
include!("classes/ladder.rs");
include!("classes/rail.rs");
include!("classes/stonestairs.rs");
include!("classes/wallsign.rs");
include!("classes/lever.rs");
include!("classes/stonepressureplate.rs");
include!("classes/irondoor.rs");
include!("classes/woodenpressureplate.rs");
include!("classes/redstoneore.rs");
include!("classes/litredstoneore.rs");
include!("classes/unlitredstonetorch.rs");
include!("classes/redstonetorch.rs");
include!("classes/stonebutton.rs");
include!("classes/snowlayer.rs");
include!("classes/ice.rs");
include!("classes/snow.rs");
include!("classes/cactus.rs");
include!("classes/clay.rs");
include!("classes/reeds.rs");
include!("classes/jukebox.rs");
include!("classes/fence.rs");
include!("classes/pumpkin.rs");
include!("classes/netherrack.rs");
include!("classes/soulsand.rs");
include!("classes/glowstone.rs");
include!("classes/portal.rs");
include!("classes/litpumpkin.rs");
include!("classes/cake.rs");
include!("classes/unpoweredrepeater.rs");
include!("classes/poweredrepeater.rs");
include!("classes/stainedglass.rs");
include!("classes/trapdoor.rs");
include!("classes/monsteregg.rs");
include!("classes/stonebrick.rs");
include!("classes/brownmushroomblock.rs");
include!("classes/redmushroomblock.rs");
include!("classes/ironbars.rs");
include!("classes/glasspane.rs");
include!("classes/melonblock.rs");
include!("classes/pumpkinstem.rs");
include!("classes/melonstem.rs");
include!("classes/vine.rs");
include!("classes/fencegate.rs");
include!("classes/brickstairs.rs");
include!("classes/stonebrickstairs.rs");
include!("classes/mycelium.rs");
include!("classes/waterlily.rs");
include!("classes/netherbrick.rs");
include!("classes/netherbrickfence.rs");
include!("classes/netherbrickstairs.rs");
include!("classes/netherwart.rs");
include!("classes/enchantingtable.rs");
include!("classes/brewingstand.rs");
include!("classes/cauldron.rs");
include!("classes/endportal.rs");
include!("classes/endportalframe.rs");
include!("classes/endstone.rs");
include!("classes/dragonegg.rs");
include!("classes/redstonelamp.rs");
include!("classes/litredstonelamp.rs");
include!("classes/doublewoodenslab.rs");
include!("classes/woodenslab.rs");
include!("classes/cocoa.rs");
include!("classes/sandstonestairs.rs");
include!("classes/emeraldore.rs");
include!("classes/enderchest.rs");
include!("classes/tripwirehook.rs");
include!("classes/tripwire.rs");
include!("classes/emeraldblock.rs");
include!("classes/sprucestairs.rs");
include!("classes/birchstairs.rs");
include!("classes/junglestairs.rs");
include!("classes/commandblock.rs");
include!("classes/beacon.rs");
include!("classes/cobblestonewall.rs");
include!("classes/flowerpot.rs");
include!("classes/carrots.rs");
include!("classes/potatoes.rs");
include!("classes/woodenbutton.rs");
include!("classes/skull.rs");
include!("classes/anvil.rs");
include!("classes/trappedchest.rs");
include!("classes/lightweightedpressureplate.rs");
include!("classes/heavyweightedpressureplate.rs");
include!("classes/unpoweredcomparator.rs");
include!("classes/poweredcomparator.rs");
include!("classes/daylightdetector.rs");
include!("classes/redstoneblock.rs");
include!("classes/quartzore.rs");
include!("classes/hopper.rs");
include!("classes/quartzblock.rs");
include!("classes/quartzstairs.rs");
include!("classes/activatorrail.rs");
include!("classes/dropper.rs");
include!("classes/stainedhardenedclay.rs");
include!("classes/stainedglasspane.rs");
include!("classes/leaves2.rs");
include!("classes/log2.rs");
include!("classes/acaciastairs.rs");
include!("classes/darkoakstairs.rs");
include!("classes/slime.rs");
include!("classes/barrier.rs");
include!("classes/irontrapdoor.rs");
include!("classes/prismarine.rs");
include!("classes/sealantern.rs");
include!("classes/hayblock.rs");
include!("classes/carpet.rs");
include!("classes/hardenedclay.rs");
include!("classes/coalblock.rs");
include!("classes/packedice.rs");
include!("classes/doubleplant.rs");
include!("classes/standingbanner.rs");
include!("classes/wallbanner.rs");
include!("classes/daylightdetectorinverted.rs");
include!("classes/redsandstone.rs");
include!("classes/redsandstonestairs.rs");
include!("classes/doublestoneslab2.rs");
include!("classes/stoneslab2.rs");
include!("classes/sprucefencegate.rs");
include!("classes/birchfencegate.rs");
include!("classes/junglefencegate.rs");
include!("classes/darkoakfencegate.rs");
include!("classes/acaciafencegate.rs");
include!("classes/sprucefence.rs");
include!("classes/birchfence.rs");
include!("classes/junglefence.rs");
include!("classes/darkoakfence.rs");
include!("classes/acaciafence.rs");
include!("classes/sprucedoor.rs");
include!("classes/birchdoor.rs");
include!("classes/jungledoor.rs");
include!("classes/acaciadoor.rs");
include!("classes/darkoakdoor.rs");
include!("classes/endrod.rs");
include!("classes/chorusplant.rs");
include!("classes/chorusflower.rs");
include!("classes/purpurblock.rs");
include!("classes/purpurpillar.rs");
include!("classes/purpurstairs.rs");
include!("classes/purpurdoubleslab.rs");
include!("classes/purpurslab.rs");
include!("classes/endbricks.rs");
include!("classes/beetroots.rs");
include!("classes/grasspath.rs");
include!("classes/endgateway.rs");
include!("classes/repeatingcommandblock.rs");
include!("classes/chaincommandblock.rs");
include!("classes/frostedice.rs");
include!("classes/magma.rs");
include!("classes/netherwartblock.rs");
include!("classes/rednetherbrick.rs");
include!("classes/boneblock.rs");
include!("classes/structurevoid.rs");
include!("classes/observer.rs");
include!("classes/whiteshulkerbox.rs");
include!("classes/orangeshulkerbox.rs");
include!("classes/magentashulkerbox.rs");
include!("classes/lightblueshulkerbox.rs");
include!("classes/yellowshulkerbox.rs");
include!("classes/limeshulkerbox.rs");
include!("classes/pinkshulkerbox.rs");
include!("classes/grayshulkerbox.rs");
include!("classes/lightgrayshulkerbox.rs");
include!("classes/cyanshulkerbox.rs");
include!("classes/purpleshulkerbox.rs");
include!("classes/blueshulkerbox.rs");
include!("classes/brownshulkerbox.rs");
include!("classes/greenshulkerbox.rs");
include!("classes/redshulkerbox.rs");
include!("classes/blackshulkerbox.rs");
include!("classes/whiteglazedterracotta.rs");
include!("classes/orangeglazedterracotta.rs");
include!("classes/magentaglazedterracotta.rs");
include!("classes/lightblueglazedterracotta.rs");
include!("classes/yellowglazedterracotta.rs");
include!("classes/limeglazedterracotta.rs");
include!("classes/pinkglazedterracotta.rs");
include!("classes/grayglazedterracotta.rs");
include!("classes/lightgrayglazedterracotta.rs");
include!("classes/cyanglazedterracotta.rs");
include!("classes/purpleglazedterracotta.rs");
include!("classes/blueglazedterracotta.rs");
include!("classes/brownglazedterracotta.rs");
include!("classes/greenglazedterracotta.rs");
include!("classes/redglazedterracotta.rs");
include!("classes/blackglazedterracotta.rs");
include!("classes/concrete.rs");
include!("classes/concretepowder.rs");
include!("classes/unknownblock253.rs");
include!("classes/unknownblock254.rs");
include!("classes/structureblock.rs");

macro_rules! define_block_registry {
    ($($class:ident),+ $(,)?) => {
        pub static BLOCK_CLASSES: [&'static dyn BlockClass; 256] = [$( &$class ),+];
        pub static BLOCK_INFO: [BlockInfo; 256] = [$($class::PROPERTIES),+];
    };
}

define_block_registry!(
    Air,
    Stone,
    Grass,
    Dirt,
    Cobblestone,
    Planks,
    Sapling,
    Bedrock,
    FlowingWater,
    Water,
    FlowingLava,
    Lava,
    Sand,
    Gravel,
    GoldOre,
    IronOre,
    CoalOre,
    Log,
    Leaves,
    Sponge,
    Glass,
    LapisOre,
    LapisBlock,
    Dispenser,
    Sandstone,
    Noteblock,
    Bed,
    GoldenRail,
    DetectorRail,
    StickyPiston,
    Web,
    Tallgrass,
    Deadbush,
    Piston,
    PistonHead,
    Wool,
    PistonExtension,
    YellowFlower,
    RedFlower,
    BrownMushroom,
    RedMushroom,
    GoldBlock,
    IronBlock,
    DoubleStoneSlab,
    StoneSlab,
    BrickBlock,
    Tnt,
    Bookshelf,
    MossyCobblestone,
    Obsidian,
    Torch,
    Fire,
    MobSpawner,
    OakStairs,
    Chest,
    RedstoneWire,
    DiamondOre,
    DiamondBlock,
    CraftingTable,
    Wheat,
    Farmland,
    Furnace,
    LitFurnace,
    StandingSign,
    WoodenDoor,
    Ladder,
    Rail,
    StoneStairs,
    WallSign,
    Lever,
    StonePressurePlate,
    IronDoor,
    WoodenPressurePlate,
    RedstoneOre,
    LitRedstoneOre,
    UnlitRedstoneTorch,
    RedstoneTorch,
    StoneButton,
    SnowLayer,
    Ice,
    Snow,
    Cactus,
    Clay,
    Reeds,
    Jukebox,
    Fence,
    Pumpkin,
    Netherrack,
    SoulSand,
    Glowstone,
    Portal,
    LitPumpkin,
    Cake,
    UnpoweredRepeater,
    PoweredRepeater,
    StainedGlass,
    Trapdoor,
    MonsterEgg,
    Stonebrick,
    BrownMushroomBlock,
    RedMushroomBlock,
    IronBars,
    GlassPane,
    MelonBlock,
    PumpkinStem,
    MelonStem,
    Vine,
    FenceGate,
    BrickStairs,
    StoneBrickStairs,
    Mycelium,
    Waterlily,
    NetherBrick,
    NetherBrickFence,
    NetherBrickStairs,
    NetherWart,
    EnchantingTable,
    BrewingStand,
    Cauldron,
    EndPortal,
    EndPortalFrame,
    EndStone,
    DragonEgg,
    RedstoneLamp,
    LitRedstoneLamp,
    DoubleWoodenSlab,
    WoodenSlab,
    Cocoa,
    SandstoneStairs,
    EmeraldOre,
    EnderChest,
    TripwireHook,
    Tripwire,
    EmeraldBlock,
    SpruceStairs,
    BirchStairs,
    JungleStairs,
    CommandBlock,
    Beacon,
    CobblestoneWall,
    FlowerPot,
    Carrots,
    Potatoes,
    WoodenButton,
    Skull,
    Anvil,
    TrappedChest,
    LightWeightedPressurePlate,
    HeavyWeightedPressurePlate,
    UnpoweredComparator,
    PoweredComparator,
    DaylightDetector,
    RedstoneBlock,
    QuartzOre,
    Hopper,
    QuartzBlock,
    QuartzStairs,
    ActivatorRail,
    Dropper,
    StainedHardenedClay,
    StainedGlassPane,
    Leaves2,
    Log2,
    AcaciaStairs,
    DarkOakStairs,
    Slime,
    Barrier,
    IronTrapdoor,
    Prismarine,
    SeaLantern,
    HayBlock,
    Carpet,
    HardenedClay,
    CoalBlock,
    PackedIce,
    DoublePlant,
    StandingBanner,
    WallBanner,
    DaylightDetectorInverted,
    RedSandstone,
    RedSandstoneStairs,
    DoubleStoneSlab2,
    StoneSlab2,
    SpruceFenceGate,
    BirchFenceGate,
    JungleFenceGate,
    DarkOakFenceGate,
    AcaciaFenceGate,
    SpruceFence,
    BirchFence,
    JungleFence,
    DarkOakFence,
    AcaciaFence,
    SpruceDoor,
    BirchDoor,
    JungleDoor,
    AcaciaDoor,
    DarkOakDoor,
    GrassPath,
    ChorusPlant,
    ChorusFlower,
    PurpurBlock,
    PurpurPillar,
    PurpurStairs,
    PurpurDoubleSlab,
    PurpurSlab,
    EndBricks,
    Beetroots,
    EndRod,
    EndGateway,
    RepeatingCommandBlock,
    ChainCommandBlock,
    FrostedIce,
    Magma,
    NetherWartBlock,
    RedNetherBrick,
    BoneBlock,
    StructureVoid,
    Observer,
    WhiteShulkerBox,
    OrangeShulkerBox,
    MagentaShulkerBox,
    LightBlueShulkerBox,
    YellowShulkerBox,
    LimeShulkerBox,
    PinkShulkerBox,
    GrayShulkerBox,
    LightGrayShulkerBox,
    CyanShulkerBox,
    PurpleShulkerBox,
    BlueShulkerBox,
    BrownShulkerBox,
    GreenShulkerBox,
    RedShulkerBox,
    BlackShulkerBox,
    WhiteGlazedTerracotta,
    OrangeGlazedTerracotta,
    MagentaGlazedTerracotta,
    LightBlueGlazedTerracotta,
    YellowGlazedTerracotta,
    LimeGlazedTerracotta,
    PinkGlazedTerracotta,
    GrayGlazedTerracotta,
    LightGrayGlazedTerracotta,
    CyanGlazedTerracotta,
    PurpleGlazedTerracotta,
    BlueGlazedTerracotta,
    BrownGlazedTerracotta,
    GreenGlazedTerracotta,
    RedGlazedTerracotta,
    BlackGlazedTerracotta,
    Concrete,
    ConcretePowder,
    UnknownBlock253,
    UnknownBlock254,
    StructureBlock,
);
