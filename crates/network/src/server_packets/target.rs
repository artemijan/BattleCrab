//! Target selection packets.

use super::opcodes;
use commons::network::{
    Field::{I16, I32},
    Opcode,
};

/// Port of `serverpackets/MyTargetSelected`, sent only to the selecting
/// player. `color` is `player.level - target.level` for auto-attackable
/// targets (tints the target bar by level gap), 0 otherwise.
#[must_use]
pub fn my_target_selected(target_object_id: i32, color: i16) -> Vec<u8> {
    opcodes::MY_TARGET_SELECTED.packet(&[
        I32(1), // 1 a target, 0 clears it
        I32(target_object_id),
        I16(color),
        I32(0),
    ])
}

/// Port of `serverpackets/TargetSelected` — broadcast to other known players,
/// never to the selecting player themselves (they get `MyTargetSelected`).
#[must_use]
pub fn target_selected(object_id: i32, target_object_id: i32, x: i32, y: i32, z: i32) -> Vec<u8> {
    opcodes::TARGET_SELECTED.ints(&[object_id, target_object_id, x, y, z, 0])
}

/// Port of `serverpackets/TargetUnselected` — unlike `target_selected`,
/// Java broadcasts this with includeSelf=true, so the deselecting player
/// receives it too (the client needs it to drop its target UI).
#[must_use]
pub fn target_unselected(object_id: i32, x: i32, y: i32, z: i32) -> Vec<u8> {
    opcodes::TARGET_UNSELECTED.ints(&[object_id, x, y, z, 0])
}
