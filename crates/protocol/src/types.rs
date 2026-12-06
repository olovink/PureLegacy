//! Shared wire types: item stacks, entity metadata and text formatting.

use crate::reader::{Reader, Result};
use crate::writer::Writer;

const ITEM_AIR_ID: i32 = 0;
const ITEM_AUX_DAMAGE_SHIFT: u32 = 8;
const ITEM_AUX_DAMAGE_MASK: i32 = 0x7fff;
const ITEM_AUX_COUNT_MASK: i32 = 0xff;
const PLAYER_MAX_HEALTH_METADATA: i32 = 20;
const PLAYER_MAX_AIR_METADATA: i16 = 400;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Item {
    pub id: i32,
    pub damage: i16,
    pub count: u8,
    /// Raw NBT payload, preserved from the wire; empty means no NBT.
    pub nbt: Vec<u8>,
    /// Protocol `can place on` block-name list.
    pub can_place_on: Vec<String>,
    /// Protocol `can destroy` block-name list.
    pub can_destroy: Vec<String>,
}

impl Item {
    pub const AIR: Item = Item {
        id: ITEM_AIR_ID,
        damage: 0,
        count: 0,
        nbt: Vec::new(),
        can_place_on: Vec::new(),
        can_destroy: Vec::new(),
    };
    pub const fn new(id: i32, damage: i16, count: u8) -> Self {
        Self {
            id,
            damage,
            count,
            nbt: Vec::new(),
            can_place_on: Vec::new(),
            can_destroy: Vec::new(),
        }
    }
    pub fn is_air(&self) -> bool {
        self.id == ITEM_AIR_ID || self.count == 0
    }

    pub fn write(&self, w: &mut Writer) {
        if self.is_air() {
            w.varint(0);
            return;
        }
        w.varint(self.id);
        let aux = (((self.damage as i32) & ITEM_AUX_DAMAGE_MASK) << ITEM_AUX_DAMAGE_SHIFT)
            | self.count as i32;
        w.varint(aux);
        let nbt_len = self.nbt.len().min(i16::MAX as usize);
        w.le_i16(nbt_len as i16);
        w.bytes(&self.nbt[..nbt_len]);
        w.uvarint(self.can_place_on.len() as u32);
        for name in &self.can_place_on {
            w.string(name);
        }
        w.uvarint(self.can_destroy.len() as u32);
        for name in &self.can_destroy {
            w.string(name);
        }
    }

    pub fn read(r: &mut Reader<'_>) -> Result<Item> {
        const MAX_ITEM_STRINGS: usize = 1024;
        const MAX_NBT_BYTES: usize = 1024 * 1024;
        let id = r.varint()?;
        if id <= ITEM_AIR_ID {
            return Ok(Item::AIR);
        }
        let aux = r.varint()?;
        let raw_damage = ((aux >> ITEM_AUX_DAMAGE_SHIFT) & ITEM_AUX_DAMAGE_MASK) as i16;
        let damage = if raw_damage == ITEM_AUX_DAMAGE_MASK as i16 {
            -1
        } else {
            raw_damage
        };
        let count = (aux & ITEM_AUX_COUNT_MASK) as u8;
        let nbt_len = r.le_i16()?;
        let nbt = match nbt_len {
            -1 | 0 => Vec::new(),
            1.. => {
                let len = nbt_len as usize;
                if len > MAX_NBT_BYTES {
                    return Err(crate::reader::ProtoError::Msg("item NBT too large".into()));
                }
                r.take(len)?.to_vec()
            }
            _ => {
                return Err(crate::reader::ProtoError::Msg(
                    "invalid item NBT length".into(),
                ))
            }
        };
        let can_place_on = read_string_list(r, MAX_ITEM_STRINGS)?;
        let can_destroy = read_string_list(r, MAX_ITEM_STRINGS)?;
        Ok(Item {
            id,
            damage,
            count,
            nbt,
            can_place_on,
            can_destroy,
        })
    }
}

fn read_string_list(r: &mut Reader<'_>, max_count: usize) -> Result<Vec<String>> {
    let count = r.uvarint()? as usize;
    if count > max_count {
        return Err(crate::reader::ProtoError::Msg(
            "item string list too large".into(),
        ));
    }
    let mut values = Vec::with_capacity(count);
    for _ in 0..count {
        values.push(r.string()?);
    }
    Ok(values)
}

pub const META_TYPE_BYTE: u32 = 0;
pub const META_TYPE_SHORT: u32 = 1;
pub const META_TYPE_INT: u32 = 2;
pub const META_TYPE_FLOAT: u32 = 3;
pub const META_TYPE_STRING: u32 = 4;
pub const META_TYPE_SLOT: u32 = 5;
pub const META_TYPE_POS: u32 = 6;
pub const META_TYPE_LONG: u32 = 7;
pub const META_TYPE_VECTOR3F: u32 = 8;

pub const DATA_FLAGS: u32 = 0;
pub const DATA_HEALTH: u32 = 1;
pub const DATA_NAMETAG: u32 = 4;
pub const DATA_LEAD_HOLDER_EID: u32 = 38;
pub const DATA_SCALE: u32 = 39;
pub const DATA_AIR: u32 = 7;
pub const DATA_MAX_AIR: u32 = 43;
pub const FLAG_SNEAKING: u64 = 1 << 1;
pub const FLAG_RIDING: u64 = 1 << 2;
pub const FLAG_SPRINTING: u64 = 1 << 3;
pub const FLAG_ACTION: u64 = 1 << 4;
pub const FLAG_CAN_SHOW_NAMETAG: u64 = 1 << 14;
pub const FLAG_ALWAYS_SHOW_NAMETAG: u64 = 1 << 15;
pub const FLAG_CAN_CLIMB: u64 = 1 << 19;
pub const FLAG_GLIDING: u64 = 1 << 30;

