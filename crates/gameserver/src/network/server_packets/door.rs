//! Door and static-object packets.

use commons::network::PacketWriter;

use super::opcodes;

/// A door's siege standing, which `Door.getCastle()`/`getFort()` resolve by
/// the residence siege zone the door stands in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DoorSiege {
    /// The door belongs to a castle or fortress.
    pub residence: bool,
    /// Java `Door.isEnemy()`: a residence door whose siege zone is active and
    /// whose template shows HP — the client draws it as attackable.
    pub enemy: bool,
}

/// Port of `serverpackets/DoorStatusUpdate`.
/// `max_hp` is `Door.getMaxHp()`, the upgrade ratio included.
pub fn door_status_update(
    door: &crate::model::door::Door,
    max_hp: i32,
    open: bool,
    siege: DoorSiege,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::DOOR_STATUS_UPDATE);
    w.write_i32(door.object_id);
    w.write_i32(!open as i32); // "isClosed"
    w.write_i32(damage_grade(door.current_hp, max_hp, siege.residence)); // getDamage()
    w.write_i32(siege.enemy as i32); // isEnemy
    w.write_i32(door.door_id);
    w.write_i32(door.current_hp);
    w.write_i32(max_hp);
    w.into_bytes()
}

/// Port of `serverpackets/StaticObjectInfo`'s door constructor (`type = 1`,
/// mesh index 1 — `Door._meshindex` default): `new StaticObjectInfo(door,
/// targetable)`, `_isTargetable = door.isTargetable() || targetable`.
/// `Door.sendInfo` passes false; `DoorShiftClick` passes `isGM()`, and
/// `broadcastStatusUpdate` true for a GM or a residence door.
pub fn static_object_info_door(
    door: &crate::model::door::Door,
    t: &crate::data::door_data::DoorTemplate,
    max_hp: i32,
    open: bool,
    targetable: bool,
    siege: DoorSiege,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::STATIC_OBJECT);
    w.write_i32(door.door_id); // staticObjectId
    w.write_i32(door.object_id);
    w.write_i32(1); // type: door
    w.write_i32((t.targetable || targetable) as i32);
    w.write_i32(1); // mesh index
    w.write_i32(!open as i32); // isClosed
    w.write_i32(siege.enemy as i32); // isEnemy
    w.write_i32(door.current_hp);
    w.write_i32(max_hp); // max HP
    w.write_i32(t.show_hp as i32);
    w.write_i32(damage_grade(door.current_hp, max_hp, siege.residence));
    w.into_bytes()
}

/// Port of `serverpackets/StaticObjectInfo`'s StaticObject constructor —
/// Java hardcodes type 0/targetable/no HP for the decoration kind regardless
/// of the template's `type` attribute.
pub fn static_object_info(object: &crate::model::static_object::StaticObj) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::STATIC_OBJECT);
    w.write_i32(object.static_id);
    w.write_i32(object.object_id);
    w.write_i32(0); // type
    w.write_i32(1); // targetable
    w.write_i32(object.mesh);
    w.write_i32(0); // isClosed
    w.write_i32(0); // isEnemy
    w.write_i32(0); // current HP
    w.write_i32(0); // max HP
    w.write_i32(0); // showHp
    w.write_i32(0); // damage grade
    w.into_bytes()
}

/// Java `Door.getDamage()`: 0 for a door of no castle or fortress, else
/// `6 - ceil(cur / max * 6)` clamped to `0..=6` — the crack grade the client
/// draws on the gate mesh, not a percentage. A full-HP gate is 0, a breached
/// one 6.
fn damage_grade(current_hp: i32, max_hp: i32, residence: bool) -> i32 {
    if !residence || max_hp <= 0 {
        return 0;
    }
    let ratio = current_hp as f64 / max_hp as f64;
    ((6.0 - (ratio * 6.0).ceil()) as i32).clamp(0, 6)
}

/// Port of `serverpackets/ShowTownMap`: a map post's picture.
pub fn show_town_map(texture: &str, x: i32, y: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::SHOW_TOWN_MAP);
    w.write_string(&format!("town_map.{texture}"));
    w.write_i32(x);
    w.write_i32(y);
    w.into_bytes()
}

/// `ExColosseumFenceInfo` (0xFE 0x03): a fence `width` by `length` around
/// `pos`.
pub fn ex_colosseum_fence_info(
    object_id: i32,
    state: crate::data::fence_data::FenceState,
    (x, y, z): (i32, i32, i32),
    width: i32,
    length: i32,
) -> Vec<u8> {
    let mut w = super::ex(0x03);
    for v in [object_id, state.client_id(), x, y, z, width, length] {
        w.write_i32(v);
    }
    w.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::damage_grade;

    /// Java `Door.getDamage()` — `6 - ceil(cur/max * 6)`. The `ceil` means the
    /// grade is a *sixth*, not a percentage: the first crack only appears once
    /// the gate is below 5/6 HP, and a gate on its last hit point still shows 5.
    #[test]
    fn the_damage_grade_walks_zero_to_six() {
        assert_eq!(damage_grade(1000, 1000, true), 0, "untouched");
        assert_eq!(
            damage_grade(900, 1000, true),
            0,
            "still within the top sixth"
        );
        assert_eq!(damage_grade(800, 1000, true), 1, "the first crack");
        assert_eq!(damage_grade(500, 1000, true), 3, "half");
        assert_eq!(damage_grade(1, 1000, true), 5, "one HP is not yet breached");
        assert_eq!(damage_grade(0, 1000, true), 6, "breached");
        // Defensive: a template with no HP can't divide.
        assert_eq!(damage_grade(0, 0, true), 0);
    }

    /// `if (getCastle() == null && getFort() == null) return 0`: a door of no
    /// residence never shows cracks, whatever its HP.
    #[test]
    fn a_door_of_no_residence_has_no_damage_grade() {
        assert_eq!(damage_grade(0, 1000, false), 0);
        assert_eq!(damage_grade(500, 1000, false), 0);
    }
}
