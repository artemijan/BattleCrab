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

/// Port of `ExShowSharingLocationUi`: the share window and its L-Coin fee.
pub fn ex_show_sharing_location_ui(cost: i64) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_SHARED_POSITION_SHARING_UI);
    w.write_i64(cost);
    w.into_bytes()
}

/// Port of `ExShowSharedLocationTeleportUi`: one shared location — who shared
/// it, its id, the teleports left, a fixed 150, the spot, and the fee.
pub fn ex_show_shared_location_teleport_ui(
    name: &str,
    id: i32,
    count: i32,
    (x, y, z): (i32, i32, i32),
    cost: i64,
) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_SHARED_POSITION_TELEPORT_UI);
    w.write_sized_string(name);
    w.write_i32(id);
    w.write_i32(count);
    w.write_i16(150);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.write_i64(cost);
    w.into_bytes()
}

/// `ExRaidBossSpawnInfo` (0xFE:0x1BC): a respawn factor of 0, then each
/// boss id with its `RaidBossStatus` ordinal (`DEAD` 0, `ALIVE` 1, `COMBAT`
/// 2) and a dead time of 0.
pub fn ex_raid_boss_spawn_info(statuses: &[(i32, i32)]) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_RAID_BOSS_SPAWN_INFO);
    w.write_i32(0);
    w.write_i32(statuses.len() as i32);
    for &(id, status) in statuses {
        w.write_i32(id);
        w.write_i32(status);
        w.write_i32(0);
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
