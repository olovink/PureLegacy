#[derive(Clone, Debug)]
pub struct SavedItem {
    pub id: i32,
    pub meta: i16,
    pub count: u8,
}

impl SavedItem {
    pub fn air() -> Self {
        Self {
            id: 0,
            meta: 0,
            count: 0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct SavedPlayer {
    pub name: String,
    pub uuid_wire: [u8; 16],
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub pitch: f32,
    pub yaw: f32,
    pub head_yaw: f32,
    pub gamemode: i32,
    pub is_op: bool,
    pub held_slot: u8,
    pub permissions: Vec<String>,
    pub inventory: Vec<SavedItem>, // 36
    pub hotbar: [i32; 9],
    pub armor: Vec<SavedItem>, // 4: helmet, chestplate, leggings, boots
}

pub fn player_key(name: &str) -> Vec<u8> {
    let mut k = b"player:".to_vec();
    k.extend_from_slice(name.to_ascii_lowercase().as_bytes());
    k
}

pub fn encode_saved_player(p: &SavedPlayer) -> Vec<u8> {
    let mut out = Vec::with_capacity(512);
    out.push(2u8); // version (v2 adds armor)
    let name = p.name.as_bytes();
    out.extend_from_slice(&(name.len().min(u16::MAX as usize) as u16).to_le_bytes());
    out.extend_from_slice(&name[..name.len().min(u16::MAX as usize)]);
    out.extend_from_slice(&p.uuid_wire);
    for v in [p.x, p.y, p.z, p.pitch, p.yaw, p.head_yaw] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&p.gamemode.to_le_bytes());
    out.push(p.is_op as u8);
    out.push(p.held_slot);
    let perms_len = p.permissions.len().min(u16::MAX as usize) as u16;
    out.extend_from_slice(&perms_len.to_le_bytes());
    for perm in p.permissions.iter().take(u16::MAX as usize) {
        let b = perm.as_bytes();
        out.extend_from_slice(&(b.len().min(u16::MAX as usize) as u16).to_le_bytes());
        out.extend_from_slice(&b[..b.len().min(u16::MAX as usize)]);
    }
    for i in 0..36 {
        let item = p.inventory.get(i).cloned().unwrap_or_else(SavedItem::air);
        out.extend_from_slice(&item.id.to_le_bytes());
        out.extend_from_slice(&item.meta.to_le_bytes());
        out.push(item.count);
    }
    for v in p.hotbar {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for i in 0..4 {
        let item = p.armor.get(i).cloned().unwrap_or_else(SavedItem::air);
        out.extend_from_slice(&item.id.to_le_bytes());
        out.extend_from_slice(&item.meta.to_le_bytes());
        out.push(item.count);
    }
    out
}

pub fn decode_saved_player(bytes: &[u8]) -> Option<SavedPlayer> {
    let mut o = 0usize;
    let take = |o: &mut usize, n: usize| -> Option<&[u8]> {
        if bytes.len() < o.checked_add(n)? {
            return None;
        }
        let s = &bytes[*o..*o + n];
        *o += n;
        Some(s)
    };
    let ver = take(&mut o, 1)?[0];
    if ver != 1 && ver != 2 {
        return None;
    }
    let name_len = u16::from_le_bytes(take(&mut o, 2)?.try_into().ok()?) as usize;
    let name = String::from_utf8(take(&mut o, name_len)?.to_vec()).ok()?;
    let mut uuid_wire = [0u8; 16];
    uuid_wire.copy_from_slice(take(&mut o, 16)?);
    let f32v =
        |o: &mut usize| -> Option<f32> { Some(f32::from_le_bytes(take(o, 4)?.try_into().ok()?)) };
    let x = f32v(&mut o)?;
    let y = f32v(&mut o)?;
    let z = f32v(&mut o)?;
    let pitch = f32v(&mut o)?;
    let yaw = f32v(&mut o)?;
    let head_yaw = f32v(&mut o)?;
    let gamemode = i32::from_le_bytes(take(&mut o, 4)?.try_into().ok()?);
    let is_op = take(&mut o, 1)?[0] != 0;
    let held_slot = take(&mut o, 1)?[0];
    let perms_len = u16::from_le_bytes(take(&mut o, 2)?.try_into().ok()?) as usize;
    let mut permissions = Vec::with_capacity(perms_len);
    for _ in 0..perms_len {
        let l = u16::from_le_bytes(take(&mut o, 2)?.try_into().ok()?) as usize;
        let s = String::from_utf8(take(&mut o, l)?.to_vec()).ok()?;
        permissions.push(s);
    }
    let mut inventory = Vec::with_capacity(36);
    for _ in 0..36 {
        let id = i32::from_le_bytes(take(&mut o, 4)?.try_into().ok()?);
        let meta = i16::from_le_bytes(take(&mut o, 2)?.try_into().ok()?);
        let count = take(&mut o, 1)?[0];
        inventory.push(SavedItem { id, meta, count });
    }
    let mut hotbar = [0i32; 9];
    for slot in &mut hotbar {
        *slot = i32::from_le_bytes(take(&mut o, 4)?.try_into().ok()?);
    }
    let armor = if ver >= 2 {
        let mut armor = Vec::with_capacity(4);
        for _ in 0..4 {
            let id = i32::from_le_bytes(take(&mut o, 4)?.try_into().ok()?);
            let meta = i16::from_le_bytes(take(&mut o, 2)?.try_into().ok()?);
            let count = take(&mut o, 1)?[0];
            armor.push(SavedItem { id, meta, count });
        }
        armor
    } else {
        vec![SavedItem::air(); 4]
    };
    Some(SavedPlayer {
        name,
        uuid_wire,
        x,
        y,
        z,
        pitch,
        yaw,
        head_yaw,
        gamemode,
        is_op,
        held_slot,
        permissions,
        inventory,
        hotbar,
        armor,
    })
}
