//! RakNet message identifiers.
//!
//! These values are fixed by the RakNet protocol and are shared by the offline
//! (unconnected) handshake and the connected session messages.

// --- Offline messages ---

/// Unconnected ping (server discovery).
pub const ID_UNCONNECTED_PING: u8 = 0x01;
/// Unconnected ping that also reports the number of open connections.
pub const ID_UNCONNECTED_PING_OPEN_CONNECTIONS: u8 = 0x02;
/// First step of the connection handshake.
pub const ID_OPEN_CONNECTION_REQUEST_1: u8 = 0x05;
/// Reply to [`ID_OPEN_CONNECTION_REQUEST_1`].
pub const ID_OPEN_CONNECTION_REPLY_1: u8 = 0x06;
/// Second step of the connection handshake.
pub const ID_OPEN_CONNECTION_REQUEST_2: u8 = 0x07;
/// Reply to [`ID_OPEN_CONNECTION_REQUEST_2`].
pub const ID_OPEN_CONNECTION_REPLY_2: u8 = 0x08;
/// Sent when the peer speaks an unsupported protocol version.
pub const ID_INCOMPATIBLE_PROTOCOL_VERSION: u8 = 0x19;
/// Response to an unconnected ping, carries the MOTD.
pub const ID_UNCONNECTED_PONG: u8 = 0x1c;

// --- Connected messages ---

/// Keep-alive ping inside an established session.
pub const ID_CONNECTED_PING: u8 = 0x00;
/// Response to [`ID_CONNECTED_PING`].
pub const ID_CONNECTED_PONG: u8 = 0x03;
/// Client requests an established session.
pub const ID_CONNECTION_REQUEST: u8 = 0x09;
/// Server accepts a connection request.
pub const ID_CONNECTION_REQUEST_ACCEPTED: u8 = 0x10;
/// Client confirms the new incoming connection.
pub const ID_NEW_INCOMING_CONNECTION: u8 = 0x13;
/// Either side closes the session.
pub const ID_DISCONNECTION_NOTIFICATION: u8 = 0x15;

// --- User payloads ---

/// Messages with an id at or above this value are user/game payloads.
pub const MIN_GAME_PACKET_ID: u8 = 0x80;
/// Bedrock batch packet marker (the wrapped game data payload).
pub const GAME_BATCH_PACKET_ID: u8 = 0xfe;
