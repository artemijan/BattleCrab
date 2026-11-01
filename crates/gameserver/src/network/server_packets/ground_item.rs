//! Ground-item packets (Essence layouts): `SpawnItem` (an item already lying in
//! view when you enter its region), `DropItem` (a fresh drop, with the toss
//! animation from a dropper), and `GetItem` (the pickup animation). A ground
//! item keeps neither augmentation nor soul crystal options (the instance is
//! reduced to id/count/enchant on the way down), so both trailing bytes are
//! always 0.

use commons::network::PacketWriter;

use super::opcodes;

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
}

/// `serverpackets/SpawnItem` — the item is already on the ground; no toss
/// animation.
pub fn spawn_item(it: &GroundItemView) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::SPAWN_ITEM);
    w.write_i32(it.object_id);
    w.write_i32(it.display_id);
    w.write_i32(it.x);
    w.write_i32(it.y);
    w.write_i32(it.z);
    w.write_i32(it.stackable as i32);
    w.write_i64(it.count);
    w.write_i32(0); // c2
    w.write_u8(it.enchant as u8);
    w.write_u8(0); // augmentation present
    w.write_u8(0); // regular soul crystal option count
    w.write_u8(0);
    w.into_bytes()
}

/// `serverpackets/DropItem` — a fresh drop tossed from `dropper_object_id`.
pub fn drop_item(dropper_object_id: i32, it: &GroundItemView) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::DROP_ITEM);
    w.write_i32(dropper_object_id);
    w.write_i32(it.object_id);
    w.write_i32(it.display_id);
    w.write_i32(it.x);
    w.write_i32(it.y);
    w.write_i32(it.z);
    w.write_u8(it.stackable as u8);
    w.write_i64(it.count);
    w.write_i32(0);
    w.write_u8((it.enchant > 0) as u8);
    w.write_i32(0);
    w.write_u8(it.enchant as u8);
    w.write_u8(0); // augmentation present
    w.write_u8(0); // regular soul crystal option count
    w.write_u8(0);
    w.into_bytes()
}

/// `serverpackets/GetItem` — `player_object_id` picks up the item at (x,y,z).
pub fn get_item(player_object_id: i32, item_object_id: i32, x: i32, y: i32, z: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::GET_ITEM);
    w.write_i32(player_object_id);
    w.write_i32(item_object_id);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(enchant: i32) -> GroundItemView {
        GroundItemView {
            object_id: 1,
            display_id: 57,
            x: 0,
            y: 0,
            z: 0,
            stackable: true,
            count: 10,
            enchant,
        }
    }

    /// `DropItem`: after the count, `d 0, c isEnchanted, d 0`, the
    /// enchant/augment/soul bytes and a closing 0; `SpawnItem` gains the 0.
    #[test]
    fn essence_tails() {
        let drop = drop_item(9, &view(4));
        assert_eq!(drop.len(), 1 + 6 * 4 + 1 + 8 + 4 + 1 + 4 + 4);
        assert_eq!(drop[34..], [0, 0, 0, 0, 1, 0, 0, 0, 0, 4, 0, 0, 0]);
        assert_eq!(drop_item(9, &view(0))[38], 0);
        let spawn = spawn_item(&view(4));
        assert_eq!(spawn.len(), 1 + 5 * 4 + 4 + 8 + 4 + 4);
        assert_eq!(spawn[spawn.len() - 4..], [4, 0, 0, 0]);
    }
}
