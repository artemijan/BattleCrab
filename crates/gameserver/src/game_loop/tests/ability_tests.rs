//! The ability tree (`clientpackets/ability`) on the real tree and skills.

use super::*;
use crate::game_loop::skills::ability;
use data::model::components::player::{ABILITY_POINTS_USED_MAIN_CLASS, PlayerVariables};
use data::model::components::skills::{AbilityLearnRequest, SkillBook};
use network::client_packets::ex_opcodes as exop;
use network::server_packets::sm_ids;

const PLAYER: i32 = 7521;
const HUMAN: i32 = 0;
const PHOENIX_KNIGHT: i32 = 90;
const SIGEL_PHOENIX_KNIGHT: i32 = 148;

/// Guardian's tree (1): row 1 needs nothing spent, row 2 five points.
const SHIELD: i32 = 19233;
const BARRIER: i32 = 19234;
const ARMOR_DEFENSE: i32 = 19237;

const RESET_SP: i64 = 500_000_000;

fn ability_world(level: i32, class: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = quest_test_world();
    world.data = dist::game_data_owned();
    let rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    set_level_race_class(&mut world, PLAYER, level, HUMAN, class);
    (world, rx)
}

fn send(world: &mut World, sub: u16, body: &[u8]) {
    on_packet(world, 1, ex_packet(sub, body));
}

/// `RequestAcquireAbilityList` with everything in the first tree.
fn learn(world: &mut World, skills: &[(i32, i32)]) {
    let mut w = PacketWriter::new();
    w.write_i32(skills.len() as i32);
    w.write_i32(skills.len() as i32);
    for &(id, level) in skills {
        w.write_i32(id);
        w.write_i32(level);
    }
    w.write_i32(0);
    w.write_i32(0);
    send(world, exop::REQUEST_ACQUIRE_ABILITY_LIST, &w.into_bytes());
}

fn knows(world: &World, id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<SkillBook>(&PLAYER)
        .unwrap()
        .0
        .get(&id)
        .copied()
}

fn used(world: &World) -> i32 {
    world
        .objects
        .get_component::<PlayerVariables>(&PLAYER)
        .unwrap()
        .get_int(ABILITY_POINTS_USED_MAIN_CLASS, 0)
}

/// The `ExAcquireAPSkillList` on `rx`: `(enable, points, used, skills)`.
fn ap_list(rx: &mut UnboundedReceiver<bytes::Bytes>) -> Option<(i32, i32, i32, Vec<(i32, i32)>)> {
    drain(rx).into_iter().rev().find_map(|p| {
        if p[0] != server_packets::opcodes::EX
            || i16::from_le_bytes([p[1], p[2]]) != server_packets::opcodes::EX_ACQUIRE_AP_SKILL_LIST
        {
            return None;
        }
        let i32_at = |o: usize| i32::from_le_bytes(p[o..o + 4].try_into().unwrap());
        let n = i32_at(23) as usize;
        let skills = (0..n)
            .map(|k| (i32_at(27 + k * 8), i32_at(31 + k * 8)))
            .collect();
        Some((i32_at(3), i32_at(15), i32_at(19), skills))
    })
}

fn finish(world: &mut World) {
    advance_ticks(world, 10);
}

#[test]
fn the_window_needs_85_and_an_awakened_class() {
    let (mut world, mut rx) = ability_world(84, SIGEL_PHOENIX_KNIGHT);
    send(&mut world, exop::REQUEST_ABILITY_WND_OPEN, &[]);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::REACH_LEVEL_85_TO_USE_THE_ABILITY
    ));

    let (mut world, mut rx) = ability_world(90, PHOENIX_KNIGHT);
    send(&mut world, exop::REQUEST_ABILITY_WND_OPEN, &[]);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THERE_ARE_NO_OTHER_SKILLS_TO_LEARN
    ));

    let (mut world, mut rx) = ability_world(90, SIGEL_PHOENIX_KNIGHT);
    send(&mut world, exop::REQUEST_ABILITY_WND_OPEN, &[]);
    assert_eq!(ap_list(&mut rx), Some((1, 6, 0, vec![])));
}

#[test]
fn learning_spends_points_and_holds_the_request_300ms() {
    let (mut world, mut rx) = ability_world(91, SIGEL_PHOENIX_KNIGHT);
    learn(&mut world, &[(SHIELD, 3), (BARRIER, 2)]);
    assert_eq!(knows(&world, SHIELD), Some(3));
    assert_eq!(knows(&world, BARRIER), Some(2));
    assert_eq!(used(&world), 5);
    let (_, points, spent, skills) = ap_list(&mut rx).unwrap();
    assert_eq!((points, spent), (7, 5));
    assert_eq!(skills.len(), 2);

    // A second learn inside the 300 ms is ignored.
    assert!(world.objects.has_component::<AbilityLearnRequest>(&PLAYER));
    learn(&mut world, &[(SHIELD, 3), (BARRIER, 2), (ARMOR_DEFENSE, 1)]);
    assert_eq!(knows(&world, ARMOR_DEFENSE), None);

    finish(&mut world);
    assert!(!world.objects.has_component::<AbilityLearnRequest>(&PLAYER));
    // Row 2 counts the five points the request names as known.
    learn(&mut world, &[(SHIELD, 3), (BARRIER, 2), (ARMOR_DEFENSE, 1)]);
    assert_eq!(knows(&world, ARMOR_DEFENSE), Some(1));
    assert_eq!(used(&world), 6);
}

