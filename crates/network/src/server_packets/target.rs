use super::opcodes;
use commons::network::{
    Field::{I16, I32},
    Opcode,
};

/// Sent to the selecting player only. `color` is player level minus target
/// level for auto-attackable targets, else 0.
#[must_use]
pub fn my_target_selected(target_object_id: i32, color: i16) -> Vec<u8> {
    opcodes::MY_TARGET_SELECTED.packet(&[
        I32(1), // 1 sets a target, 0 clears it.
        I32(target_object_id),
        I16(color),
        I32(0),
    ])
}

/// Never sent to the selecting player, who gets `MyTargetSelected`.
#[must_use]
pub fn target_selected(object_id: i32, target_object_id: i32, x: i32, y: i32, z: i32) -> Vec<u8> {
    opcodes::TARGET_SELECTED.ints(&[object_id, target_object_id, x, y, z, 0])
}

/// Unlike `target_selected`, also sent to the player, who needs it to drop the
/// target UI.
#[must_use]
pub fn target_unselected(object_id: i32, x: i32, y: i32, z: i32) -> Vec<u8> {
    opcodes::TARGET_UNSELECTED.ints(&[object_id, x, y, z, 0])
}
