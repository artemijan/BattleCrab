//! Fishing packets (G32): `ExFishingStart` / `ExFishingEnd` /
//! `ExUserInfoFishing`. The bob appearing, the reel result, and the
//! self-view fishing flag.

use super::opcodes;
use commons::network::{
    Field::{I32, U8},
    Opcode,
};

/// `ExFishingStart` — the bob lands at `bait`. Broadcast so onlookers see it.
#[must_use]
pub fn ex_fishing_start(player_object_id: i32, bait: (i32, i32, i32)) -> Vec<u8> {
    opcodes::EX_FISHING_START.packet(&[
        I32(player_object_id),
        U8(0xFF), // fish type: `Fishing.castLine` passes -1
        I32(bait.0),
        I32(bait.1),
        I32(bait.2),
        U8(1), // 0 = newbie, 1 = normal, 2 = night
    ])
}

/// `ExFishingEnd` — the line reeled in; `reason` is the `FishingEndReason`
/// (0 = LOSE, 1 = WIN, 2 = STOP).
#[must_use]
pub fn ex_fishing_end(player_object_id: i32, reason: u8) -> Vec<u8> {
    opcodes::EX_FISHING_END.packet(&[I32(player_object_id), U8(reason)])
}

/// `ExAutoFishAvailable` — toggles the client's auto-fish button: `true` from
/// the `FishingZone` poll while the player can fish, `false` on leaving.
#[must_use]
pub fn ex_auto_fish_available(available: bool) -> Vec<u8> {
    opcodes::EX_AUTO_FISH_AVAILABLE.packet(&[U8(u8::from(available))])
}

/// `ExUserInfoFishing` — the self-view fishing flag + bob location (zeroed when
/// not fishing).
#[must_use]
pub fn ex_user_info_fishing(
    player_object_id: i32,
    is_fishing: bool,
    bait: (i32, i32, i32),
) -> Vec<u8> {
    let mut w = opcodes::EX_USER_INFO_FISHING.writer();
    w.write_i32(player_object_id);
    w.write_u8(u8::from(is_fishing));
    let (x, y, z) = if is_fishing { bait } else { (0, 0, 0) };
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.into_bytes()
}
