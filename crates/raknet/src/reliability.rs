//! RakNet reliability helpers and constants.

pub const RELIABILITY_UNRELIABLE: u8 = 0;
pub const RELIABILITY_UNRELIABLE_SEQUENCED: u8 = 1;
pub const RELIABILITY_RELIABLE: u8 = 2;
pub const RELIABILITY_RELIABLE_ORDERED: u8 = 3;
pub const RELIABILITY_RELIABLE_SEQUENCED: u8 = 4;
pub const RELIABILITY_UNRELIABLE_WITH_ACK_RECEIPT: u8 = 5;
pub const RELIABILITY_RELIABLE_WITH_ACK_RECEIPT: u8 = 6;
pub const RELIABILITY_RELIABLE_ORDERED_WITH_ACK_RECEIPT: u8 = 7;

/// Number of defined reliability modes.
pub const RELIABILITY_COUNT: u8 = 8;

#[inline]
pub fn is_reliable(rel: u8) -> bool {
    matches!(
        rel,
        RELIABILITY_RELIABLE
            | RELIABILITY_RELIABLE_ORDERED
            | RELIABILITY_RELIABLE_SEQUENCED
            | RELIABILITY_RELIABLE_WITH_ACK_RECEIPT
            | RELIABILITY_RELIABLE_ORDERED_WITH_ACK_RECEIPT
    )
}

#[inline]
pub fn is_sequenced(rel: u8) -> bool {
    matches!(
        rel,
        RELIABILITY_UNRELIABLE_SEQUENCED | RELIABILITY_RELIABLE_SEQUENCED
    )
}

#[inline]
pub fn is_ordered(rel: u8) -> bool {
    matches!(
        rel,
        RELIABILITY_RELIABLE_ORDERED | RELIABILITY_RELIABLE_ORDERED_WITH_ACK_RECEIPT
    )
}

#[inline]
pub fn is_seq_or_ord(rel: u8) -> bool {
    is_sequenced(rel) || is_ordered(rel)
}
