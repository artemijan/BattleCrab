//! The Olympiad bouts on the real datapack: the stadium's clock, the verdicts,
//! the spectators and what is refused inside.

use super::*;

use crate::game_loop::helpers::{instance_of, is_dead};
use crate::game_loop::olympiad::{self, matches};
use crate::game_loop::skills::cast::handle_request_magic_skill_use;
use crate::game_loop::space::position::pos_of;
use data::model::Player;
use data::model::components::player::{LastFolkNpc, OlympiadObserver};
use data::model::olympiad::{CompetitionType, DEFAULT_POINTS, MatchState, NobleStats};
use network::server_packets::sm_ids;

const ONE: i32 = 7501;
const TWO: i32 = 7502;
const GUEST: i32 = 7503;
const HOME: (i32, i32, i32) = (82698, 148638, -3473);

type Rx = UnboundedReceiver<bytes::Bytes>;

/// Two nobles in Giran with 50 points each, and the window open.
fn oly_world() -> (World, Rx, Rx, db::CmdRx) {
    let (mut world, _tx, db_rx, _l) = test_world();
    world.data = dist::game_data_owned();
    let one = noble(&mut world, 1, ONE);
    let two = noble(&mut world, 2, TWO);
    world.olympiad.in_comp_period = true;
    world.olympiad.comp_end_tick = world.tick + 100_000;
    (world, one, two, db_rx)
}

fn noble(world: &mut World, client: u32, oid: i32) -> Rx {
    let rx = ingame_player(world, client, oid, HOME.0, HOME.1, HOME.2);
    set_level_class(world, oid, 85, 148);
    world
        .objects
        .get_component_mut::<Player>(&oid)
        .unwrap()
        .is_noble = true;
    let mut n = NobleStats::fresh(148, format!("N{oid}"), DEFAULT_POINTS);
    n.points = 50;
    world.olympiad.nobles.insert(oid, n);
    rx
}

fn state(world: &World) -> Option<MatchState> {
    world.olympiad.match_in(0).map(|m| m.state)
}

/// Let the stadium's clock run until `until`.
fn run_until(world: &mut World, until: Option<MatchState>) {
    for _ in 0..8000 {
        if state(world) == until {
            return;
        }
        advance_ticks(world, 1);
    }
    panic!("stuck in {:?}", state(world));
}

fn start(world: &mut World) {
    matches::start_match(world, 0, CompetitionType::NonClassed, ONE, TWO);
}

fn to_battle(world: &mut World) {
    start(world);
    run_until(world, Some(MatchState::BattleInProgress));
    appear(world);
}

/// The clients are through with their loading screens.
fn appear(world: &mut World) {
    for oid in [ONE, TWO] {
        world
            .objects
            .get_component_mut::<Player>(&oid)
            .unwrap()
            .teleporting = false;
    }
}

/// Back in Giran; a teleport sets one down a little above the ground.
fn at_home(world: &World, oid: i32) -> bool {
    pos_of(world, oid).is_some_and(|(x, y, _)| (x, y) == (HOME.0, HOME.1))
}

fn hit(world: &mut World, attacker: i32, target: i32, damage: f64) {
    let hit = combat::DamageHit::SKILL;
    combat::apply_physical_damage(world, attacker, target, damage, hit);
}

fn points(world: &World, oid: i32) -> i32 {
    world.olympiad.nobles[&oid].points
}

