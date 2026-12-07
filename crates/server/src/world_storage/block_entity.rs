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
    let mut off = 0usize;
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
    Some(items)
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
}
