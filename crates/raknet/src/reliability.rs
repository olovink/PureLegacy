//! RakNet reliability helpers and constants.

pub const RELIABILITY_UNRELIABLE: u8 = 0;
pub const RELIABILITY_RELIABLE: u8 = 2;
pub const RELIABILITY_RELIABLE_ORDERED: u8 = 3;

#[inline]
pub fn is_reliable(rel: u8) -> bool {
    matches!(rel, 2 | 3 | 4 | 6 | 7)
}

#[inline]
pub fn is_sequenced(rel: u8) -> bool {
    matches!(rel, 1 | 4)
}

#[inline]
pub fn is_ordered(rel: u8) -> bool {
    matches!(rel, 3 | 7)
}

#[inline]
pub fn is_seq_or_ord(rel: u8) -> bool {
    matches!(rel, 1 | 3 | 4 | 7)
}