/// The whole evening of one bout: two minutes' notice, the arena, the minute
/// behind the doors, the fight, the fall and the way home.
#[test]
fn a_bout_from_the_notice_to_the_way_home() {
    let (mut world, mut one, mut two, mut db_rx) = oly_world();
    start(&mut world);
    advance_ticks(&mut world, 11);
    assert!(has_sm(&drain(&mut one), 1492), "two minutes' notice");
    assert!(at_home(&world, ONE));
    assert!(!matches::in_match(&world, ONE));

    run_until(&mut world, Some(MatchState::BattleCountdownFirst));
    let instance = instance_of(&world, ONE);
    assert!(instance != 0 && instance == instance_of(&world, TWO));
    assert_eq!(pos_of(&world, ONE).unwrap().0, -89597);
    assert_eq!(pos_of(&world, TWO).unwrap().0, -86544);
    assert!(matches::is_held_back(&world, ONE));
    let buffers = |world: &World| {
        world
            .instances
            .get(instance)
            .unwrap()
            .npcs
            .iter()
            .filter(|&&n| {
                crate::game_loop::npc::npc_id_of(world, n)
                    == Some(olympiad::stadium::OLYMPIAD_BUFFER)
            })
            .count()
    };
    assert_eq!(buffers(&world), 2);

    drain(&mut one);
    run_until(&mut world, Some(MatchState::BattleInProgress));
    assert!(has_sm(
        &drain(&mut one),
        sm_ids::THE_MATCH_HAS_STARTED_FIGHT
    ));
    assert!(matches::is_fighting(&world, ONE));
    assert_eq!(buffers(&world), 0);
    drain_db(&mut db_rx);
    appear(&mut world);

    hit(&mut world, ONE, TWO, 1.0e9);
    assert!(is_dead(&world, TWO));
    run_until(&mut world, Some(MatchState::TeleportToTown));
    assert!(has_sm(
        &drain(&mut two),
        sm_ids::CONGRATULATIONS_C1_YOU_WIN_THE_MATCH
    ));
    assert_eq!((points(&world, ONE), points(&world, TWO)), (60, 40));
    assert!(!is_dead(&world, TWO), "on their feet for the last seconds");
    assert!(matches::is_held_back(&world, ONE));
    let saved = drain_db(&mut db_rx).into_iter().any(|c| {
        matches!(
            c,
            db::DbCommand::SaveOlympiadFight {
                char_ids: [ONE, TWO],
                winner: 1,
                classed: false,
                ..
            }
        )
    });
    assert!(saved, "the fight is on record");

    run_until(&mut world, None);
    for oid in [ONE, TWO] {
        assert!(at_home(&world, oid));
        assert_eq!(instance_of(&world, oid), 0);
        assert!(!matches::in_match(&world, oid));
    }
}

/// A subclass when the arena is ready: ten points, and nobody moves (F259).
#[test]
fn the_unfit_lose_points_and_nobody_travels() {
    let (mut world, mut one, _two, _db) = oly_world();
    start(&mut world);
    world
        .objects
        .get_component_mut::<Player>(&TWO)
        .unwrap()
        .class_index = 1;
    run_until(&mut world, None);
    assert_eq!((points(&world, ONE), points(&world, TWO)), (50, 40));
    assert_eq!(world.olympiad.nobles[&ONE].comp_done, 0);
    assert!(at_home(&world, ONE));
    assert!(has_sm(
        &drain(&mut one),
        sm_ids::YOUR_OPPONENT_DOES_NOT_MEET_THE_REQUIREMENTS_TO_DO_BATTLE_THE_MATCH_HAS_BEEN_CANCELLED
    ));
}

/// Whoever leaves the world mid-bout loses it, and is saved where they were
/// before it (F259).
#[test]
fn a_fighter_who_leaves_loses_and_is_saved_at_home() {
    let (mut world, _one, _two, _db) = oly_world();
    to_battle(&mut world);
    matches::on_leave_world(&mut world, TWO);
    assert!(at_home(&world, TWO));
    assert_eq!(instance_of(&world, TWO), 0);
    run_until(&mut world, Some(MatchState::TeleportToTown));
    assert_eq!((points(&world, ONE), points(&world, TWO)), (60, 40));
    assert_eq!(world.olympiad.nobles[&TWO].comp_lost, 1);
    run_until(&mut world, None);
    assert!(at_home(&world, ONE));
}

/// A fighter sent to jail is out of the bout and stays in jail.
#[test]
fn a_jailed_fighter_forfeits() {
    let (mut world, _one, _two, _db) = oly_world();
    to_battle(&mut world);
    matches::on_jailed(&mut world, TWO);
    assert!(!matches::in_match(&world, TWO));
    assert_eq!(instance_of(&world, TWO), 0);
    let before = pos_of(&world, TWO);
    run_until(&mut world, None);
    assert_eq!(world.olympiad.nobles[&ONE].comp_won, 1);
    assert_eq!(pos_of(&world, TWO), before, "the port home is not for them");
}

