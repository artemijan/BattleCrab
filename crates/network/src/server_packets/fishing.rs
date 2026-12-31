use super::opcodes;
use commons::network::{
    Field::{I32, U8},
    Opcode,
};

#[must_use]
pub fn ex_fishing_start(player_object_id: i32, bait: (i32, i32, i32)) -> Vec<u8> {
    opcodes::EX_FISHING_START.packet(&[
        I32(player_object_id),
        U8(0xFF),
        I32(bait.0),
        I32(bait.1),
        I32(bait.2),
        U8(1), // 0 newbie, 1 normal, 2 night.
    ])
}

/// `reason`: 0 lose, 1 win, 2 stop.
#[must_use]
pub fn ex_fishing_end(player_object_id: i32, reason: u8) -> Vec<u8> {
    opcodes::EX_FISHING_END.packet(&[I32(player_object_id), U8(reason)])
}

#[must_use]
pub fn ex_auto_fish_available(available: bool) -> Vec<u8> {
    opcodes::EX_AUTO_FISH_AVAILABLE.packet(&[U8(u8::from(available))])
}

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
