//! The letter collector event (Java `ExLetterCollectorUI`).

use commons::network::PacketWriter;

use super::opcodes;

/// `ExLetterCollectorUI`: always enabled, then the minimum level.
pub fn ex_letter_collector_ui(minimum_level: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_LETTER_COLLECTOR_UI_LAUNCHER);
    w.write_u8(1);
    w.write_i32(minimum_level);
    w.into_bytes()
}