/// What a fighter deals is counted for the case that nobody falls, and only
/// between the two of them.
#[test]
fn damage_between_the_fighters_is_counted() {
    let (mut world, _one, _two, _db) = oly_world();
    to_battle(&mut world);
    let _guest = noble(&mut world, 3, GUEST);
    hit(&mut world, ONE, TWO, 50.0);
    hit(&mut world, GUEST, TWO, 50.0);
    let m = world.olympiad.match_in(0).unwrap();
    assert!(m.fighters[0].damage > 0);
    assert_eq!(m.fighters[1].damage, 0);
    let dealt = m.fighters[0].damage;
    hit(&mut world, TWO, TWO, 50.0);
    assert_eq!(
        world.olympiad.match_in(0).unwrap().fighters[0].damage,
        dealt
    );
}

/// The class draw takes both fighters from one group.
#[test]
fn class_bouts_draw_from_one_group() {
    let (mut world, _one, _two, _db) = oly_world();
    world.cfg.olympiad.classed_participants = 2;
    let _guest = noble(&mut world, 3, GUEST);
    let lists = &mut world.olympiad.class_registers;
    lists.entry(1).or_default().extend([ONE, TWO]);
    lists.entry(2).or_default().insert(GUEST);
    olympiad::handle_game_manager(&mut world);
    assert_eq!(world.olympiad.matches.len(), 1);
    let m = &world.olympiad.matches[0];
    assert_eq!(m.kind, CompetitionType::Classed);
    assert!(m.contains(ONE) && m.contains(TWO));
    assert!(world.olympiad.is_registered(GUEST));
}

/// Ten sweeps with too few waiting, and they are told.
#[test]
fn the_waiting_hear_of_a_delay() {
    let (mut world, mut one, _two, _db) = oly_world();
    world.olympiad.non_class_registers.insert(ONE);
    let delayed = sm_ids::THE_GAMES_MAY_BE_DELAYED_DUE_TO_AN_INSUFFICIENT_NUMBER_OF_PLAYERS_WAITING;
    for _ in 0..9 {
        olympiad::handle_game_manager(&mut world);
    }
    assert!(!has_sm(&drain(&mut one), delayed));
    olympiad::handle_game_manager(&mut world);
    assert!(has_sm(&drain(&mut one), delayed));
}

/// The stands: from the manager only, through the bouts, and back where the
/// spectator came from, by the door or by logging out.
#[test]
fn a_spectator_comes_by_the_manager_and_stays_between_bouts() {
    let (mut world, _one, _two, _db) = oly_world();
    let _rx = noble(&mut world, 3, GUEST);
    olympiad::change_arena(&mut world, 3, GUEST, 0);
    assert!(!olympiad::is_observing(&world, GUEST), "no manager near");

    let manager = crate::game_loop::npc::spawn::spawn_npc_at(
        &mut world,
        31688,
        HOME.0 + 50,
        HOME.1,
        HOME.2,
        0,
    )
    .unwrap();
    world.objects.add_components(&GUEST, LastFolkNpc(manager));
    world.olympiad.non_class_registers.insert(GUEST);
    olympiad::change_arena(&mut world, 3, GUEST, 0);
    assert!(!olympiad::is_observing(&world, GUEST), "on a waiting list");
    world.olympiad.remove_registration(GUEST);
    olympiad::change_arena(&mut world, 3, GUEST, 80);
    assert!(!olympiad::is_observing(&world, GUEST), "no such stadium");

    olympiad::change_arena(&mut world, 3, GUEST, 0);
    assert!(olympiad::is_observing(&world, GUEST));
    start(&mut world);
    run_until(&mut world, Some(MatchState::BattleInProgress));
    assert_eq!(instance_of(&world, ONE), instance_of(&world, GUEST));
    run_until(&mut world, None);
    assert!(world.objects.has_component::<OlympiadObserver>(&GUEST));

    // From the stands to another stadium without the walk.
    olympiad::change_arena(&mut world, 3, GUEST, 1);
    assert_eq!(pos_of(&world, GUEST).unwrap().0, -75503);
    matches::on_leave_world(&mut world, GUEST);
    assert!(at_home(&world, GUEST));
    assert!(!olympiad::is_observing(&world, GUEST));
}