#[test]
fn a_row_needs_its_points_spent_in_the_tree() {
    let (mut world, mut rx) = ability_world(95, SIGEL_PHOENIX_KNIGHT);
    learn(&mut world, &[(SHIELD, 1), (ARMOR_DEFENSE, 1)]);
    // Sorted by row: the shield is learned, then the row-2 skill refused.
    assert_eq!(knows(&world, SHIELD), Some(1));
    assert_eq!(knows(&world, ARMOR_DEFENSE), None);
    assert!(has_opcode(
        &drain(&mut rx),
        server_packets::opcodes::ACTION_FAIL
    ));
    assert!(!world.objects.has_component::<AbilityLearnRequest>(&PLAYER));
}

/// A plain subclass has no ability tree, while the dual class has; and with
/// every point spent nothing more is learned.
#[test]
fn a_plain_subclass_or_no_points_learns_nothing() {
    for (dual, learned) in [(false, None), (true, Some(1))] {
        let (mut world, _rx) = ability_world(90, SIGEL_PHOENIX_KNIGHT);
        let p = world.objects.get_component_mut::<Player>(&PLAYER).unwrap();
        p.subclasses = vec![model::SubClass {
            class_id: SIGEL_PHOENIX_KNIGHT,
            class_index: 1,
            level: 90,
            exp: 0,
            sp: 0,
            vitality_points: 0,
            dual,
        }];
        p.class_index = 1;
        learn(&mut world, &[(SHIELD, 1)]);
        assert_eq!(knows(&world, SHIELD), learned, "dual class: {dual}");
    }

    let (mut world, _rx) = ability_world(85, SIGEL_PHOENIX_KNIGHT);
    // One point at 85; spending it leaves none.
    learn(&mut world, &[(SHIELD, 1)]);
    assert_eq!(knows(&world, SHIELD), Some(1));
    finish(&mut world);
    learn(&mut world, &[(SHIELD, 2)]);
    assert_eq!(knows(&world, SHIELD), Some(1));
}

#[test]
fn reset_costs_sp_and_takes_every_ability_skill() {
    let (mut world, mut rx) = ability_world(91, SIGEL_PHOENIX_KNIGHT);
    learn(&mut world, &[(SHIELD, 3), (BARRIER, 2)]);
    finish(&mut world);

    send(&mut world, exop::REQUEST_RESET_ABILITY_POINT, &[]);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_DO_NOT_HAVE_ENOUGH_SP_FOR_THIS
    ));
    assert_eq!(knows(&world, SHIELD), Some(3));
    assert!(!world.objects.has_component::<AbilityLearnRequest>(&PLAYER));

    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .sp = RESET_SP + 7;
    send(&mut world, exop::REQUEST_RESET_ABILITY_POINT, &[]);
    assert_eq!(
        world.objects.get_component::<Player>(&PLAYER).unwrap().sp,
        7
    );
    assert_eq!(knows(&world, SHIELD), None);
    assert_eq!(knows(&world, BARRIER), None);
    // The points come back with the follow-up.
    assert_eq!(used(&world), 5);
    finish(&mut world);
    assert_eq!(used(&world), 0);
    assert_eq!(ap_list(&mut rx).map(|l| l.2), Some(0));
}

#[test]
fn login_drops_ability_skills_the_points_do_not_cover() {
    let (mut world, _rx) = ability_world(91, SIGEL_PHOENIX_KNIGHT);
    world
        .objects
        .get_component_mut::<SkillBook>(&PLAYER)
        .unwrap()
        .0
        .extend([(SHIELD, 3), (BARRIER, 3)]);
    // Two skills at their exact level, one point spent.
    world
        .objects
        .get_component_mut::<PlayerVariables>(&PLAYER)
        .unwrap()
        .set_int(ABILITY_POINTS_USED_MAIN_CLASS, 1);
    assert!(ability::check_ability_skill_count(&mut world, PLAYER));
    assert_eq!(knows(&world, SHIELD), None);
    assert_eq!(knows(&world, BARRIER), None);

    world
        .objects
        .get_component_mut::<SkillBook>(&PLAYER)
        .unwrap()
        .0
        .insert(SHIELD, 3);
    assert!(!ability::check_ability_skill_count(&mut world, PLAYER));
    assert_eq!(knows(&world, SHIELD), Some(3));
}
