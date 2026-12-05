//! Bedrock 1.1.5 (protocol 113) particle ids and `LevelEvent` encoding.
//!
//! Source: PocketMine-MP 1.6.2 `Particle`, `GenericParticle`, `LevelEventPacket`.

pub const LEVEL_EVENT_ADD_PARTICLE_MASK: i32 = 0x4000;
pub const EVENT_PARTICLE_SHOOT: i32 = 2000;
pub const EVENT_PARTICLE_DESTROY: i32 = 2001;
pub const EVENT_PARTICLE_SPLASH: i32 = 2002;
pub const EVENT_PARTICLE_EYE_DESPAWN: i32 = 2003;
pub const EVENT_PARTICLE_SPAWN: i32 = 2004;
pub const EVENT_PARTICLE_BLOCK_FORCE_FIELD: i32 = 2008;
pub const EVENT_PARTICLE_PUNCH_BLOCK: i32 = 2014;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Particle {
    pub id: i32,
    pub data: i32,
}

impl Particle {
    pub const BUBBLE: i32 = 1;
    pub const CRITICAL: i32 = 2;
    pub const BLOCK_FORCE_FIELD: i32 = 3;
    pub const SMOKE: i32 = 4;
    pub const EXPLODE: i32 = 5;
    pub const EVAPORATION: i32 = 6;
    pub const FLAME: i32 = 7;
    pub const LAVA: i32 = 8;
    pub const LARGE_SMOKE: i32 = 9;
    pub const REDSTONE: i32 = 10;
    pub const RISING_RED_DUST: i32 = 11;
    pub const ITEM_BREAK: i32 = 12;
    pub const SNOWBALL_POOF: i32 = 13;
    pub const HUGE_EXPLODE: i32 = 14;
    pub const HUGE_EXPLODE_SEED: i32 = 15;
    pub const MOB_FLAME: i32 = 16;
    pub const HEART: i32 = 17;
    pub const TERRAIN: i32 = 18;
    pub const TOWN_AURA: i32 = 19;
    pub const SUSPENDED_TOWN: i32 = 19;
    pub const PORTAL: i32 = 20;
    pub const SPLASH: i32 = 21;
    pub const WATER_SPLASH: i32 = 21;
    pub const WATER_WAKE: i32 = 22;
    pub const DRIP_WATER: i32 = 23;
    pub const DRIP_LAVA: i32 = 24;
    pub const DUST: i32 = 25;
    pub const FALLING_DUST: i32 = 25;
    pub const MOB_SPELL: i32 = 26;
    pub const MOB_SPELL_AMBIENT: i32 = 27;
    pub const MOB_SPELL_INSTANTANEOUS: i32 = 28;
    pub const INK: i32 = 29;
    pub const SLIME: i32 = 30;
    pub const RAIN_SPLASH: i32 = 31;
    pub const VILLAGER_ANGRY: i32 = 32;
    pub const VILLAGER_HAPPY: i32 = 33;
    pub const ENCHANTMENT_TABLE: i32 = 34;
    pub const TRACKING_EMITTER: i32 = 35;
    pub const NOTE: i32 = 36;
    pub const WITCH_SPELL: i32 = 37;
    pub const CARROT: i32 = 38;
    pub const END_ROD: i32 = 40;
    pub const DRAGONS_BREATH: i32 = 41;

    #[inline]
    pub const fn new(id: i32, data: i32) -> Self {
        Self {
            id: id & 0xfff,
            data,
        }
    }

    #[inline]
    pub const fn id(self) -> i32 {
        self.id
    }

    #[inline]
    pub const fn data(self) -> i32 {
        self.data
    }

    #[inline]
    pub const fn event_id(self) -> i32 {
        LEVEL_EVENT_ADD_PARTICLE_MASK | self.id
    }

    pub fn with_data(mut self, data: i32) -> Self {
        self.data = data;
        self
    }

