//! The factions window. The flow lives in
//! [`crate::game_loop::character::faction`].

use super::ex;
use super::opcodes;

/// `ExFactionInfo`: id, amity level and progress to the next of every
/// faction; `open` brings the window up.
pub fn ex_faction_info(player: i32, open: bool, factions: &[(i32, i32, f32)]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_FACTION_INFO);
    w.write_i32(player);
    w.write_u8(u8::from(open));
    w.write_i32(factions.len() as i32);
    for &(id, level, progress) in factions {
        w.write_u8(id as u8);
        w.write_i16(level as i16);
        w.write_f32(progress);
    }
    w.into_bytes()
}
