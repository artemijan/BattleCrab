//! The relic window: the login restore's skills, collection bonuses and
//! combat power, the window's packets, and the active relic.

use super::*;
use crate::db::{RelicCollectionRow, RelicRow};
use crate::game_loop::character::relics;
use crate::game_loop::helpers::{player_var_int, set_player_var_int};
use crate::model::components::player::PlayerRelics;
use crate::model::components::skills::{OptionSkills, SkillBook};
use crate::model::components::stats::CombatPower;
use crate::network::server_packets::opcodes;
use commons::network::PacketReader;

const PLAYER: i32 = 4101;
/// Common and Enhanced Princess Molrang Doll, family 1, skill 50702.
const MOLRANG: i32 = 1;
const MOLRANG_ENHANCED: i32 = 2;
/// Common Deiman Doll, skill 50703.
const DEIMAN: i32 = 3;
/// Mythic Glakias Doll: skill 50579 at levels 6 to 9, 72 combat power.
const GLAKIAS_MYTHIC: i32 = 96;
/// "Idol Doll I": six relics, option 96595.
const IDOL_DOLL_I: i32 = 1;
const IDOL_DOLL_I_RELICS: [i32; 6] = [1, 3, 5, 7, 27, 9];

fn relic_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    let rx = ingame_player(&mut world, 1, PLAYER, 78000, 148000, -3500);
    (world, rx)
}

fn relic(relic_id: i32, level: i32) -> RelicRow {
    RelicRow {
        relic_id,
        level,
        count: 0,
        index: 0,
        summon_time: 0,
    }
}

fn set_relics(world: &mut World, relics: Vec<RelicRow>, collections: Vec<RelicCollectionRow>) {
    let r = world
        .objects
        .get_component_mut::<PlayerRelics>(&PLAYER)
        .unwrap();
    r.relics = relics;
    r.collections = collections;
}

fn idol_doll_i(count: usize) -> Vec<RelicCollectionRow> {
    IDOL_DOLL_I_RELICS[..count]
        .iter()
        .enumerate()
        .map(|(index, &relic_id)| RelicCollectionRow {
            collection_id: IDOL_DOLL_I,
            relic_id,
            level: 0,
            index: index as i32,
        })
        .collect()
}

fn option_skill(world: &World, skill_id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<OptionSkills>(&PLAYER)
        .and_then(|o| o.0.get(&skill_id).copied())
}

fn book_skill(world: &World, skill_id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<SkillBook>(&PLAYER)
        .and_then(|b| b.0.get(&skill_id).copied())
}

fn has_option(world: &World, option_id: i32) -> bool {
    crate::game_loop::skills::effects::buffs_snapshot(world, PLAYER, |b| Some(b.skill_id))
        .contains(&(-1_000_000 - option_id))
}

fn ex_bodies(out: &[Vec<u8>], sub: i16) -> Vec<Vec<u8>> {
    out.iter()
        .filter(|p| is_ex(p, sub))
        .map(|p| p[3..].to_vec())
        .collect()
}

#[test]
fn the_login_restore_gives_the_family_skills_and_the_collection_bonuses() {
    let (mut world, _rx) = relic_world();
    set_relics(
        &mut world,
        vec![
            relic(MOLRANG, 0),
            relic(MOLRANG_ENHANCED, 0),
            relic(DEIMAN, 0),
            relic(GLAKIAS_MYTHIC, 2),
        ],
        idol_doll_i(6),
    );
    relics::on_enter_world(&mut world, PLAYER);
    // The family's best is the Enhanced one, at its skill level 2.
    assert_eq!(option_skill(&world, 50702), Some(2));
    assert_eq!(option_skill(&world, 50703), Some(1));
    assert_eq!(option_skill(&world, 50579), Some(8), "+2 Glakias");
    assert!(has_option(&world, 96595));
    let cp = world.objects.get_component::<CombatPower>(&PLAYER).unwrap();
    assert_eq!((cp.relic_effect, cp.relic_collection), (1 + 72, 0));
    assert!(cp.send_pending);

    // Five of six registered: no option.
    let (mut world, _rx) = relic_world();
    set_relics(&mut world, vec![relic(MOLRANG, 0)], idol_doll_i(5));
    relics::on_enter_world(&mut world, PLAYER);
    assert!(!has_option(&world, 96595));
}

#[test]
fn the_login_lists() {
    let (world, _rx) = relic_world();
    let held = PlayerRelics {
        relics: vec![
            relic(MOLRANG, 0),
            RelicRow {
                index: 300,
                ..relic(DEIMAN, 0)
            },
        ],
        collections: idol_doll_i(6),
    };
    let list = crate::network::server_packets::ex_relics_list(&held.relics);
    let mut r = PacketReader::new(&list[3..]);
    let ints: Vec<i32> = std::iter::from_fn(|| r.read_i32()).collect();
    assert_eq!(
        ints,
        [1, 140, 1, MOLRANG, 0, 0],
        "the index-300 one is unconfirmed"
    );

    let info = relics::collection_info_packet(&world, &held);
    let mut r = PacketReader::new(&info[3..]);
    assert_eq!(
        [r.read_i32(), r.read_i32(), r.read_i32(), r.read_i32()],
        [Some(1), Some(82), Some(1), Some(IDOL_DOLL_I)]
    );
    assert_eq!(r.read_u8(), Some(1), "complete");
    assert_eq!(r.read_i32(), Some(6));
    assert_eq!((r.read_i32(), r.read_i32()), (Some(1), Some(0)));
}

