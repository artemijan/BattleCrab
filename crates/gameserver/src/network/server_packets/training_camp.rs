//! The training camp (Java `serverpackets/training`).

use commons::network::PacketWriter;

use super::opcodes;

/// `ExTrainingZone_Leaving`: no body.
pub fn ex_training_zone_leaving() -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_TRAININGZONE_LEAVING);
    w.into_bytes()
}
