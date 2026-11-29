//! The VIP window (Java `serverpackets/vip` and `ExBRNewIconCashBtnWnd`).

use commons::network::PacketWriter;

use super::opcodes;

fn ex(opcode: i16) -> PacketWriter {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcode);
    w
}

/// `ReceiveVipInfo`'s fields, read from the player as Java's constructor
/// does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VipInfo {
    pub tier: i32,
    pub points: i64,
    /// Seconds until the tier expires.
    pub duration: i32,
    /// The next tier's required points.
    pub next_level_points: i64,
    /// This tier's required points.
    pub current_level_points: i64,
    /// This tier's depreciated points.
    pub previous_level_points: i64,
}

/// `ReceiveVipInfo`. Java writes nothing at all with VIP off; the caller
/// checks that.
pub fn receive_vip_info(info: &VipInfo) -> Vec<u8> {
    let mut w = ex(opcodes::EX_VIP_INFO);
    w.write_u8(info.tier as u8);
    w.write_i64(info.points);
    w.write_i32(info.duration);
    w.write_i64(info.next_level_points);
    w.write_i64(info.previous_level_points);
    w.write_u8(info.tier as u8);
    w.write_i64(info.current_level_points);
    w.into_bytes()
}

/// `ReceiveVipLuckyGameInfo`: the adena and L-coins, each cut to a short.
pub fn receive_vip_lucky_game_info(adena: i64, lcoins: i64) -> Vec<u8> {
    let mut w = ex(opcodes::EX_LUCKY_GAME_INFO);
    w.write_u8(1); // Enabled.
    w.write_i16(adena as i16);
    w.write_i16(lcoins as i16);
    w.into_bytes()
}

/// `ExBRNewIconCashBtnWnd(active)`: the store button's "new" mark.
pub fn ex_br_new_icon_cash_btn_wnd(active: i16) -> Vec<u8> {
    let mut w = ex(opcodes::EX_BR_EXIST_NEW_PRODUCT_ACK);
    w.write_i16(active);
    w.into_bytes()
}