#[test]
fn opening_the_window_reports_the_active_relic_and_the_points() {
    let (mut world, mut rx) = relic_world();
    set_relics(&mut world, vec![relic(MOLRANG_ENHANCED, 0)], vec![]);
    set_player_var_int(&mut world, PLAYER, relics::ACTIVE_RELIC, MOLRANG_ENHANCED);
    set_player_var_int(&mut world, PLAYER, &relics::exchange_key(2), 30);
    drain(&mut rx);
    relics::handle_open_ui(&mut world, 1);
    let out = drain(&mut rx);
    let subs: Vec<i16> = out
        .iter()
        .map(|p| i16::from_le_bytes([p[1], p[2]]))
        .collect();
    let mut expected = vec![
        opcodes::EX_RELICS_ACTIVE_INFO,
        opcodes::EX_RELICS_LIST,
        opcodes::EX_RELICS_EXCHANGE_LIST,
        opcodes::EX_RELICS_POINT_INFO,
    ];
    expected.extend([opcodes::EX_RELICS_EXCHANGE; 9]);
    assert_eq!(subs, expected);
    assert_eq!(
        ex_bodies(&out, opcodes::EX_RELICS_ACTIVE_INFO)[0],
        [MOLRANG_ENHANCED.to_le_bytes(), 0i32.to_le_bytes()].concat()
    );
    // Slot 2: grade, points, 165 / 11, 11.
    let points = &ex_bodies(&out, opcodes::EX_RELICS_POINT_INFO)[0];
    let mut r = PacketReader::new(&points[4 + 2 * 16..]);
    assert_eq!(
        [r.read_i32(), r.read_i32(), r.read_i32(), r.read_i32()],
        [Some(2), Some(30), Some(15), Some(11)]
    );
    let exchange = &ex_bodies(&out, opcodes::EX_RELICS_EXCHANGE)[2];
    assert_eq!(
        &exchange[..9],
        [&2i32.to_le_bytes()[..], &[1], &30i32.to_le_bytes()].concat()
    );

    // An active relic no longer held reads as none, and is cleared.
    set_player_var_int(&mut world, PLAYER, relics::ACTIVE_RELIC, DEIMAN);
    relics::handle_open_ui(&mut world, 1);
    let out = drain(&mut rx);
    assert_eq!(ex_bodies(&out, opcodes::EX_RELICS_ACTIVE_INFO)[0], [0u8; 8]);
    assert_eq!(player_var_int(&world, PLAYER, relics::ACTIVE_RELIC, -1), 0);
}

#[test]
fn the_active_relic_stores_its_first_skill_a_level_up() {
    let (mut world, mut rx) = relic_world();
    set_relics(
        &mut world,
        vec![relic(MOLRANG, 0), relic(MOLRANG_ENHANCED, 0)],
        vec![],
    );
    relics::on_enter_world(&mut world, PLAYER);
    assert_eq!(option_skill(&world, 50702), Some(2));
    drain(&mut rx);
    relics::handle_active(&mut world, 1, &MOLRANG_ENHANCED.to_le_bytes());
    assert_eq!(
        ex_bodies(&drain(&mut rx), opcodes::EX_RELICS_ACTIVE_INFO)[0],
        [MOLRANG_ENHANCED.to_le_bytes(), 0i32.to_le_bytes()].concat()
    );
    assert_eq!(
        player_var_int(&world, PLAYER, relics::ACTIVE_RELIC, 0),
        MOLRANG_ENHANCED
    );
    // Level 0 + 1, in the book, and out of the unstored map.
    assert_eq!(book_skill(&world, 50702), Some(1));
    assert_eq!(option_skill(&world, 50702), None);

    // An unknown relic does nothing.
    relics::handle_active(&mut world, 1, &9999i32.to_le_bytes());
    assert!(drain(&mut rx).is_empty());
    assert_eq!(
        player_var_int(&world, PLAYER, relics::ACTIVE_RELIC, 0),
        MOLRANG_ENHANCED
    );
}

#[test]
fn the_summon_and_compound_chances() {
    let (mut world, mut rx) = relic_world();
    drain(&mut rx);
    relics::handle_summon_list(&mut world, 1);
    assert_eq!(
        ex_bodies(&drain(&mut rx), opcodes::EX_RELICS_SUMMON_LIST)[0],
        [2i32, 1, 0, 2, 0]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect::<Vec<_>>()
    );

    let prob =
        |world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>, kind: i32, value: i32| {
            let body = [kind.to_le_bytes(), value.to_le_bytes()].concat();
            relics::handle_prob_list(world, 1, &body);
            ex_bodies(&drain(rx), opcodes::EX_RELICS_PROB_LIST)
                .first()
                .map(|b| {
                    let mut r = PacketReader::new(&b[8..]);
                    let n = r.read_i32().unwrap();
                    (0..n)
                        .map(|_| (r.read_i32().unwrap(), r.read_i64().unwrap()))
                        .collect::<Vec<_>>()
                })
        };
    // Every relic summons; the mythic ones come first.
    let summon = prob(&mut world, &mut rx, 0, 0).unwrap();
    assert_eq!(summon.len(), 181);
    assert_eq!(summon[0], (96, 1));
    // Common compounds: the commons, then the enhanced ones.
    let common = prob(&mut world, &mut rx, 1, 1).unwrap();
    assert_eq!(common.len(), 30 + 35);
    assert_eq!(common[0], (MOLRANG, 1_015_380_000));
    assert!(common.contains(&(MOLRANG_ENHANCED, 678_860_000)));
    // No relic is graded NONE or MAX: Java throws and nothing is sent.
    assert!(prob(&mut world, &mut rx, 1, 0).is_none());
    assert!(prob(&mut world, &mut rx, 1, 7).is_none());
    assert!(prob(&mut world, &mut rx, 1, 9).is_none());
}
