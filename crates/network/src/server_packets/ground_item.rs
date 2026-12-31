//! Ground-item packets (Classic layouts): `SpawnItem` (an item already lying in
//! view when you enter its region), `DropItem` (a fresh drop, with the toss
//! animation from a dropper), and `GetItem` (the pickup animation). The
//! trailing bytes are the dropped instance's augmentation flag and soul
//! crystal option count (`getSpecialAbilities().size()`); both are 0 for a
//! new item or a monster's drop.

use super::opcodes;
use commons::network::{
    Field::{I32, I64, U8},
    Opcode,
};

/// A ground item's wire fields.
pub struct GroundItemView {
    pub object_id: i32,
    pub display_id: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub stackable: bool,
    pub count: i64,
    pub enchant: i32,
    /// `getAugmentation() != null`.
    pub augmented: bool,
    /// `getSpecialAbilities().size()`: the filled regular soul crystal slots.
    pub special_abilities: u8,
}

/// `serverpackets/SpawnItem` — the item is already on the ground; no toss
/// animation.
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
        I32(0), // c2
        U8(it.enchant.cast_unsigned() as u8),
        U8(u8::from(it.augmented)),
        U8(it.special_abilities),
    ])
}

/// `serverpackets/DropItem` — a fresh drop tossed from `dropper_object_id`.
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
        U8(it.enchant.cast_unsigned() as u8),
        U8(u8::from(it.augmented)),
        U8(it.special_abilities),
    ])
}

/// `serverpackets/GetItem` — `player_object_id` picks up the item at (x,y,z).
#[must_use]
pub fn get_item(player_object_id: i32, item_object_id: i32, x: i32, y: i32, z: i32) -> Vec<u8> {
    opcodes::GET_ITEM.ints(&[player_object_id, item_object_id, x, y, z])
}
