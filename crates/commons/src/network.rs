//! Reusable network core (replaces Async-mmocore): L2 framing and packet
//! buffer helpers. Shared by the login server and, later, the game server.

mod answer;
mod framing;
pub mod internal;
mod packet;
pub mod traffic;

pub use answer::answer_connections;
pub use framing::{
    FrameReader, HEADER_SIZE, MAX_FRAME_PAYLOAD, frame_into, read_frame, write_frame,
};
pub use packet::{Field, Opcode, PacketReader, PacketWriter, ReadField};
