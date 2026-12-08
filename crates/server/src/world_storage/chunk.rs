use super::*;

pub(super) struct ParsedChunk<'a> {
    pub(super) subchunks: Vec<&'a [u8]>,
    pub(super) data_2d: &'a [u8],
}

/// Split a network chunk payload into subchunk slices + Data2D.
pub(super) fn parse_chunk_payload(data: &[u8]) -> Option<ParsedChunk<'_>> {
    let count = *data.first()? as usize;
    if count > MAX_SUBCHUNKS {
        return None;
    }
    let subs_end = 1 + count * NET_SUBCHUNK_SIZE;
    let needed = subs_end + DATA_2D_SIZE + NET_TRAILER_SIZE;
    if data.len() < needed {
        return None;
    }
    let mut subchunks = Vec::with_capacity(count);
    for i in 0..count {
        let start = 1 + i * NET_SUBCHUNK_SIZE;
        subchunks.push(&data[start..start + NET_SUBCHUNK_SIZE]);
    }
    Some(ParsedChunk {
        subchunks,
        data_2d: &data[subs_end..subs_end + DATA_2D_SIZE],
    })
}

/// Write one chunk as Bedrock records into `batch`.
///
/// When `snap.changed_subchunks` is set, only those subchunk layers are
/// rewritten (layers already absent from the database are still written);
/// unchanged stored layers are left untouched.
pub(super) fn encode_chunk(
    db: &mut DB,
    snap: &ChunkSnapshot,
    batch: &mut WriteBatch,
) -> Result<u64, String> {
    let parsed = parse_chunk_payload(snap.data.as_ref())
        .ok_or_else(|| "invalid or truncated chunk payload".to_string())?;
    let (cx, cz) = (snap.cx, snap.cz);
    let mut bytes = 0u64;

    batch.put(
        &key_with_tag(cx, cz, TAG_OLD_VERSION),
        &[BEDROCK_CHUNK_VERSION],
    );
    bytes += 1;

    batch.put(&key_with_tag(cx, cz, TAG_DATA_2D), parsed.data_2d);
    bytes += parsed.data_2d.len() as u64;

    let finalised = if snap.populated {
        FINALIZED_DONE
    } else {
        FINALIZED_NEEDS_POPULATION
    };
    batch.put(&key_with_tag(cx, cz, TAG_FINALIZED_STATE), &[finalised]);
    bytes += 1;

    for (i, sub) in parsed.subchunks.iter().enumerate() {
        debug_assert_eq!(sub[0], SUBCHUNK_CLASSIC_VERSION);
        let key = subchunk_key(cx, cz, i as i8);
        let changed = snap
            .changed_subchunks
            .as_ref()
            .map_or(true, |set| set.contains(&(i as i8)));
        // Keep stored layers that this change set did not touch.
        if !changed && db.get(&key).is_some() {
            continue;
        }
        batch.put(&key, &sub[..DISK_SUBCHUNK_SIZE]);
        bytes += DISK_SUBCHUNK_SIZE as u64;
    }
    // Remove subchunks that no longer exist (e.g. the highest blocks were
    // removed) so stale keys cannot resurrect terrain on the next load.
    match &snap.changed_subchunks {
        None => {
            for i in parsed.subchunks.len()..MAX_SUBCHUNKS {
                batch.delete(&subchunk_key(cx, cz, i as i8));
            }
        }
        Some(set) => {
            for &y in set {
                if (y as usize) >= parsed.subchunks.len() {
                    batch.delete(&subchunk_key(cx, cz, y));
                }
            }
        }
    }

    // Migration: once a chunk is rewritten in Bedrock form its legacy record
    // is no longer needed.
    batch.delete(&legacy_chunk_key(cx, cz));
    Ok(bytes)
}

/// Decoded legacy subchunk (block ids + metadata).
pub struct RawSubChunk {
    pub sub_y: i8,
    /// `[version(1), ids(4096), meta(2048)]`
    pub data: Vec<u8>,
}

/// A chunk loaded from Bedrock records, before diffing against worldgen.
pub struct RawBedrockChunk {
    pub cx: i32,
    pub cz: i32,
    pub populated: bool,
    pub subchunks: Vec<RawSubChunk>,
    /// Raw 768-byte Data2D payload: 256 LE u16 heights + 256 biome ids.
    pub data_2d: Option<Vec<u8>>,
}

pub(super) fn decode_subchunk(mut value: Vec<u8>, sub_y: i8) -> Option<RawSubChunk> {
    let version = *value.first()?;
    match version {
        // Classic (non-paletted) subchunks, including all versions 1.0-1.2.13.
        0 | 2 | 3 | 4 | 5 | 6 | 7 => {
            if value.len() < DISK_SUBCHUNK_SIZE {
                warn!(
                    sub_y,
                    len = value.len(),
                    "Truncated classic subchunk, skipping"
                );
                return None;
            }
            value.truncate(DISK_SUBCHUNK_SIZE);
            Some(RawSubChunk { sub_y, data: value })
        }
        other => {
            // Paletted formats belong to 1.2.13+ and are out of scope for a
            // 1.1.5 server, but skip them instead of failing the world.
            warn!(
                sub_y,
                version = other,
                "Unsupported subchunk version, skipping"
            );
            None
        }
    }
}
