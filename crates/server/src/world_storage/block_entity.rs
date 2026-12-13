//! Serialization for persisted container block entities.
//!
//! Stored under `be:<x><y><z>` keys in the world database. The format keeps
//! everything a container slot needs to round-trip: id, damage, count, raw NBT
//! and the placement/destruction restrictions.

use protocol::types::Item;

fn write_str(out: &mut Vec<u8>, bytes: &[u8]) {
    let len = bytes.len().min(u16::MAX as usize);
    out.extend_from_slice(&(len as u16).to_le_bytes());
    out.extend_from_slice(&bytes[..len]);
}

/// Encode container slots for LevelDB storage.
pub fn encode_container_items(items: &[Item]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&(items.len().min(u16::MAX as usize) as u16).to_le_bytes());
    for item in items.iter().take(u16::MAX as usize) {
        out.extend_from_slice(&item.id.to_le_bytes());
        out.extend_from_slice(&item.damage.to_le_bytes());
        out.push(item.count);
        write_str(&mut out, &item.nbt);
        out.extend_from_slice(
            &(item.can_place_on.len().min(u16::MAX as usize) as u16).to_le_bytes(),
        );
        for name in item.can_place_on.iter().take(u16::MAX as usize) {
            write_str(&mut out, name.as_bytes());
        }
        out.extend_from_slice(
            &(item.can_destroy.len().min(u16::MAX as usize) as u16).to_le_bytes(),
        );
        for name in item.can_destroy.iter().take(u16::MAX as usize) {
            write_str(&mut out, name.as_bytes());
        }
    }
    out
}

fn read_u16(bytes: &[u8], off: &mut usize) -> Option<u16> {
    let slice = bytes.get(*off..*off + 2)?;
    *off += 2;
    Some(u16::from_le_bytes(slice.try_into().ok()?))
}

fn read_i16(bytes: &[u8], off: &mut usize) -> Option<i16> {
    let slice = bytes.get(*off..*off + 2)?;
    *off += 2;
    Some(i16::from_le_bytes(slice.try_into().ok()?))
}

fn read_i32(bytes: &[u8], off: &mut usize) -> Option<i32> {
    let slice = bytes.get(*off..*off + 4)?;
    *off += 4;
    Some(i32::from_le_bytes(slice.try_into().ok()?))
}

fn read_str(bytes: &[u8], off: &mut usize) -> Option<String> {
    let len = read_u16(bytes, off)? as usize;
    let slice = bytes.get(*off..*off + len)?;
    *off += len;
    std::str::from_utf8(slice).ok().map(str::to_owned)
}

/// Decode container slots. Returns `None` for corrupt payloads.
pub fn decode_container_items(bytes: &[u8]) -> Option<Vec<Item>> {
    let (items, used) = decode_container_items_at(bytes, 0)?;
    let _ = used;
    Some(items)
}

fn decode_container_items_at(bytes: &[u8], mut off: usize) -> Option<(Vec<Item>, usize)> {
    let count = read_u16(bytes, &mut off)? as usize;
    let mut items = Vec::with_capacity(count.min(1024));
    for _ in 0..count {
        let id = read_i32(bytes, &mut off)?;
        let damage = read_i16(bytes, &mut off)?;
        let count = *bytes.get(off)?;
        off += 1;
        let nbt_len = read_u16(bytes, &mut off)? as usize;
        let nbt = bytes.get(off..off + nbt_len)?.to_vec();
        off += nbt_len;
        let place_len = read_u16(bytes, &mut off)? as usize;
        let mut can_place_on = Vec::with_capacity(place_len.min(1024));
        for _ in 0..place_len {
            can_place_on.push(read_str(bytes, &mut off)?);
        }
        let destroy_len = read_u16(bytes, &mut off)? as usize;
        let mut can_destroy = Vec::with_capacity(destroy_len.min(1024));
        for _ in 0..destroy_len {
            can_destroy.push(read_str(bytes, &mut off)?);
        }
        items.push(Item {
            id,
            damage,
            count,
            nbt,
            can_place_on,
            can_destroy,
        });
    }
    Some((items, off))
}

/// Kind tag for a persisted chest minecart.
pub const ENTITY_KIND_MINECART_CHEST: u8 = 1;

/// Encode the entities of one chunk: `(kind, x, y, z, loot)`.
pub fn encode_entities(entities: &[(u8, f32, f32, f32, Vec<Item>)]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&(entities.len().min(u16::MAX as usize) as u16).to_le_bytes());
    for (kind, x, y, z, loot) in entities.iter().take(u16::MAX as usize) {
        out.push(*kind);
        out.extend_from_slice(&x.to_le_bytes());
        out.extend_from_slice(&y.to_le_bytes());
        out.extend_from_slice(&z.to_le_bytes());
        let encoded = encode_container_items(loot);
        out.extend_from_slice(&(encoded.len() as u32).to_le_bytes());
        out.extend_from_slice(&encoded);
    }
    out
}

/// One persisted entity: kind, position, container slots.
pub type DecodedEntity = (u8, f32, f32, f32, Vec<Item>);

/// Decode the entities of one chunk.
pub fn decode_entities(bytes: &[u8]) -> Option<Vec<DecodedEntity>> {
    let mut off = 0usize;
    let count = read_u16(bytes, &mut off)? as usize;
    let mut out = Vec::with_capacity(count.min(1024));
    for _ in 0..count {
        let kind = *bytes.get(off)?;
        off += 1;
        let x = f32::from_le_bytes(bytes.get(off..off + 4)?.try_into().ok()?);
        off += 4;
        let y = f32::from_le_bytes(bytes.get(off..off + 4)?.try_into().ok()?);
        off += 4;
        let z = f32::from_le_bytes(bytes.get(off..off + 4)?.try_into().ok()?);
        off += 4;
        let loot_len = u32::from_le_bytes(bytes.get(off..off + 4)?.try_into().ok()?) as usize;
        off += 4;
        let loot_bytes = bytes.get(off..off + loot_len)?;
        off += loot_len;
        let (loot, _) = decode_container_items_at(loot_bytes, 0)?;
        out.push((kind, x, y, z, loot));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn container_items_roundtrip() {
        let items = vec![
            Item::new(5, 1, 12),
            Item::AIR,
            Item {
                id: 421,
                damage: 0,
                count: 1,
                nbt: vec![0x0a, 0x00, 0x00],
                can_place_on: vec!["minecraft:stone".into()],
                can_destroy: vec!["minecraft:dirt".into(), "minecraft:grass".into()],
            },
        ];
        let encoded = encode_container_items(&items);
        assert_eq!(decode_container_items(&encoded).unwrap(), items);
    }

    #[test]
    fn corrupt_payload_is_rejected() {
        assert!(decode_container_items(&[]).is_none());
        assert!(decode_container_items(&[1, 0, 5]).is_none());
    }

    #[test]
    fn entity_record_roundtrip() {
        let entities = vec![
            (
                ENTITY_KIND_MINECART_CHEST,
                1.5f32,
                64.5,
                -3.5,
                vec![Item::new(66, 0, 3), Item::new(264, 0, 1)],
            ),
            (ENTITY_KIND_MINECART_CHEST, 8.5, 32.5, 8.5, Vec::new()),
        ];
        let encoded = encode_entities(&entities);
        assert_eq!(decode_entities(&encoded).unwrap(), entities);
        assert!(decode_entities(&[1]).is_none());
    }
}