/// The last bouts of the evening are fought to the end before it closes, and
/// nobody stays on the lists (F259).
#[test]
fn the_evening_closes_after_the_last_bout() {
    let (mut world, _one, _two, _db) = oly_world();
    to_battle(&mut world);
    world.olympiad.non_class_registers.insert(GUEST);
    olympiad::handle_comp_end(&mut world);
    assert!(!world.olympiad.in_comp_period, "no more bouts are drawn");
    assert!(state(&world).is_some(), "this one goes on");
    hit(&mut world, ONE, TWO, 1.0e9);
    run_until(&mut world, None);
    advance_ticks(&mut world, 601);
    assert!(!world.olympiad.is_registered(GUEST));
}

/// A hero's page gets the fight at once.
#[test]
fn a_heros_fight_is_added_to_their_page() {
    let (mut world, _one, _two, _db) = oly_world();
    world.olympiad.heroes.push((ONE, 148));
    to_battle(&mut world);
    hit(&mut world, ONE, TWO, 1.0e9);
    run_until(&mut world, Some(MatchState::TeleportToTown));
    let fights = &world.olympiad.hero_fights[&ONE];
    assert_eq!(fights.len(), 1);
    assert_eq!(fights[0].won, Some(true));
    assert!(!world.olympiad.hero_fights.contains_key(&TWO));
}

/// `SkillCaster.checkUseConditions`: a `blockedInOlympiad` skill is refused
/// in the arena with its message. The same skill outside it, and a skill
/// without the flag inside it, are cast.
#[test]
fn a_blocked_skill_is_refused_in_the_arena_only() {
    const BLOCKED: i32 = 93_001;
    const FREE: i32 = 93_002;
    let (mut world, mut one, _two, _db) = oly_world();
    to_battle(&mut world);
    let mut guest = noble(&mut world, 3, GUEST);
    for id in [BLOCKED, FREE] {
        let skill = Skill {
            id,
            hit_time: 4000,
            blocked_in_olympiad: id == BLOCKED,
            ..Default::default()
        };
        learn_skill(&mut world, ONE, &skill);
        learn_skill(&mut world, GUEST, &skill);
    }
    drain(&mut one);
    drain(&mut guest);
    let refused = sm_ids::YOU_CANNOT_USE_THAT_SKILL_IN_A_OLYMPIAD_MATCH;

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(BLOCKED, false));
    assert!(has_sm(&drain(&mut one), refused));
    assert!(!world.objects.has_component::<Casting>(&ONE));

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(FREE, false));
    assert!(!has_sm(&drain(&mut one), refused));
    assert!(world.objects.has_component::<Casting>(&ONE), "no flag");

    handle_request_magic_skill_use(&mut world, 3, &magic_skill_use_body(BLOCKED, false));
    assert!(!has_sm(&drain(&mut guest), refused));
    assert!(world.objects.has_component::<Casting>(&GUEST), "no match");
}

/// `OpNotOlympiad` in a passive block (parity round 11): Harp's Sealed Rune
/// of Power (22695) gives +7 STR outside the arena only. It goes off as the
/// fighter is put in the arena and comes back with the way home — for a
/// clanless fighter too, whom Java leaves without it until the next
/// recalculation.
#[test]
fn a_not_in_olympiad_passive_is_off_for_the_bout() {
    use crate::game_loop::stats::passive_skills;
    use data::model::components::skills::{Buffs, SkillBook};

    const SEALED_RUNE: i32 = 22695;
    let pumped = |world: &World| {
        world
            .objects
            .get_component::<Buffs>(&ONE)
            .is_some_and(|b| b.0.iter().any(|x| x.passive && x.skill_id == SEALED_RUNE))
    };
    let (mut world, _one, _two, _db) = oly_world();
    world
        .objects
        .get_component_mut::<SkillBook>(&ONE)
        .unwrap()
        .0
        .insert(SEALED_RUNE, 1);
    passive_skills::refresh_conditioned_passives(&mut world, ONE);
    assert!(pumped(&world), "in town: on");

    start(&mut world);
    run_until(&mut world, Some(MatchState::BattleCountdownFirst));
    assert!(!pumped(&world), "in the arena: off");

    run_until(&mut world, Some(MatchState::BattleInProgress));
    appear(&mut world);
    hit(&mut world, ONE, TWO, 1.0e9);
    run_until(&mut world, None);
    assert!(at_home(&world, ONE));
    assert!(pumped(&world), "home again: on");
}
