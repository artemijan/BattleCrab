use super::opcodes;
use commons::network::{
    Field::{Byte, I32, I64, U8},
    Opcode,
};

pub struct GroundItemView {
    pub object_id: i32,
    pub display_id: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub stackable: bool,
    pub count: i64,
    pub enchant: i32,
    pub augmented: bool,
    /// The number of filled regular soul crystal slots.
    pub special_abilities: u8,
}

#[must_use]
pub fn spawn_item(it: &GroundItemView) -> Vec<u8> {
    opcodes::SPAWN_ITEM.packet(&[
        I32(it.object_id),
        I32(it.display_id),
        I32(it.x),
        I32(it.y),
        I32(it.z),
        I32(i32::from(it.stackable)),
        I64(it.count),
        I32(0),
        Byte(it.enchant),
        U8(u8::from(it.augmented)),
        U8(it.special_abilities),
    ])
}

#[must_use]
pub fn drop_item(dropper_object_id: i32, it: &GroundItemView) -> Vec<u8> {
    opcodes::DROP_ITEM.packet(&[
        I32(dropper_object_id),
        I32(it.object_id),
        I32(it.display_id),
        I32(it.x),
        I32(it.y),
        I32(it.z),
        U8(u8::from(it.stackable)),
        I64(it.count),
        U8(0),
        Byte(it.enchant),
        U8(u8::from(it.augmented)),
        U8(it.special_abilities),
    ])
}

#[must_use]
pub fn get_item(player_object_id: i32, item_object_id: i32, x: i32, y: i32, z: i32) -> Vec<u8> {
    opcodes::GET_ITEM.ints(&[player_object_id, item_object_id, x, y, z])
}