    /// PocketMine `ParticleCommand::getParticle()` name parsing.
    pub fn from_name(name: &str, data: Option<i32>) -> Option<Self> {
        let name = name.to_ascii_lowercase();
        let data = data.unwrap_or(0);

        // `blockdust_<r>_<g>_<b>[_<a>]`
        if let Some(rest) = name.strip_prefix("blockdust_") {
            let p: Vec<&str> = rest.split('_').collect();
            if p.len() >= 3 {
                let r = p[0].parse::<i32>().ok()? & 0xff;
                let g = p[1].parse::<i32>().ok()? & 0xff;
                let b = p[2].parse::<i32>().ok()? & 0xff;
                let a = if p.len() >= 4 {
                    p[3].parse::<i32>().ok()? & 0xff
                } else {
                    255
                };
                let packed =
                    ((a & 0xff) << 24) | ((r & 0xff) << 16) | ((g & 0xff) << 8) | (b & 0xff);
                return Some(Self::new(Self::DUST, packed));
            }
            return None;
        }

        // `blockcrack_<blockId|blockId<<12|damage>`
        if let Some(rest) = name.strip_prefix("blockcrack_") {
            let v: Vec<&str> = rest.split('_').collect();
            if v.len() == 2 {
                let id = v[0].parse::<i32>().ok()? & 0xff;
                let damage = v[1].parse::<i32>().ok()?;
                return Some(Self::new(Self::TERRAIN, id | (damage << 8)));
            }
            if v.len() == 1 {
                let id = v[0].parse::<i32>().ok()?;
                let packed = id;
                let block = (packed & 0xff) | ((packed >> 12) << 8);
                return Some(Self::new(Self::TERRAIN, block));
            }
            return None;
        }

        // `iconcrack_<itemId>_<damage>`
        if let Some(rest) = name.strip_prefix("iconcrack_") {
            let v: Vec<&str> = rest.split('_').collect();
            if v.len() == 2 {
                let id = v[0].parse::<i32>().ok()?;
                let damage = v[1].parse::<i32>().ok()?;
                return Some(Self::new(Self::ITEM_BREAK, (id << 16) | damage));
            }
            return None;
        }

        let particle = match name.as_str() {
            "explode" => Self::new(Self::EXPLODE, 0),
            "hugeexplosion" => Self::new(Self::HUGE_EXPLODE, 0),
            "hugeexplosionseed" => Self::new(Self::HUGE_EXPLODE_SEED, 0),
            "bubble" => Self::new(Self::BUBBLE, 0),
            "splash" => Self::new(Self::SPLASH, 0),
            "wake" | "water" => Self::new(Self::WATER_WAKE, 0),
            "crit" => Self::new(Self::CRITICAL, data),
            "smoke" => Self::new(Self::SMOKE, data),
            "spell" => Self::new(Self::MOB_SPELL, 0),
            "instantspell" => Self::new(Self::MOB_SPELL_INSTANTANEOUS, 0),
            "dripwater" => Self::new(Self::DRIP_WATER, 0),
            "driplava" => Self::new(Self::DRIP_LAVA, 0),
            "townaura" | "spore" => Self::new(Self::TOWN_AURA, 0),
            "portal" => Self::new(Self::PORTAL, 0),
            "flame" => Self::new(Self::FLAME, 0),
            "lava" => Self::new(Self::LAVA, 0),
            "reddust" => Self::new(Self::REDSTONE, if data == 0 { 1 } else { data }),
            "snowballpoof" => Self::new(Self::ITEM_BREAK, 332 << 16),
            "slime" => Self::new(Self::ITEM_BREAK, 341 << 16),
            "itembreak" => Self::new(Self::ITEM_BREAK, data),
            "terrain" => Self::new(Self::TERRAIN, data),
            "heart" => Self::new(Self::HEART, data),
            "ink" => Self::new(Self::INK, data),
            "droplet" => Self::new(Self::RAIN_SPLASH, 0),
            "enchantmenttable" => Self::new(Self::ENCHANTMENT_TABLE, 0),
            "happyvillager" => Self::new(Self::VILLAGER_HAPPY, 0),
            "angryvillager" => Self::new(Self::VILLAGER_ANGRY, 0),
            "forcefield" => Self::new(Self::BLOCK_FORCE_FIELD, data),
            "note" => Self::new(Self::NOTE, data),
            "witchspell" => Self::new(Self::WITCH_SPELL, 0),
            "endrod" => Self::new(Self::END_ROD, 0),
            "dragonbreath" => Self::new(Self::DRAGONS_BREATH, 0),
            "fallingdust" => Self::new(Self::FALLING_DUST, data),
            _ => return None,
        };
        Some(particle)
    }
}
