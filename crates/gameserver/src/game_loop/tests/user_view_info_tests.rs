//! `ExUserViewInfoParameter`: what `updateUserInfo` adds after `UserInfo`.

use super::*;
use crate::model::components::stats::{CombatStats, StatModifiers};
use crate::model::stats::Stat;

const P: i32 = 3001;

/// `(count, rows)` of the last `ExUserViewInfoParameter` waiting on `rx`.
fn view_info(rx: &mut UnboundedReceiver<bytes::Bytes>) -> Option<(i32, Vec<i32>)> {
    drain(rx)
        .into_iter()
        .rfind(|p| p[0] == 0xFE && i16::from_le_bytes([p[1], p[2]]) == 0x2B0)
        .map(|p| {
            let mut r = commons::network::PacketReader::new(&p[3..]);
            let count = r.read_i32().unwrap();
            let mut rows = Vec::new();
            while let Some(index) = r.read_i16() {
                assert_eq!(index as usize, rows.len(), "the index runs with the rows");
                rows.push(r.read_i32().unwrap());
            }
            (count, rows)
        })
}

/// `broadcastUserInfo` → `updateUserInfo` sends the sheet: Java's count of
/// 185 over its 196 rows, P. Atk. in row 1, a `(getValue(stat, 100) - 100)
/// × 100` row, and an attack trait row that reads 0 at the 1.0 identity.
#[test]
fn the_stat_sheet_follows_user_info() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, P, 0, 0);
    if !world.objects.has_component::<StatModifiers>(&P) {
        world.objects.add_components(&P, StatModifiers::default());
    }
    world
        .objects
        .get_component_mut::<StatModifiers>(&P)
        .unwrap()
        .add
        .insert(Stat::PveDamageTaken, 12.5);
    drain(&mut rx);

    crate::game_loop::character::player_info::broadcast_user_info(&mut world, P);
    let (count, rows) = view_info(&mut rx).expect("sent");
    assert_eq!(count, 185);
    assert_eq!(rows.len(), 196);
    let p_atk = world
        .objects
        .get_component::<CombatStats>(&P)
        .unwrap()
        .p_atk as i32;
    assert_eq!(rows[1], p_atk, "P. Atk. (num.)");
    assert_eq!(rows[18], 1200, "PvE Damage: (int) 12.5 × 100");
    assert_eq!(rows[24], 0, "Damage Bonus - Sword at the identity");
}

/// The `updateUserInfo` callers send it too; a plain `UserInfo` does not.
#[test]
fn only_update_user_info_sends_the_sheet() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, P, 0, 0);
    drain(&mut rx);
    crate::game_loop::character::player_info::send_user_info(&mut world, P);
    assert!(view_info(&mut rx).is_none());
    crate::game_loop::character::player_info::update_user_info(&mut world, P);
    assert!(view_info(&mut rx).is_some());
}
