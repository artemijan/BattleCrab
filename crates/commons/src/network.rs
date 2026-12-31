//! Reusable network core (replaces Async-mmocore): L2 framing and packet
//! buffer helpers. Shared by the login server and, later, the game server.

mod framing;
pub mod internal;
mod packet;
pub mod traffic;

pub use framing::{
    FrameReader, HEADER_SIZE, MAX_FRAME_PAYLOAD, frame_into, read_frame, write_frame,
};
pub use packet::{PacketReader, PacketWriter};
