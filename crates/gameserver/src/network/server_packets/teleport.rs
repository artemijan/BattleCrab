//! The client teleport window's packets (`serverpackets/teleports`).

use super::opcodes;

/// Port of `ExShowTeleportUi`: open the client's teleport window. No body.
pub fn ex_show_teleport_ui() -> Vec<u8> {
    super::ex(opcodes::EX_SHOW_TELEPORT_UI).into_bytes()
}

/// Port of `ExTeleportFavoritesList`: the window's starred teleport ids.
pub fn ex_teleport_favorites_list(enable: bool, teleports: &[i32]) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_TELEPORT_FAVORITES_LIST);
    w.write_u8(u8::from(enable));
    w.write_i32(teleports.len() as i32);
    for &id in teleports {
        w.write_i32(id);
    }
    w.into_bytes()
}

/// Port of `ExRaidTeleportInfo`: whether the day's free raid trip is spent
/// (Java names it `_available`, but it is true within a day of the last one).
pub fn ex_raid_teleport_info(available: bool) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_RAID_TELEPORT_INFO);
    w.write_i32(i32::from(available));
    w.into_bytes()
}
