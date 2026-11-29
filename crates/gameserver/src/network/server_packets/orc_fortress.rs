//! The Orc Fortress's packet (`serverpackets/orcfortress`). The battle lives
//! in `game_loop/siege/orc_fortress.rs`.

use super::{ex, opcodes};

/// `OrcFortressSiegeInfoHUD`: the fortress, 0 waiting or 1 running, the
/// sender's clock and the seconds left.
pub fn ex_aden_fortress_siege_hud_info(
    fortress_id: i32,
    siege_state: i32,
    now_time: i32,
    remain_time: i32,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_ADEN_FORTRESS_SIEGE_HUD_INFO);
    w.write_i32(fortress_id);
    w.write_i32(siege_state);
    w.write_i32(now_time);
    w.write_i32(remain_time);
    w.into_bytes()
}
