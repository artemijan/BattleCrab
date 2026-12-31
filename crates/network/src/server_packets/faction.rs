//! The factions window. The flow lives in
//! `game_loop::character::faction`.

use super::opcodes;
use commons::network::Opcode;
use commons::number::ToNumber;

/// `ExFactionInfo`: id, amity level and progress to the next of every
/// faction; `open` brings the window up.
#[must_use]
pub fn ex_faction_info(player: i32, open: bool, factions: &[(i32, i32, f32)]) -> Vec<u8> {
    let mut w = opcodes::EX_FACTION_INFO.writer();
    w.write_i32(player);
    w.write_u8(u8::from(open));
    w.write_i32(factions.len().to_i32());
    for &(id, level, progress) in factions {
        w.write_byte(id);
        w.write_short(level);
        w.write_f32(progress);
    }
    w.into_bytes()
}
