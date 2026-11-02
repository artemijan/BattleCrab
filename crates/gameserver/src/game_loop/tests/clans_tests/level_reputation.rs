//! `PlayableStat.addReputationToClanBasedOnLevel`: a member's new levels pay
//! the clan reputation once each, from clan level 3.

use super::*;
use crate::model::components::player::{LAST_PLEDGE_REPUTATION_LEVEL, PlayerVariables};

const CLAN: i32 = 78;
const A: i32 = 3001;

fn exp_to(world: &mut World, level: i32) {
    let need = world.data.experience.exp_for_level(level)
        - world.objects.get_component::<Player>(&A).unwrap().exp;
    game_loop::death::add_exp_and_sp(world, A, need as f64, 0.0, false);
    assert_eq!(
        world.objects.get_component::<Player>(&A).unwrap().level,
        level
    );
}

fn mark(world: &World) -> i32 {
    world
        .objects
        .get_component::<PlayerVariables>(&A)
        .unwrap()
        .get_int(LAST_PLEDGE_REPUTATION_LEVEL, 0)
}

/// Levels 20–22 pay 4 each from a level-3 clan; a level already paid pays
/// nothing again, so a delevel and relevel earns nothing.
#[test]
fn new_levels_pay_the_clan_once() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, A, 0, 0);
    install_clan(&mut world, CLAN, &[A]);
    world.clans.get_mut(&CLAN).unwrap().level = 3;
    drain(&mut rx);

    exp_to(&mut world, 22);
    assert_eq!(world.clans[&CLAN].reputation_score, 12);
    assert_eq!(mark(&world), 22);
    let sm = server_packets::system_message_with(
        server_packets::sm_ids::CLAN_REPUTATION_POINTS_S1,
        &[server_packets::SmParam::Int(12)],
    );
    assert!(drain(&mut rx).contains(&sm));

    game_loop::death::remove_exp_and_sp(&mut world, A, 1, 0);
    exp_to(&mut world, 22);
    assert_eq!(world.clans[&CLAN].reputation_score, 12, "22 was paid");

    exp_to(&mut world, 26);
    assert_eq!(world.clans[&CLAN].reputation_score, 12 + 4 * 3 + 8);
}

/// Below clan level 3 nothing is paid, but the levels still count as used —
/// as they do for a player with no clan at all.
#[test]
fn a_low_clan_or_none_uses_the_levels_up() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, A, 0, 0);
    install_clan(&mut world, CLAN, &[A]);
    world.clans.get_mut(&CLAN).unwrap().level = 2;

    exp_to(&mut world, 21);
    assert_eq!(world.clans[&CLAN].reputation_score, 0);
    assert_eq!(mark(&world), 21);

    world.clans.get_mut(&CLAN).unwrap().level = 3;
    world
        .objects
        .get_component_mut::<Player>(&A)
        .unwrap()
        .clan_id = 0;
    exp_to(&mut world, 22);
    assert_eq!(mark(&world), 22);
    world
        .objects
        .get_component_mut::<Player>(&A)
        .unwrap()
        .clan_id = CLAN;
    exp_to(&mut world, 23);
    assert_eq!(world.clans[&CLAN].reputation_score, 4, "only 23 is new");
}
