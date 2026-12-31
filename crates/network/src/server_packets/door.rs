use super::opcodes;
use commons::network::{
    Field::{I32, Str},
    Opcode,
};
use commons::number::ToNumber;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DoorSiege {
    pub residence: bool,
    /// A residence door whose siege zone is active and whose template shows HP;
    /// the client draws it as attackable.
    pub enemy: bool,
}

/// `max_hp` includes the upgrade ratio.
#[must_use]
pub fn door_status_update(
    door: &data::model::door::Door,
    max_hp: i32,
    open: bool,
    siege: DoorSiege,
) -> Vec<u8> {
    opcodes::DOOR_STATUS_UPDATE.ints(&[
        door.object_id,
        i32::from(!open),
        damage_grade(door.current_hp, max_hp, siege.residence),
        i32::from(siege.enemy),
        door.door_id,
        door.current_hp,
        max_hp,
    ])
}

#[must_use]
pub fn static_object_info_door(
    door: &data::model::door::Door,
    t: &data::door_data::DoorTemplate,
    max_hp: i32,
    open: bool,
    targetable: bool,
    siege: DoorSiege,
) -> Vec<u8> {
    opcodes::STATIC_OBJECT.ints(&[
        door.door_id,
        door.object_id,
        1,
        i32::from(t.targetable || targetable),
        1,
        i32::from(!open),
        i32::from(siege.enemy),
        door.current_hp,
        max_hp,
        i32::from(t.show_hp),
        damage_grade(door.current_hp, max_hp, siege.residence),
    ])
}

#[must_use]
pub fn static_object_info(object: &data::model::static_object::StaticObj) -> Vec<u8> {
    opcodes::STATIC_OBJECT.ints(&[
        object.static_id,
        object.object_id,
        0,
        1,
        object.mesh,
        0,
        0,
        0,
        0,
        0,
        0,
    ])
}

/// The crack grade 0..=6 drawn on the gate, not a percentage: 0 at full HP or
/// for a door of no castle or fortress, 6 when breached.
fn damage_grade(current_hp: i32, max_hp: i32, residence: bool) -> i32 {
    if !residence || max_hp <= 0 {
        return 0;
    }
    let ratio = f64::from(current_hp) / f64::from(max_hp);
    (6.0 - (ratio * 6.0).ceil()).to_i32().clamp(0, 6)
}

#[must_use]
pub fn show_town_map(texture: &str, x: i32, y: i32) -> Vec<u8> {
    opcodes::SHOW_TOWN_MAP.packet(&[Str(&format!("town_map.{texture}")), I32(x), I32(y)])
}

#[must_use]
pub fn ex_colosseum_fence_info(
    object_id: i32,
    state: data::fence_data::FenceState,
    (x, y, z): (i32, i32, i32),
    width: i32,
    length: i32,
) -> Vec<u8> {
    let mut w = 0x03_i16.writer();
    for v in [object_id, state.client_id(), x, y, z, width, length] {
        w.write_i32(v);
    }
    w.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::damage_grade;

    #[test]
    fn the_damage_grade_of_a_residence_door_walks_zero_to_six() {
        for (case, hp, max_hp, residence, grade) in [
            ("untouched", 1000, 1000, true, 0),
            ("still within the top sixth", 900, 1000, true, 0),
            ("the first crack", 800, 1000, true, 1),
            ("half", 500, 1000, true, 3),
            ("one HP is not yet breached", 1, 1000, true, 5),
            ("breached", 0, 1000, true, 6),
            ("a template with no HP can't divide", 0, 0, true, 0),
            ("no residence, at half", 500, 1000, false, 0),
            ("no residence, breached", 0, 1000, false, 0),
        ] {
            assert_eq!(damage_grade(hp, max_hp, residence), grade, "{case}");
        }
    }
}