#[derive(Debug, Clone, PartialEq)]
pub enum MetaValue {
    Byte(i8),
    Short(i16),
    Int(i32),
    Float(f32),
    String(String),
    Slot(Item),
    Pos(i32, i32, i32),
    Long(i64),
    Vector3f(f32, f32, f32),
}

impl MetaValue {
    pub fn type_id(&self) -> u32 {
        match self {
            MetaValue::Byte(_) => META_TYPE_BYTE,
            MetaValue::Short(_) => META_TYPE_SHORT,
            MetaValue::Int(_) => META_TYPE_INT,
            MetaValue::Float(_) => META_TYPE_FLOAT,
            MetaValue::String(_) => META_TYPE_STRING,
            MetaValue::Slot(_) => META_TYPE_SLOT,
            MetaValue::Pos(..) => META_TYPE_POS,
            MetaValue::Long(_) => META_TYPE_LONG,
            MetaValue::Vector3f(..) => META_TYPE_VECTOR3F,
        }
    }
    pub fn write(&self, w: &mut Writer) {
        match self {
            MetaValue::Byte(v) => w.i8(*v),
            MetaValue::Short(v) => w.le_i16(*v),
            MetaValue::Int(v) => w.varint(*v),
            MetaValue::Float(v) => w.le_f32(*v),
            MetaValue::String(v) => w.string(v),
            MetaValue::Slot(v) => v.write(w),
            MetaValue::Pos(x, y, z) => w.block_pos(*x, *y, *z),
            MetaValue::Long(v) => w.varlong(*v),
            MetaValue::Vector3f(x, y, z) => w.vec3f(*x, *y, *z),
        }
    }
}

pub type Metadata = Vec<(u32, MetaValue)>;
pub fn write_metadata(w: &mut Writer, meta: &Metadata) {
    w.uvarint(meta.len() as u32);
    for (k, v) in meta {
        w.uvarint(*k);
        w.uvarint(v.type_id());
        v.write(w);
    }
}

pub fn read_metadata(r: &mut Reader<'_>) -> Result<Metadata> {
    let count = r.uvarint()? as usize;
    let mut meta = Vec::with_capacity(count);
    for _ in 0..count {
        let key = r.uvarint()?;
        let ty = r.uvarint()?;
        let val = match ty {
            META_TYPE_BYTE => MetaValue::Byte(r.i8()?),
            META_TYPE_SHORT => MetaValue::Short(r.le_i16()?),
            META_TYPE_INT => MetaValue::Int(r.varint()?),
            META_TYPE_FLOAT => MetaValue::Float(r.le_f32()?),
            META_TYPE_STRING => MetaValue::String(r.string()?),
            META_TYPE_SLOT => MetaValue::Slot(Item::read(r)?),
            META_TYPE_POS => {
                let (x, y, z) = r.block_pos()?;
                MetaValue::Pos(x, y, z)
            }
            META_TYPE_LONG => MetaValue::Long(r.varlong()?),
            META_TYPE_VECTOR3F => {
                let (x, y, z) = r.vec3f()?;
                MetaValue::Vector3f(x, y, z)
            }
            _ => {
                return Err(crate::reader::ProtoError::Msg(format!(
                    "unknown metadata type: {ty}"
                )))
            }
        };
        meta.push((key, val));
    }
    Ok(meta)
}

pub fn player_metadata(
    name: &str,
    sneaking: bool,
    sprinting: bool,
    gliding: bool,
    riding: bool,
    using_item: bool,
) -> Metadata {
    let mut flags = FLAG_CAN_SHOW_NAMETAG | FLAG_ALWAYS_SHOW_NAMETAG | FLAG_CAN_CLIMB;
    if sneaking {
        flags |= FLAG_SNEAKING;
    }
    if sprinting {
        flags |= FLAG_SPRINTING;
    }
    if gliding {
        flags |= FLAG_GLIDING;
    }
    if riding {
        flags |= FLAG_RIDING;
    }
    if using_item {
        flags |= FLAG_ACTION;
    }
    vec![
        (DATA_FLAGS, MetaValue::Long(flags as i64)),
        (DATA_HEALTH, MetaValue::Int(PLAYER_MAX_HEALTH_METADATA)),
        (DATA_NAMETAG, MetaValue::String(name.to_string())),
        (DATA_AIR, MetaValue::Short(PLAYER_MAX_AIR_METADATA)),
        (DATA_MAX_AIR, MetaValue::Short(PLAYER_MAX_AIR_METADATA)),
    ]
}

pub const PLAYER_EYE_HEIGHT: f32 = 1.62;

pub fn uuid_wire_from_be(be: &[u8; 16]) -> [u8; 16] {
    let mut wire = [0u8; 16];
    wire[0..4].copy_from_slice(&[be[7], be[6], be[5], be[4]]);
    wire[4..8].copy_from_slice(&[be[3], be[2], be[1], be[0]]);
    wire[8..12].copy_from_slice(&[be[15], be[14], be[13], be[12]]);
    wire[12..16].copy_from_slice(&[be[11], be[10], be[9], be[8]]);
    wire
}
