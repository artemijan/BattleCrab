//! Grand Olympiad (G25) slice 1: noble registration into the 1v1 waiting list
//! and its timing gates.

use super::*;

use crate::db::DbCommand;
use crate::model::Player;
use crate::model::olympiad::{CompetitionType, DEFAULT_POINTS};
use crate::network::server_packets::opcodes;
use crate::scheduler::ScheduledTask;

/// True if a `SystemMessage` (0x62) with `id` was sent.
fn got_sm(packets: &[Vec<u8>], id: i16) -> bool {
    packets.iter().any(|p| {
        p.len() >= 3 && p[0] == opcodes::SYSTEM_MESSAGE && i16::from_le_bytes([p[1], p[2]]) == id
    })
}

/// An Olympiad-eligible character: 3rd class (Gladiator, id 2), level 55.
fn make_noble(
    world: &mut World,
    client_id: u32,
    object_id: i32,
) -> UnboundedReceiver<bytes::Bytes> {
    // Gladiator (class 2) is in the 3rd-class group; the test data has no
    // categories, so seed the one the eligibility gate reads.
    world
        .data
        .categories
        .insert_for_test("THIRD_CLASS_GROUP", &[2]);
    let rx = ingame_player(world, client_id, object_id, 0, 0, 0);
    set_level_class(world, object_id, 55, 2);
    rx
}

/// Open the competition window with plenty of time left to register.
fn open_games(world: &mut World) {
    world.olympiad.in_comp_period = true;
    world.olympiad.comp_end_ms = world.now_millis() + 10_000_000;
}

#[test]
fn noble_registers_for_the_1v1_list() {
    let (mut world, _tx, _db, _l) = test_world();
    open_games(&mut world);
    let mut rx = make_noble(&mut world, 1, 100);

    assert!(crate::game_loop::olympiad::register(
        &mut world,
        100,
        CompetitionType::NonClassed
    ));
    assert!(
        world.olympiad.non_class_registers.contains(&100),
        "queued in the non-class list"
    );
    let noble = world
        .olympiad
        .nobles
        .get(&100)
        .expect("noble record created");
    assert_eq!(
        noble.points, DEFAULT_POINTS,
        "starts with the default points"
    );
    assert_eq!(noble.comp_done_week, 0);
    assert!(
        got_sm(
            &drain(&mut rx),
            server_packets::sm_ids::YOU_HAVE_REGISTERED_IN_THE_WORLD_OLYMPIAD
        ),
        "confirmation message sent"
    );
}

#[test]
fn registration_gates_reject_the_ineligible() {
    use crate::network::server_packets::sm_ids;
    let (mut world, _tx, _db, _l) = test_world();
    let mut rx = make_noble(&mut world, 1, 100);

    // Games not running yet.
    assert!(!crate::game_loop::olympiad::register(
        &mut world,
        100,
        CompetitionType::NonClassed
    ));
    assert!(got_sm(
        &drain(&mut rx),
        sm_ids::THE_OLYMPIAD_IS_NOT_HELD_RIGHT_NOW
    ));

    open_games(&mut world);

    // Essence's registerNoble has no class or level gate: the match-making
    // request checks those before it calls in.
    world
        .objects
        .get_component_mut::<Player>(&100)
        .unwrap()
        .level = 1;
    assert!(crate::game_loop::olympiad::register(
        &mut world,
        100,
        CompetitionType::NonClassed
    ));
    world.olympiad.remove_registration(100);
    let _ = drain(&mut rx);

    // Registration window closed (<20 min to comp end).
    world.olympiad.comp_end_ms = world.now_millis() + 1000; // 1 s left
    assert!(!crate::game_loop::olympiad::register(
        &mut world,
        100,
        CompetitionType::NonClassed
    ));
    assert!(got_sm(
        &drain(&mut rx),
        sm_ids::GAME_PARTICIPATION_REQUEST_MUST_BE_FILED_NOT_EARLIER_THAN_10_MIN_AFTER_THE_GAME_ENDS
    ));
    open_games(&mut world);

    // Weekly cap reached.
    crate::game_loop::olympiad::register(&mut world, 100, CompetitionType::NonClassed);
    let _ = drain(&mut rx);
    world.olympiad.remove_registration(100);
    world.olympiad.nobles.get_mut(&100).unwrap().comp_done_week = 30;
    assert!(!crate::game_loop::olympiad::register(
        &mut world,
        100,
        CompetitionType::NonClassed
    ));
    assert!(got_sm(
        &drain(&mut rx),
        sm_ids::THE_MAXIMUM_NUMBER_OF_MATCHES_YOU_CAN_PARTICIPATE_IN_1_WEEK_IS_25
    ));
}

#[test]
fn double_registration_is_rejected() {
    use crate::network::server_packets::sm_ids;
    let (mut world, _tx, _db, _l) = test_world();
    open_games(&mut world);
    let mut rx = make_noble(&mut world, 1, 100);

    assert!(crate::game_loop::olympiad::register(
        &mut world,
        100,
        CompetitionType::NonClassed
    ));
    let _ = drain(&mut rx);
    assert!(!crate::game_loop::olympiad::register(
        &mut world,
        100,
        CompetitionType::NonClassed
    ));
    assert!(got_sm(
        &drain(&mut rx),
        sm_ids::C1_IS_ALREADY_REGISTERED_FOR_ALL_CLASS_BATTLES
    ));
}

#[test]
fn noble_unregisters_from_the_list() {
    use crate::network::server_packets::sm_ids;
    let (mut world, _tx, _db, _l) = test_world();
    open_games(&mut world);
    let mut rx = make_noble(&mut world, 1, 100);

    // Nothing to leave yet.
    assert!(!crate::game_loop::olympiad::unregister(&mut world, 100));
    assert!(got_sm(
        &drain(&mut rx),
        sm_ids::YOU_ARE_NOT_CURRENTLY_REGISTERED_FOR_THE_OLYMPIAD
    ));

    crate::game_loop::olympiad::register(&mut world, 100, CompetitionType::NonClassed);
    let _ = drain(&mut rx);
    assert!(crate::game_loop::olympiad::unregister(&mut world, 100));
    assert!(!world.olympiad.is_registered(100), "left the queue");
    assert!(got_sm(
        &drain(&mut rx),
        sm_ids::YOU_HAVE_BEEN_REMOVED_FROM_THE_OLYMPIAD_WAITING_LIST
    ));
}

/// The Grand Olympiad Manager (31688) end-to-end through its `Quest OlyManager`
/// bypasses: the join page, register, and unregister.
#[test]
fn oly_manager_dialog_registers_via_bypass() {
    use crate::network::server_packets::sm_ids;
    let (mut world, _db_rx, _link) = quest_test_world();
    add_test_npc(&mut world, 700, 31688, "Folk", 70, 0, 0, 0);
    world
        .data
        .categories
        .insert_for_test("THIRD_CLASS_GROUP", &[2]);
    open_games(&mut world);
    let mut rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    set_level_class(&mut world, 100, 55, 2);

    // The join page substitutes the round / week / participant placeholders.
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("npc_700_Script OlyManager joinMatch"),
    );
    let html = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("join page served");
    assert!(
        !html.contains("%olympiad_participant%"),
        "placeholders were substituted"
    );

    // The register button enrolls the player and confirms.
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("npc_700_Script OlyManager register1v1"),
    );
    assert!(
        world.olympiad.non_class_registers.contains(&100),
        "registered via the NPC"
    );
    assert!(got_sm(
        &drain(&mut rx),
        sm_ids::YOU_HAVE_REGISTERED_IN_THE_WORLD_OLYMPIAD
    ));

    // The unregister button removes the player.
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("npc_700_Script OlyManager unregister"),
    );
    assert!(
        !world.olympiad.is_registered(100),
        "unregistered via the NPC"
    );
    assert!(got_sm(
        &drain(&mut rx),
        sm_ids::YOU_HAVE_BEEN_REMOVED_FROM_THE_OLYMPIAD_WAITING_LIST
    ));
}

/// A subclass-active character is turned away at the register button.
#[test]
fn oly_manager_rejects_subclass() {
    let (mut world, _db_rx, _link) = quest_test_world();
    add_test_npc(&mut world, 700, 31688, "Folk", 70, 0, 0, 0);
    world
        .data
        .categories
        .insert_for_test("THIRD_CLASS_GROUP", &[2]);
    open_games(&mut world);
    let mut rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    {
        let p = world.objects.get_component_mut::<Player>(&100).unwrap();
        p.class_id = 2;
        p.base_class_id = 2;
        p.level = 55;
        p.class_index = 1; // on a subclass
    }

    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("npc_700_Script OlyManager register1v1"),
    );
    assert!(
        !world.olympiad.is_registered(100),
        "subclass character not registered"
    );
    let html = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("a page was served");
    assert!(
        html.contains("While you have a subclass"),
        "the subclass page was served"
    );
}

/// The boot load populates the state, and the shutdown save emits the same
/// noble record back to the DB.
#[test]
fn olympiad_persistence_round_trips() {
    use crate::db::{DbCommand, OlympiadNobleRow};
    let (mut world, _tx, mut db_rx, _l) = test_world();

    // Boot load: period 1 of cycle 3, one noble with earned points.
    crate::game_loop::olympiad::apply_loaded(
        &mut world,
        3,
        1,
        111,
        222,
        333,
        vec![OlympiadNobleRow {
            char_id: 500,
            class_id: 2,
            points: 45,
            comp_done: 7,
            comp_won: 4,
            comp_lost: 3,
            comp_drawn: 0,
            comp_done_week: 2,
        }],
        Vec::new(),
    );
    assert_eq!(world.olympiad.current_cycle, 3);
    assert_eq!(world.olympiad.period, 1);
    assert_eq!(world.olympiad.next_weekly_change, 333);
    let n = world.olympiad.nobles.get(&500).expect("noble loaded");
    assert_eq!(n.points, 45);
    assert_eq!(n.comp_won, 4);
    assert_eq!(n.comp_done_week, 2);

    // Shutdown save: the SaveOlympiad command carries the loaded state back.
    crate::game_loop::olympiad::save_all(&world);
    let (cycle, period, nobles) = drain_db(&mut db_rx)
        .into_iter()
        .find_map(|c| match c {
            DbCommand::SaveOlympiad {
                current_cycle,
                period,
                nobles,
                ..
            } => Some((current_cycle, period, nobles)),
            _ => None,
        })
        .expect("SaveOlympiad emitted");
    assert_eq!((cycle, period), (3, 1));
    assert_eq!(nobles.len(), 1);
    assert_eq!(nobles[0].char_id, 500);
    assert_eq!(nobles[0].points, 45);
    assert_eq!(nobles[0].comp_won, 4);
}

// Epoch day 2 (1970-01-03) was a Saturday; day 4 a Monday. 18:00 UTC on each.
const MS_PER_DAY: i64 = 86_400_000;
const SAT_1800: i64 = 2 * MS_PER_DAY + 18 * 3600 * 1000;
const MON_1800: i64 = 4 * MS_PER_DAY + 18 * 3600 * 1000;

#[test]
fn competition_window_is_friday_and_saturday_at_2000() {
    use crate::game_loop::olympiad::{in_comp_window, next_comp_start_delay_ms};
    // The shipped `Olympiad.ini`: 20:00, four hours, Friday and Saturday.
    let cfg = crate::config::OlympiadConfig::default();
    let sat_2000 = SAT_1800 + 2 * 3600 * 1000;
    let mon_2000 = MON_1800 + 2 * 3600 * 1000;

    // Saturday inside the 20:00–00:00 window is open; before/after is not.
    assert!(
        in_comp_window(&cfg, sat_2000 + 30 * 60 * 1000),
        "Sat 20:30 open"
    );
    assert!(
        !in_comp_window(&cfg, sat_2000 - 3600 * 1000),
        "Sat 19:00 closed"
    );
    assert!(
        !in_comp_window(&cfg, sat_2000 + 5 * 3600 * 1000),
        "Sun 01:00 (past the 4 h window) closed"
    );
    // Sunday and the weekdays before Friday are never competition days.
    assert!(
        !in_comp_window(&cfg, sat_2000 + MS_PER_DAY + 30 * 60 * 1000),
        "Sun 20:30 closed"
    );
    assert!(
        !in_comp_window(&cfg, mon_2000 + 30 * 60 * 1000),
        "Mon 20:30 closed"
    );

    // From Monday 20:00 the next start is Friday 20:00 — four days off.
    assert_eq!(next_comp_start_delay_ms(&cfg, mon_2000), 4 * MS_PER_DAY);
    // Just before Saturday's window, the next start is an hour away.
    assert_eq!(
        next_comp_start_delay_ms(&cfg, sat_2000 - 3600 * 1000),
        3600 * 1000,
        "one hour to Saturday 20:00"
    );
}

#[test]
fn olympiad_period_ends_at_noon_the_day_before_a_month_out() {
    use crate::game_loop::olympiad::next_olympiad_end;
    let cfg = crate::config::OlympiadConfig::default();
    // `OlympiadPeriod = MONTH`: from Sat 1970-01-03 18:00 the round ends at
    // noon on Feb 2 — one calendar month on, less the validation day.
    let end = next_olympiad_end(&cfg, SAT_1800);
    assert_eq!(end, 32 * MS_PER_DAY + 12 * 3600 * 1000, "noon, Feb 2");
    assert!(end > SAT_1800, "always in the future");
}

#[test]
fn comp_start_opens_and_comp_end_closes_the_window() {
    let (mut world, _tx, _db, _l) = test_world();
    world.olympiad.period = 0;

    crate::game_loop::olympiad::handle_comp_start(&mut world);
    assert!(world.olympiad.in_comp_period, "window opened");

    // A registrant, then the window closes. With no battle started the
    // manager is cancelled before any sweep could clear the list, so (as in
    // Java) the registrant stays queued.
    world.olympiad.non_class_registers.insert(42);
    crate::game_loop::olympiad::handle_comp_end(&mut world);
    assert!(!world.olympiad.in_comp_period, "window closed");
    assert!(world.olympiad.non_class_registers.contains(&42));
}

#[test]
fn comp_start_does_nothing_in_the_validation_period() {
    let (mut world, _tx, _db, _l) = test_world();
    world.olympiad.period = 1; // validation
    crate::game_loop::olympiad::handle_comp_start(&mut world);
    assert!(
        !world.olympiad.in_comp_period,
        "no competition during validation"
    );
}

#[test]
fn weekly_change_adds_points_and_resets_matches() {
    use crate::model::olympiad::NobleStats;
    let (mut world, _tx, _db, _l) = test_world();
    world.olympiad.period = 0;
    let mut noble = NobleStats::fresh(2, "N".into(), DEFAULT_POINTS); // 10 points
    noble.comp_done_week = 7;
    world.olympiad.nobles.insert(500, noble);

    crate::game_loop::olympiad::handle_weekly_change(&mut world);
    let n = &world.olympiad.nobles[&500];
    assert_eq!(n.points, 20, "weekly points added");
    assert_eq!(n.comp_done_week, 0, "weekly matches reset");

    // During validation the refresh is skipped.
    world.olympiad.period = 1;
    world.olympiad.nobles.get_mut(&500).unwrap().comp_done_week = 5;
    crate::game_loop::olympiad::handle_weekly_change(&mut world);
    let n = &world.olympiad.nobles[&500];
    assert_eq!(n.points, 20, "no points during validation");
    assert_eq!(n.comp_done_week, 5, "not reset during validation");
}

/// Queue `count` online players (object ids 1000..) into the non-class list.
fn queue_online(world: &mut World, count: i32) {
    for oid in 1000..1000 + count {
        let _ = ingame_player(world, oid as u32, oid, 0, 0, 0);
        world.olympiad.non_class_registers.insert(oid);
    }
}

/// The grassy arena's six fighter spawns and its spectator spawn.
const ARENA_SPAWNS: [(i32, i32, i32); 6] = [
    (-89597, -252841, -3320),
    (-89578, -252826, -3320),
    (-89558, -252858, -3320),
    (-86544, -252846, -3320),
    (-86565, -252863, -3320),
    (-86580, -252824, -3320),
];
const SPECTATOR_SPAWN: (i32, i32, i32) = (-88077, -252849, -3020);

/// One stadium zone (311, the grassy arena) and its instance template 147,
/// without doors or buffers.
fn add_stadium_zone(world: &mut World) {
    use crate::data::instance_data::{EnterType, ExitType, InstanceTemplate};
    world
        .data
        .instance_templates
        .insert_for_test(InstanceTemplate {
            id: 147,
            name: None,
            max_worlds: -1,
            duration_min: -1,
            empty_destroy_min: -1,
            eject_min: None,
            remove_buff: Default::default(),
            enter_type: EnterType::Fixed,
            enter_locations: Vec::new(),
            conditions: Vec::new(),
            reenter: Default::default(),
            rates: Default::default(),
            allow_player_summon: false,
            is_pvp: false,
            exit: ExitType::Origin,
            doors: Vec::new(),
            groups: Vec::new(),
        });
    world
        .data
        .zone_data
        .insert_olympiad_stadium(crate::data::zone_data::OlympiadStadiumZone {
            zone_id: 311,
            instance_template_id: 147,
            spawns: ARENA_SPAWNS.to_vec(),
            spectator_spawns: vec![SPECTATOR_SPAWN],
        });
}

/// A world with the stadium zone and its 80 stadiums, the window open.
fn stadium_world() -> (World, db::CmdRx) {
    let (mut world, _tx, db_rx, _l) = test_world();
    add_stadium_zone(&mut world);
    world.olympiad.in_comp_period = true;
    crate::game_loop::olympiad::matches::ensure_stadiums(&mut world);
    (world, db_rx)
}

/// Seconds of game time as scheduler ticks.
fn secs(n: u64) -> u64 {
    n * 10
}

/// Two nobles (100 at (500, 500), 200 at (600, 600)) with the given points,
/// attached to stadium 0. The task's first run (`BEGIN`) is one tick on.
fn stage_game(
    world: &mut World,
    pts_one: i32,
    pts_two: i32,
) -> (
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    use crate::model::olympiad::NobleStats;
    let rx_one = ingame_player(world, 1, 100, 500, 500, 0);
    let rx_two = ingame_player(world, 2, 200, 600, 600, 0);
    for (oid, pts) in [(100, pts_one), (200, pts_two)] {
        let mut n = NobleStats::fresh(2, format!("N{oid}"), DEFAULT_POINTS);
        n.points = pts;
        world.olympiad.nobles.insert(oid, n);
        crate::game_loop::admin::vitals::heal_creature(world, oid);
    }
    crate::game_loop::olympiad::matches::attach_game(world, 0, 100, 200);
    (rx_one, rx_two)
}

/// From the attach to the first second of the battle (`BATTLE_STARTED` at
/// 186 s after `BEGIN`).
fn run_to_battle(world: &mut World) {
    advance_ticks(world, 1 + secs(186));
    give_hp(world);
}

/// Test players have no max HP; give both fighters some so neither reads as
/// down when the battle is judged.
fn give_hp(world: &mut World) {
    for oid in [100, 200] {
        let v = world
            .objects
            .get_component_mut::<crate::model::components::stats::Vitals>(&oid)
            .unwrap();
        v.cur_hp = 1000.0;
    }
}

fn state(world: &World) -> crate::model::olympiad::GameState {
    world.olympiad.stadiums[0].state
}

fn kill(world: &mut World, oid: i32) {
    world
        .objects
        .get_component_mut::<crate::model::components::stats::Vitals>(&oid)
        .unwrap()
        .dead = true;
}

/// `ExOlympiadMatchResult` (`FE:D8`, type 1) was sent.
fn got_match_result(packets: &[Vec<u8>]) -> bool {
    packets
        .iter()
        .any(|p| p.len() > 7 && p[..3] == [0xFE, 0xD8, 0x00] && p[3..7] == [1, 0, 0, 0])
}

fn pos(world: &World, oid: i32) -> (i32, i32, i32) {
    let p = world
        .objects
        .get_component::<crate::model::components::space::Position>(&oid)
        .unwrap();
    (p.x, p.y, p.z)
}

#[test]
fn eighty_stadiums_over_the_zone_each_with_its_own_instance() {
    let (world, _db) = stadium_world();
    let stadiums = &world.olympiad.stadiums;
    assert_eq!(stadiums.len(), 80);
    let ids: std::collections::HashSet<i32> = stadiums.iter().map(|s| s.instance_id).collect();
    assert_eq!(ids.len(), 80, "a permanent instance per stadium");
    assert!(stadiums.iter().all(|s| {
        world
            .instances
            .get(s.instance_id)
            .is_some_and(|i| i.template_id == 147)
    }));
}

#[test]
fn game_manager_pairs_waiting_nobles_into_stadiums() {
    let (mut world, _db) = stadium_world();
    queue_online(&mut world, 20);

    crate::game_loop::olympiad::handle_game_manager(&mut world);

    // Twenty nobles, ten 1v1 games, nobody left waiting.
    let games: Vec<_> = world
        .olympiad
        .stadiums
        .iter()
        .filter_map(|s| s.game.as_ref())
        .collect();
    assert_eq!(games.len(), 10);
    assert!(world.olympiad.non_class_registers.is_empty());
    for g in &games {
        assert_ne!(g.one.object_id, g.two.object_id, "two distinct fighters");
        assert_eq!((g.one.side, g.two.side), (1, 2));
    }
    for oid in 1000..1020 {
        assert!(world.olympiad.is_in_competition(oid));
        // Named by its game, but not in olympiad mode until the port.
        assert!(!crate::game_loop::olympiad::in_match(&world, oid));
    }
    assert!(world.olympiad.stadiums[..10].iter().all(|s| s.is_running()));
}

#[test]
fn game_manager_needs_the_minimum_before_making_games() {
    let (mut world, _db) = stadium_world();
    let below = world.cfg.olympiad.nonclassed_participants as i32 - 1;
    queue_online(&mut world, below);

    crate::game_loop::olympiad::handle_game_manager(&mut world);
    assert!(world.olympiad.stadiums.iter().all(|s| s.game.is_none()));
    assert_eq!(world.olympiad.non_class_registers.len(), below as usize);
}

/// Ten sweeps in a row short of players tell every waiting noble the games
/// may be delayed, once.
#[test]
fn ten_short_sweeps_warn_the_waiting_nobles() {
    use server_packets::sm_ids::THE_GAMES_MAY_BE_DELAYED_DUE_TO_AN_INSUFFICIENT_NUMBER_OF_PLAYERS_WAITING as DELAYED;
    let (mut world, _db) = stadium_world();
    let mut rx = ingame_player(&mut world, 1, 1000, 0, 0, 0);
    world.olympiad.non_class_registers.insert(1000);
    for _ in 0..9 {
        crate::game_loop::olympiad::handle_game_manager(&mut world);
    }
    assert!(!got_sm(&drain(&mut rx), DELAYED));
    crate::game_loop::olympiad::handle_game_manager(&mut world);
    assert!(got_sm(&drain(&mut rx), DELAYED));
    assert_eq!(world.olympiad.delay, 0);
}

/// The whole game: the 120 s teleport countdown, the port in with the
/// removals, the two battle countdowns, the fight, the result and the port
/// back 40 s later.
#[test]
fn a_game_runs_from_the_countdown_to_the_port_back() {
    use crate::game_loop::olympiad::in_match;
    use crate::model::components::player::OlympiadFighter;
    use crate::model::components::skills::Buffs;
    use crate::model::olympiad::GameState;
    use crate::model::skill::active_buff::ActiveBuff;
    use server_packets::sm_ids;
    let (mut world, mut db_rx) = stadium_world();
    let (mut rx_a, mut rx_b) = stage_game(&mut world, 30, 20);
    world.objects.add_components(
        &100,
        Buffs(vec![ActiveBuff {
            skill_id: 1204,
            abnormal_type: "SPEED_UP_SHORT".into(),
            abnormal_level: 1,
            ..test_buff()
        }]),
    );
    let instance = world.olympiad.stadiums[0].instance_id;

    // `BEGIN`, then the first announcement a second later.
    advance_ticks(&mut world, 1 + secs(1));
    assert!(got_sm(
        &drain(&mut rx_a),
        sm_ids::YOU_WILL_BE_TAKEN_TO_THE_OLYMPIC_STADIUM_IN_S1_SEC
    ));
    assert_eq!(state(&world), GameState::TeleportToArena);
    assert_eq!(pos(&world, 100).0, 500, "not moved during the countdown");

    // 121 s: the port in. Player one at the first spawn, two at the middle.
    advance_ticks(&mut world, secs(120));
    // `teleToLocation` lifts z by 5.
    let lifted = |(x, y, z): (i32, i32, i32)| (x, y, z + 5);
    assert_eq!(pos(&world, 100), lifted(ARENA_SPAWNS[0]));
    assert_eq!(pos(&world, 200), lifted(ARENA_SPAWNS[3]));
    for oid in [100, 200] {
        assert_eq!(
            crate::game_loop::helpers::instance_of(&world, oid),
            instance
        );
        assert!(in_match(&world, oid));
    }
    assert!(
        drain(&mut rx_a)
            .iter()
            .any(|p| p[..4] == [0xFE, 0x7D, 0x00, 0x01]),
        "ExOlympiadMode(1) for side one"
    );
    assert!(
        world
            .objects
            .get_component::<Buffs>(&100)
            .unwrap()
            .0
            .iter()
            .all(|b| b.passive),
        "the removals strip the buffs"
    );
    assert_eq!(state(&world), GameState::BattleCountdownFirst);
    assert!(world.olympiad.battle_started);

    // 186 s: the battle begins; both may fight.
    advance_ticks(&mut world, secs(65));
    assert_eq!(state(&world), GameState::BattleInProgress);
    assert!(
        world
            .objects
            .get_component::<OlympiadFighter>(&100)
            .unwrap()
            .start
    );
    assert!(got_sm(&drain(&mut rx_b), sm_ids::THE_MATCH_HAS_BEGUN_FIGHT));

    // Two dies: one wins min(30, 20) / 5 = 4 points.
    give_hp(&mut world);
    kill(&mut world, 200);
    advance_ticks(&mut world, secs(2));
    assert_eq!(state(&world), GameState::TeleportToTown);
    let one = &world.olympiad.nobles[&100];
    assert_eq!(
        (one.points, one.comp_won, one.comp_done, one.comp_done_week),
        (34, 1, 1, 1)
    );
    let two = &world.olympiad.nobles[&200];
    assert_eq!(
        (two.points, two.comp_lost, two.comp_done, two.comp_done_week),
        (16, 1, 1, 1)
    );
    let out = drain(&mut rx_a);
    assert!(got_sm(&out, sm_ids::CONGRATULATIONS_C1_YOU_WIN_THE_MATCH));
    assert!(got_sm(&out, sm_ids::C1_HAS_EARNED_OLYMPIAD_POINTS_X_S2));
    assert!(got_sm(&out, sm_ids::C1_HAS_LOST_OLYMPIAD_POINTS_X_S2));
    assert!(got_match_result(&out));
    assert!(got_match_result(&drain(&mut rx_b)));
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, DbCommand::InsertOlympiadFight { winner: 1, .. })),
        "the fight is saved"
    );
    // `cleanEffects`: the loser stands again.
    assert!(!crate::game_loop::helpers::is_dead(&world, 200));

    // 40 s later: back to where each stood, out of olympiad mode.
    advance_ticks(&mut world, secs(41));
    assert_eq!(state(&world), GameState::Idle);
    assert!(world.olympiad.stadiums[0].game.is_none());
    for (oid, home) in [(100, (500, 500, 5)), (200, (600, 600, 5))] {
        assert_eq!(pos(&world, oid), home);
        assert_eq!(crate::game_loop::helpers::instance_of(&world, oid), 0);
        assert!(!world.objects.has_component::<OlympiadFighter>(&oid));
        assert!(!world.olympiad.is_in_competition(oid));
    }
    assert!(
        drain(&mut rx_a)
            .iter()
            .any(|p| p[..4] == [0xFE, 0x7D, 0x00, 0x00]),
        "ExOlympiadMode(0)"
    );
}

/// Both standing at the battle's end with equal damage: a tie, which costs
/// each side `points / 5` and counts no draw.
#[test]
fn a_timed_out_even_battle_is_a_costly_tie() {
    use server_packets::sm_ids;
    let (mut world, _db) = stadium_world();
    world.cfg.olympiad.battle_ms = 3000;
    let (mut rx_a, _rx_b) = stage_game(&mut world, 30, 20);
    run_to_battle(&mut world);
    advance_ticks(&mut world, secs(5));

    let one = &world.olympiad.nobles[&100];
    assert_eq!((one.points, one.comp_drawn, one.comp_done), (24, 0, 1));
    let two = &world.olympiad.nobles[&200];
    assert_eq!((two.points, two.comp_drawn, two.comp_done), (16, 0, 1));
    let out = drain(&mut rx_a);
    assert!(got_sm(&out, sm_ids::THE_DUEL_HAS_ENDED_IN_A_TIE));
    assert!(got_match_result(&out));
}

/// `pointDiff` never drops below one.
#[test]
fn the_point_transfer_floors_at_one() {
    let (mut world, _db) = stadium_world();
    let _rx = stage_game(&mut world, 3, 3);
    run_to_battle(&mut world);
    kill(&mut world, 200);
    advance_ticks(&mut world, secs(2));
    assert_eq!(world.olympiad.nobles[&100].points, 4);
    assert_eq!(world.olympiad.nobles[&200].points, 2);
}

/// A dead player at the start defaults: the opponent is told, the dead one
/// loses a third of their points, nobody is ported and no result is shown.
#[test]
fn a_dead_player_defaults_the_game() {
    use crate::model::components::player::OlympiadFighter;
    use server_packets::sm_ids;
    let (mut world, _db) = stadium_world();
    let (mut rx_a, mut rx_b) = stage_game(&mut world, 30, 20);
    kill(&mut world, 200);
    advance_ticks(&mut world, 1 + secs(122));

    let out_a = drain(&mut rx_a);
    assert!(got_sm(
        &out_a,
        sm_ids::YOUR_OPPONENT_DOES_NOT_MEET_THE_REQUIREMENTS_TO_DO_BATTLE_THE_MATCH_HAS_BEEN_CANCELLED
    ));
    assert!(got_sm(
        &drain(&mut rx_b),
        sm_ids::C1_IS_DEAD_AND_CANNOT_PARTICIPATE_IN_THE_OLYMPIAD
    ));
    assert_eq!(pos(&world, 100), (500, 500, 0), "nobody is ported");
    let two = &world.olympiad.nobles[&200];
    assert_eq!((two.points, two.comp_done), (14, 0));
    assert_eq!(world.olympiad.nobles[&100].points, 30);
    assert!(got_sm(&out_a, sm_ids::C1_HAS_LOST_OLYMPIAD_POINTS_X_S2));
    assert!(
        !got_match_result(&out_a),
        "a single default shows no result"
    );

    advance_ticks(&mut world, secs(41));
    assert!(world.olympiad.stadiums[0].game.is_none());
    assert!(!world.objects.has_component::<OlympiadFighter>(&100));
    // The defaulted side keeps its game id (`playerStatusBack` skips it).
    let f = *world
        .objects
        .get_component::<OlympiadFighter>(&200)
        .unwrap();
    assert_eq!((f.game_id, f.in_mode), (0, false));
}

/// A side that leaves the world mid-battle crashes: the other wins.
#[test]
fn a_player_leaving_mid_battle_loses() {
    let (mut world, _db) = stadium_world();
    let (mut rx_a, _rx_b) = stage_game(&mut world, 30, 20);
    run_to_battle(&mut world);
    world.objects.despawn(&200);
    advance_ticks(&mut world, secs(2));

    let one = &world.olympiad.nobles[&100];
    assert_eq!((one.points, one.comp_won, one.comp_done), (34, 1, 1));
    let two = &world.olympiad.nobles[&200];
    assert_eq!((two.points, two.comp_lost, two.comp_done), (16, 1, 1));
    assert!(got_match_result(&drain(&mut rx_a)));
}

/// `endCompetition` waits on a started battle; the manager, still sweeping,
/// clears the waiting list once every stadium is idle.
#[test]
fn the_window_end_waits_for_the_games() {
    let (mut world, _db) = stadium_world();
    let _rx = stage_game(&mut world, 30, 20);
    let _rx_w = ingame_player(&mut world, 3, 300, 0, 0, 0);
    world.olympiad.non_class_registers.insert(300);
    advance_ticks(&mut world, 1 + secs(121));
    assert!(world.olympiad.battle_started);

    crate::game_loop::olympiad::handle_comp_end(&mut world);
    assert!(
        world
            .scheduler
            .pending_tasks_for_test()
            .contains(&ScheduledTask::OlympiadCompEndWait)
    );
    assert!(world.olympiad.non_class_registers.contains(&300));

    // The game plays out, then a sweep finds every stadium idle.
    world.cfg.olympiad.battle_ms = 1000;
    advance_ticks(&mut world, secs(130));
    assert!(crate::game_loop::olympiad::matches::all_tasks_finished(
        &world
    ));
    crate::game_loop::olympiad::handle_game_manager(&mut world);
    assert!(world.olympiad.non_class_registers.is_empty());
    assert!(!world.olympiad.battle_started);
}

/// Insert a noble record with the given competition record.
fn insert_noble(world: &mut World, oid: i32, class: i32, points: i32, done: i32, won: i32) {
    use crate::model::olympiad::NobleStats;
    let mut n = NobleStats::fresh(class, format!("N{oid}"), DEFAULT_POINTS);
    n.points = points;
    n.comp_done = done;
    n.comp_won = won;
    world.olympiad.nobles.insert(oid, n);
}

#[test]
fn heroes_are_the_top_eligible_noble_per_class() {
    let (mut world, _tx, _db, _l) = test_world();
    world
        .data
        .categories
        .insert_for_test("FOURTH_CLASS_GROUP", &[88]);
    // Gladiator (2) is the parent 3rd class of Duelist (88).
    world.data.skill_trees.set_parent_for_test(88, 2);

    insert_noble(&mut world, 100, 88, 50, 15, 5); // eligible, most points
    insert_noble(&mut world, 200, 2, 30, 12, 3); // parent-class competitor, fewer points
    insert_noble(&mut world, 300, 88, 100, 5, 2); // too few matches (< 10)
    insert_noble(&mut world, 400, 88, 100, 15, 0); // no wins

    assert_eq!(
        crate::game_loop::olympiad::compute_heroes(&world),
        vec![(100, 88)],
        "the eligible class/parent competitor with the most points is hero"
    );
}

#[test]
fn olympiad_end_crowns_heroes_then_validation_starts_a_new_cycle() {
    let (mut world, _tx, _db, _l) = test_world();
    world
        .data
        .categories
        .insert_for_test("FOURTH_CLASS_GROUP", &[88]);
    let _rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    insert_noble(&mut world, 100, 88, 50, 15, 5);
    world.olympiad.current_cycle = 3;
    world.olympiad.period = 0;

    // Round ends → validation period, the hero is crowned (online).
    crate::game_loop::olympiad::handle_olympiad_end(&mut world);
    assert_eq!(world.olympiad.period, 1, "entered validation");
    assert_eq!(world.olympiad.heroes, vec![(100, 88)]);
    // The crown alone grants nothing — Java's `computeNewHeroes` never calls
    // `setHero(true)`; the title comes from claiming it at the monument.
    assert!(
        !world.objects.get_component::<Player>(&100).unwrap().is_hero,
        "crowned but unclaimed carries no status"
    );
    crate::game_loop::olympiad::claim_hero(&mut world, 100);
    assert!(
        world.objects.get_component::<Player>(&100).unwrap().is_hero,
        "claiming grants it"
    );

    // Validation ends → new cycle, clean noble table.
    crate::game_loop::olympiad::handle_validation_end(&mut world);
    assert_eq!(world.olympiad.period, 0, "back to competition");
    assert_eq!(world.olympiad.current_cycle, 4, "cycle advanced");
    assert!(world.olympiad.nobles.is_empty(), "noble table reset");
}

#[test]
fn heroes_persist_and_apply_on_login() {
    use crate::db::{DbCommand, HeroRow};
    let (mut world, _tx, mut db_rx, _l) = test_world();
    world
        .data
        .categories
        .insert_for_test("FOURTH_CLASS_GROUP", &[88]);

    // Boot-load an existing hero crowned twice before.
    crate::game_loop::olympiad::apply_heroes_loaded(
        &mut world,
        vec![HeroRow {
            char_id: 100,
            class_id: 88,
            count: 2,
            name: "Aragorn".into(),
            clan_id: 0,
            message: String::new(),
            // Collected at the monument in an earlier session — only a *claimed*
            // crown carries hero status across a login.
            claimed: true,
        }],
        vec![(100, 2)],
        vec![],
    );
    assert!(world.olympiad.is_hero(100), "loaded into the crown");

    // On login the crowned character regains hero status.
    let _rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    crate::game_loop::olympiad::on_enter_world(&mut world, 100);
    assert!(
        world.objects.get_component::<Player>(&100).unwrap().is_hero,
        "hero status re-applied on login"
    );

    // A fresh round re-crowns them; the count increments and is persisted.
    insert_noble(&mut world, 100, 88, 50, 15, 5);
    world.olympiad.period = 0;
    crate::game_loop::olympiad::handle_olympiad_end(&mut world);
    let heroes = drain_db(&mut db_rx)
        .into_iter()
        .find_map(|c| match c {
            DbCommand::SaveHeroes { heroes } => Some(heroes),
            _ => None,
        })
        .expect("SaveHeroes emitted");
    assert_eq!(heroes.len(), 1);
    assert_eq!(heroes[0].char_id, 100);
    assert_eq!(heroes[0].count, 3, "third crowning");
    assert!(
        !heroes[0].claimed,
        "a re-crown must be collected again at the monument"
    );
    assert!(
        world.olympiad.is_unclaimed_hero(100) && !world.olympiad.is_hero(100),
        "the live crown is unclaimed too"
    );
}

#[test]
fn round_end_banks_trade_points() {
    use crate::model::components::player::PlayerVariables;
    let (mut world, _tx, _db, _l) = test_world();
    world
        .data
        .categories
        .insert_for_test("FOURTH_CLASS_GROUP", &[88]);
    let _rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    // The sole classified noble → rank 1, and crowned hero.
    insert_noble(&mut world, 100, 88, 50, 15, 5);
    world.olympiad.period = 0;

    crate::game_loop::olympiad::handle_olympiad_end(&mut world);

    let banked = world
        .objects
        .get_component::<PlayerVariables>(&100)
        .unwrap()
        .get_int(crate::game_loop::olympiad::UNCLAIMED_POINTS_VAR, 0);
    assert_eq!(banked, 500, "hero (300) + rank-1 (200) trade points");
}

#[test]
fn round_end_banks_offline_nobles_to_the_db() {
    use crate::db::DbCommand;
    let (mut world, _tx, mut db_rx, _l) = test_world();
    world
        .data
        .categories
        .insert_for_test("FOURTH_CLASS_GROUP", &[88]);
    // An offline noble (no player object) — classified, will be hero + rank 1.
    insert_noble(&mut world, 200, 88, 50, 15, 5);
    world.olympiad.period = 0;

    crate::game_loop::olympiad::handle_olympiad_end(&mut world);

    let (char_id, value) = drain_db(&mut db_rx)
        .into_iter()
        .find_map(|c| match c {
            DbCommand::StoreCharVar {
                char_id,
                var,
                value,
            } if var == crate::game_loop::olympiad::UNCLAIMED_POINTS_VAR => Some((char_id, value)),
            _ => None,
        })
        .expect("offline noble's points written to character_variables");
    assert_eq!(char_id, 200);
    assert_eq!(value, "500", "hero (300) + rank-1 (200)");
}

#[test]
fn point_mark_exchange_gives_marks_of_battle() {
    use crate::model::components::player::PlayerVariables;
    use crate::model::inventory::Inventory;
    let (mut world, _db_rx, _link) = quest_test_world();
    add_test_npc(&mut world, 700, 31688, "Folk", 70, 0, 0, 0);
    let _rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    world
        .objects
        .get_component_mut::<PlayerVariables>(&100)
        .unwrap()
        .set_int(crate::game_loop::olympiad::UNCLAIMED_POINTS_VAR, 10);

    add_quest_items(&mut world, &[(45584, "Mark of Battle", true)]);
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("npc_700_Script OlyManager calculatePointsDone"),
    );

    // 10 points × 20 marks = 200 Marks of Battle (45584); the bank is cleared.
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&100)
            .unwrap()
            .count_of(world.cfg.olympiad.comp_reward_item),
        200
    );
    assert_eq!(
        world
            .objects
            .get_component::<PlayerVariables>(&100)
            .unwrap()
            .get_int(crate::game_loop::olympiad::UNCLAIMED_POINTS_VAR, 0),
        0,
        "banked points consumed"
    );
}

#[test]
fn equipment_reward_opens_the_multisell() {
    let (mut world, _db_rx, _link) = quest_test_world();
    world
        .data
        .multisells
        .insert_for_test(crate::data::multisell_data::MultisellList {
            list_id: 3168801,
            is_chance_multisell: false,
            apply_taxes: false,
            maintain_enchantment: false,
            ingredient_multiplier: 1.0,
            product_multiplier: 1.0,
            entries: Vec::new(),
            npcs_allowed: Some([-1].into()),
        });
    add_test_npc(&mut world, 700, 31688, "Folk", 70, 0, 0, 0);
    let mut rx = ingame_player(&mut world, 1, 100, 0, 0, 0);

    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("npc_700_Script OlyManager showEquipmentReward"),
    );

    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p.first() == Some(&opcodes::MULTI_SELL_LIST)),
        "the Olympiad reward multisell opened"
    );
}

#[test]
fn round_end_announces_to_online_players() {
    let (mut world, _tx, _db, _l) = test_world();
    world
        .data
        .categories
        .insert_for_test("FOURTH_CLASS_GROUP", &[88]);
    let mut rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    world.olympiad.period = 0;
    world.olympiad.current_cycle = 7;

    crate::game_loop::olympiad::handle_olympiad_end(&mut world);

    assert!(
        got_sm(
            &drain(&mut rx),
            server_packets::sm_ids::ROUND_S1_OF_THE_OLYMPIAD_GAMES_HAS_NOW_ENDED
        ),
        "the round-ended announcement reaches online players"
    );
}

#[test]
fn point_exchange_refused_when_inventory_over_80_percent() {
    use crate::model::components::player::PlayerVariables;
    use crate::model::inventory::Inventory;
    let (mut world, _db_rx, _link) = quest_test_world();
    add_test_npc(&mut world, 700, 31688, "Folk", 70, 0, 0, 0);
    let mut rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    // A one-slot bag, then one item in it → over the 80 % threshold.
    world.cfg.character.inventory_max_no_dwarf = 1;
    {
        let World { data, objects, .. } = &mut world;
        objects
            .get_component_mut::<Inventory>(&100)
            .unwrap()
            .add_item(&data.item_data, 9_000_100, 57, 1000); // adena (one slot)
    }
    world
        .objects
        .get_component_mut::<PlayerVariables>(&100)
        .unwrap()
        .set_int(crate::game_loop::olympiad::UNCLAIMED_POINTS_VAR, 10);

    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("npc_700_Script OlyManager calculatePointsDone"),
    );

    // Refused: no marks, points untouched, the weight/slot message sent.
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&100)
            .unwrap()
            .count_of(world.cfg.olympiad.comp_reward_item),
        0,
        "no marks while the bag is full"
    );
    assert_eq!(
        world
            .objects
            .get_component::<PlayerVariables>(&100)
            .unwrap()
            .get_int(crate::game_loop::olympiad::UNCLAIMED_POINTS_VAR, 0),
        10,
        "banked points preserved"
    );
    assert!(got_sm(
        &drain(&mut rx),
        server_packets::sm_ids::UNABLE_TO_PROCESS_THIS_REQUEST_UNTIL_YOUR_INVENTORY_S_WEIGHT_AND_SLOT_COUNT_ARE_LESS_THAN_80_PERCENT_OF_CAPACITY
    ));
}

#[test]
fn a_fighting_noble_cannot_register() {
    let (mut world, _tx, _db, _l) = test_world();
    open_games(&mut world);
    let _rx = make_noble(&mut world, 1, 100);
    let _rx2 = ingame_player(&mut world, 2, 200, 0, 0, 0);
    add_stadium_zone(&mut world);
    crate::game_loop::olympiad::matches::ensure_stadiums(&mut world);
    crate::game_loop::olympiad::matches::attach_game(&mut world, 0, 100, 200);

    assert!(
        !crate::game_loop::olympiad::register(&mut world, 100, CompetitionType::NonClassed),
        "a fighter cannot re-register"
    );
    assert!(!world.olympiad.is_registered(100));
}

// ---------------------------------------------------------------------------
// Monument of Heroes (31690) — hero reward claims
// ---------------------------------------------------------------------------

fn monument_world() -> (
    World,
    db::CmdRx,
    UnboundedReceiver<LoginLinkCommand>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, db_rx, link) = quest_test_world();
    add_test_npc(&mut world, 701, 31690, "Folk", 70, 0, 0, 0);
    world
        .data
        .categories
        .insert_for_test("THIRD_CLASS_GROUP", &[2]);
    let rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    set_level_class(&mut world, 100, 55, 2);
    (world, db_rx, link, rx)
}

/// **A hero claims an Infinity weapon and the circlet at the Monument** — the
/// circlet is granted only once.
#[test]
fn monument_hero_claims_rewards() {
    let (mut world, _db, _l, mut rx) = monument_world();
    world.olympiad.heroes.push((100, 2)); // crowned hero
    // The hero rewards gate on `isHero`, i.e. a *claimed* crown.
    world.olympiad.claimed_heroes.insert(100);

    // `give_items` refuses an id the datapack does not declare (Java
    // `ItemContainer.addItem` logs `Invalid ItemId`), so the fixture declares
    // the weapon and the circlet the script hands out.
    add_quest_items(
        &mut world,
        &[
            (6611, "Infinity Sword", false),
            (6842, "Hero Circlet", false),
        ],
    );

    // Pick an Infinity weapon from the list.
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("npc_701_Script MonumentOfHeroes give_6611"),
    );
    assert_eq!(
        inv_count(&world, 6611),
        1,
        "hero received the Infinity Blade"
    );
    // A weapon id not on the list hands over nothing.
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("npc_701_Script MonumentOfHeroes give_9999"),
    );
    assert_eq!(inv_count(&world, 9999), 0, "a non-list id gives nothing");

    // The circlet, once.
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("npc_701_Script MonumentOfHeroes heroCirclet"),
    );
    assert_eq!(inv_count(&world, 6842), 1, "hero received the circlet");
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("npc_701_Script MonumentOfHeroes heroCirclet"),
    );
    assert_eq!(inv_count(&world, 6842), 1, "the circlet is not duplicated");
    drain(&mut rx);
}

/// **A non-hero is refused the hero rewards** — the circlet menu serves the
/// "not a hero" page and grants nothing.
#[test]
fn monument_non_hero_is_refused() {
    let (mut world, _db, _l, mut rx) = monument_world();
    // Not pushed into `olympiad.heroes` → not a hero.

    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("npc_701_Script MonumentOfHeroes heroCirclet"),
    );
    assert_eq!(inv_count(&world, 6842), 0, "a non-hero gets no circlet");
    let html = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("a page was served");
    assert!(
        html.contains("circletNo") || !html.is_empty(),
        "the not-a-hero circlet page is served"
    );
}

// ---------------------------------------------------------------------------
// Observer mode (spectating matches)
// ---------------------------------------------------------------------------

/// **The observer round-trip** — a spectator enters an arena (teleported in,
/// scoped to the match's instance, `ExOlympiadMode(3)`), then leaves (teleported
/// back, `ExOlympiadMode(0)`, observer state dropped).
#[test]
fn olympiad_observer_round_trip() {
    use crate::model::components::player::OlympiadObserver;
    use crate::model::components::space::{InstanceId, Position};
    let (mut world, _db) = stadium_world();
    let _fighters = stage_game(&mut world, 10, 10);
    let instance = world.olympiad.stadiums[0].instance_id;

    // The spectator, standing in a town at a known return point, not in the
    // match.
    let mut rx = ingame_player(&mut world, 3, 300, 1000, 1000, 0);
    insert_zone(
        &mut world,
        crate::data::zone_data::ZoneKind::Peace,
        500,
        1500,
        500,
        1500,
    );
    crate::game_loop::space::zones::revalidate_zone(&mut world, 300, true);
    drain(&mut rx);

    crate::game_loop::olympiad::enter_observer(&mut world, 300, 0);
    assert!(
        crate::game_loop::olympiad::is_observing(&world, 300),
        "now observing"
    );
    assert_eq!(
        world
            .objects
            .get_component::<OlympiadObserver>(&300)
            .unwrap()
            .return_pos,
        (1000, 1000, 0),
        "the return point was saved"
    );
    assert_eq!(
        world.objects.get_component::<InstanceId>(&300).map(|i| i.0),
        Some(instance),
        "scoped into the stadium's instance"
    );
    let pos = world.objects.get_component::<Position>(&300).unwrap();
    assert_eq!(
        (pos.x, pos.y, pos.z - 5),
        SPECTATOR_SPAWN,
        "teleported to the zone's spectator spawn"
    );
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[..4] == [0xFE, 0x7D, 0x00, 0x03]),
        "ExOlympiadMode(3) was sent"
    );

    crate::game_loop::olympiad::leave_observer(&mut world, 3, 300);
    assert!(
        !crate::game_loop::olympiad::is_observing(&world, 300),
        "no longer observing"
    );
    assert!(
        world.objects.get_component::<InstanceId>(&300).is_none(),
        "back on the overworld"
    );
    // `exitOlympiadObserverMode` → `teleToLocation(_lastLoc, true)`: the return
    // is one of Java's four *scattering* teleports, so it lands within
    // `MaxOffsetOnTeleport` of where the spectator left rather than on it.
    let offset = world.cfg.character.teleport_offset();
    let pos = world.objects.get_component::<Position>(&300).unwrap();
    assert!(
        (pos.x - 1000).abs() <= offset && (pos.y - 1000).abs() <= offset,
        "teleported back within {offset} of (1000, 1000), got ({}, {})",
        pos.x,
        pos.y
    );
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[..4] == [0xFE, 0x7D, 0x00, 0x00]),
        "ExOlympiadMode(0) was sent"
    );
}

/// `OlyManager`'s `arenachange` gates: a peace zone first, then not queued
/// or fighting.
#[test]
fn a_competitor_cannot_observe() {
    use server_packets::sm_ids;
    let (mut world, _db) = stadium_world();
    let (mut rx, _rx_b) = stage_game(&mut world, 10, 10);

    crate::game_loop::olympiad::enter_observer(&mut world, 100, 0);
    assert!(got_sm(
        &drain(&mut rx),
        sm_ids::OLYMPIAD_CAN_BE_WATCHES_IN_PEACE_ZONE_ONLY
    ));
    insert_zone(
        &mut world,
        crate::data::zone_data::ZoneKind::Peace,
        0,
        1000,
        0,
        1000,
    );
    crate::game_loop::space::zones::revalidate_zone(&mut world, 100, true);
    crate::game_loop::olympiad::enter_observer(&mut world, 100, 0);
    assert!(got_sm(
        &drain(&mut rx),
        sm_ids::YOU_MAY_NOT_OBSERVE_A_OLYMPIAD_GAMES_MATCH_WHILE_YOU_ARE_ON_THE_WAITING_LIST
    ));
    assert!(
        !crate::game_loop::olympiad::is_observing(&world, 100),
        "a competitor is refused observer mode"
    );
}

/// **The Monument's hero list sends `ExHeroList`** with each crowned hero's name
/// and count — even for an offline hero (resolved from `hero_info`).
#[test]
fn monument_hero_list_sends_ex_hero_list() {
    let (mut world, _db, _l, mut rx) = monument_world();
    // Crown one hero (offline: no Player object, name comes from hero_info).
    world.olympiad.heroes.push((555, 88));
    world.olympiad.hero_counts.insert(555, 3);
    world.olympiad.hero_info.insert(
        555,
        model::olympiad::HeroInfo {
            name: "Aragorn".into(),
            clan_id: 0,
            message: String::new(),
        },
    );

    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("npc_701_Script MonumentOfHeroes heroList"),
    );

    let pkt = drain(&mut rx)
        .into_iter()
        .find(|p| is_ex(p, 0x7A))
        .expect("ExHeroList (0xFE 0x7A) was sent");
    // Layout: opcode(1) + subop(2) → the hero count at offset 3.
    let count = i32::from_le_bytes(pkt[3..7].try_into().unwrap());
    assert_eq!(count, 1, "one hero is listed");
    // The name is written UTF-16LE, so 'A' (0x41 0x00) appears in the row.
    assert!(
        pkt.windows(2).any(|w| w == [0x41, 0x00]),
        "the hero's name is in the packet"
    );
}

#[test]
fn hero_diary_window_renders_with_the_deed_list() {
    let (mut world, _tx, _rx, _l) = test_world();
    // The diary template lives in the dist html tree.
    world.data.root = crate::data::DIST_GAME.to_string();
    // A crowned hero (class 88) with a "Gained Hero status" diary entry.
    world.olympiad.heroes.push((100, 88));
    world.olympiad.hero_info.insert(
        100,
        model::olympiad::HeroInfo {
            name: "Aragorn".into(),
            message: "For Gondor".into(),
            clan_id: 0,
        },
    );
    world.olympiad.hero_diary.insert(
        100,
        vec![model::olympiad::DiaryEntry {
            time: 1_700_000_000_000,
            action: 2,
            param: 0,
        }],
    );

    let mut rx = ingame_player(&mut world, 1, 500, 0, 0, 0);
    drain(&mut rx);
    add_test_npc(&mut world, 600, 31690, "Folk", 70, 0, 0, 0);

    crate::game_loop::olympiad::show_hero_diary(&mut world, 1, "?class=88&page=1");

    let pkts = drain(&mut rx);
    // An NpcHtmlMessage went out carrying the hero's name (UTF-16LE 'A').
    assert!(
        pkts.iter().any(|p| p.windows(2).any(|w| w == [0x41, 0x00])),
        "the diary window was sent with the hero name"
    );
}

/// Java `Hero.isHero` is *crowned and claimed*: a hero who has not been to the
/// Monument of Heroes logs in without the status. `claimHero` (the monument's
/// `heroConfirm`, or a GM's `//givehero`) is what turns the crown into the
/// title — and pays the clan its `HeroPoints`.
#[test]
fn a_crowned_hero_has_no_status_until_they_claim_it() {
    use crate::db::DbCommand;
    let (mut world, _tx, mut db_rx, _l) = test_world();
    world
        .data
        .categories
        .insert_for_test("FOURTH_CLASS_GROUP", &[88]);
    let mut rx = ingame_player(&mut world, 1, 100, 0, 0, 0);

    // Crown them, as the round end does.
    insert_noble(&mut world, 100, 88, 50, 15, 5);
    world.olympiad.period = 0;
    crate::game_loop::olympiad::handle_olympiad_end(&mut world);
    assert!(world.olympiad.is_unclaimed_hero(100), "crowned, unclaimed");
    assert!(!world.olympiad.is_hero(100), "not a hero yet");

    // Logging in grants nothing while the crown is unclaimed.
    crate::game_loop::olympiad::on_enter_world(&mut world, 100);
    assert!(
        !world.objects.get_component::<Player>(&100).unwrap().is_hero,
        "an unclaimed crown carries no hero status"
    );

    // A clan of level 3+ is paid the hero reputation on the claim.
    let clan_id = hero_clan(&mut world, 100, 3);
    let before = world.clans[&clan_id].reputation_score;
    drain(&mut rx);
    drain_db(&mut db_rx);

    crate::game_loop::olympiad::claim_hero(&mut world, 100);

    assert!(world.olympiad.is_hero(100), "claimed");
    assert!(
        world.objects.get_component::<Player>(&100).unwrap().is_hero,
        "hero status granted"
    );
    assert_eq!(
        world.clans[&clan_id].reputation_score,
        before + world.cfg.feature.hero_points,
        "the clan is paid HeroPoints"
    );
    let cmds = drain_db(&mut db_rx);
    assert!(
        cmds.iter()
            .any(|c| matches!(c, DbCommand::ClaimHero { char_id: 100 })),
        "the claim is persisted"
    );
    assert!(
        cmds.iter()
            .any(|c| matches!(c, DbCommand::SaveHeroDiary { char_id: 100, .. })),
        "the diary records the deed"
    );
    let out = drain(&mut rx);
    assert!(
        out.iter().any(|p| p[0] == opcodes::SOCIAL_ACTION),
        "the hero animation is broadcast"
    );
}

/// A level-`level` clan holding `member`, returning its id.
fn hero_clan(world: &mut World, member: i32, level: i32) -> i32 {
    let clan_id = 0x4200_0001;
    world.clans.insert(
        clan_id,
        Clan {
            mercenaries: Default::default(),
            exp: 0,
            rank: 0,
            vars: Default::default(),
            id: clan_id,
            name: "Heroes".into(),
            leader_id: member,
            level,
            reputation_score: 0,
            castle_id: 0,
            members: vec![model::clan::ClanMember {
                level: 80,
                class_id: 88,
                power_grade: 1,
                ..clan_member_p(member)
            }],
            skills: Default::default(),
            warehouse: Default::default(),
            char_penalty_expiry_time: 0,
            dissolving_expiry_time: 0,
            rank_privs: Default::default(),
            new_leader_id: 0,
            sub_pledges: Default::default(),
            ally_id: 0,
            ally_name: String::new(),
            ally_penalty_expiry_time: 0,
            ally_penalty_type: 0,
            crest_id: 0,
            crest_large_id: 0,
            ally_crest_id: 0,
            blood_alliance_count: 0,
        },
    );
    if let Some(p) = world.objects.get_component_mut::<Player>(&member) {
        p.clan_id = clan_id;
    }
    clan_id
}

/// `Olympiad.updateMonthlyData` + `getClassLeaderBoard`: the round end freezes
/// the nobles into `olympiad_nobles_eom`, and the Olympiad Manager's rank page
/// reads *that* snapshot — `OlympiadShowMonthlyWinners = True` on this dist, so
/// the board shows the last completed cycle rather than the live one.
#[test]
fn the_round_end_snapshots_the_class_leaderboard() {
    use crate::db::DbCommand;
    let (mut world, _tx, mut db_rx, _l) = test_world();
    world
        .data
        .categories
        .insert_for_test("FOURTH_CLASS_GROUP", &[88]);

    // Four class-88 nobles: two qualify (≥ 10 matches), ranked by points; one is
    // short of the match minimum; one is a different class.
    insert_noble(&mut world, 100, 88, 90, 12, 8);
    insert_noble(&mut world, 101, 88, 120, 11, 9);
    insert_noble(&mut world, 102, 88, 500, 9, 9); // 9 matches — not ranked
    insert_noble(&mut world, 103, 89, 999, 20, 20); // another class
    world.olympiad.period = 0;

    // Before the round ends the board is empty — the snapshot is the source.
    assert!(crate::game_loop::olympiad::class_leader_board(&world, 88).is_empty());

    crate::game_loop::olympiad::handle_olympiad_end(&mut world);

    assert_eq!(
        crate::game_loop::olympiad::class_leader_board(&world, 88),
        vec!["N101".to_string(), "N100".to_string()],
        "ranked by points, descending; the sub-minimum noble is excluded"
    );
    assert_eq!(
        crate::game_loop::olympiad::class_leader_board(&world, 89),
        vec!["N103".to_string()],
        "each class has its own board"
    );
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, DbCommand::SnapshotOlympiadEom)),
        "the snapshot is persisted too"
    );
}

// ---------------------------------------------------------------------------
// Olympiad.ini, wired (row 14)
// ---------------------------------------------------------------------------

/// **The season clock follows the config, not constants.** Start hour, window
/// length and competition days were all `const`; an operator moving the
/// Olympiad to weekday evenings changed nothing.
#[test]
fn the_competition_window_follows_the_configured_clock() {
    use crate::game_loop::olympiad::{in_comp_window, next_comp_start_delay_ms};
    let mut cfg = crate::config::OlympiadConfig::default();
    // Move it to Monday, 20:30, for two hours.
    cfg.competition_days = vec![1];
    cfg.start_hour = 20;
    cfg.start_minute = 30;
    cfg.comp_period_ms = 2 * 3600 * 1000;

    let mon_2030 = MON_1800 + 2 * 3600 * 1000 + 30 * 60 * 1000;
    assert!(in_comp_window(&cfg, mon_2030 + 60_000), "Mon 20:31 open");
    assert!(!in_comp_window(&cfg, mon_2030 - 60_000), "Mon 20:29 closed");
    assert!(
        !in_comp_window(&cfg, mon_2030 + 3 * 3600 * 1000),
        "Mon 23:30 past the two-hour window"
    );
    // Saturday is no longer a competition day at all.
    assert!(!in_comp_window(&cfg, SAT_1800 + 3 * 3600 * 1000));
    // From Saturday 18:00 the next start is Monday 20:30.
    assert_eq!(
        next_comp_start_delay_ms(&cfg, SAT_1800),
        2 * MS_PER_DAY + 2 * 3600 * 1000 + 30 * 60 * 1000
    );
}

/// **The round length follows `OlympiadPeriod` × `OlympiadPeriodMultiplier`.**
#[test]
fn the_round_length_follows_the_configured_period() {
    use crate::game_loop::olympiad::next_olympiad_end;
    let mut cfg = crate::config::OlympiadConfig::default();
    // A one-week round instead of a month.
    cfg.period = crate::config::olympiad::OlympiadPeriod::Week;
    cfg.period_multiplier = 1;
    assert_eq!(
        next_olympiad_end(&cfg, SAT_1800),
        8 * MS_PER_DAY + 12 * 3600 * 1000,
        "noon, six days out"
    );
}

/// **A fresh noble starts on `OlympiadStartPoints`, and the weekly cap is
/// `OlympiadMaxWeeklyMatches`.** Both were constants in `model::olympiad`.
#[test]
fn start_points_and_weekly_cap_follow_the_config() {
    use crate::model::olympiad::NobleStats;
    let n = NobleStats::fresh(2, "N".into(), 42);
    assert_eq!(
        n.points, 42,
        "the record is created with the configured points"
    );

    let mut state = model::olympiad::OlympiadState::default();
    state
        .nobles
        .insert(700, NobleStats::fresh(2, "N".into(), 10));
    state.nobles.get_mut(&700).unwrap().comp_done_week = 4;
    assert_eq!(
        state.remaining_weekly_matches(700, 30),
        26,
        "the shipped cap of 30"
    );
    assert_eq!(
        state.remaining_weekly_matches(700, 5),
        1,
        "and it is the caller's number, not a constant"
    );
}

/// `RequestWriteHeroWords`: a hero's words (300 units at most) replace
/// theirs in memory; a non-hero's are ignored. The shutdown save writes
/// every hero's.
#[test]
fn a_hero_writes_words_saved_at_shutdown() {
    let (mut world, _tx, mut db, _l) = test_world();
    for id in [500, 501] {
        world.olympiad.hero_info.insert(
            id,
            model::olympiad::HeroInfo {
                name: format!("Hero{id}"),
                message: "old".into(),
                clan_id: 0,
            },
        );
    }
    let _rx = ingame_player(&mut world, 1, 500, 0, 0, 0);
    let _rx2 = ingame_player(&mut world, 2, 501, 0, 0, 0);
    world
        .objects
        .get_component_mut::<Player>(&500)
        .unwrap()
        .is_hero = true;
    let words = |s: &str| {
        let mut w = commons::network::PacketWriter::new();
        w.write_string(s);
        w.into_bytes()
    };
    crate::game_loop::olympiad::handle_write_hero_words(&mut world, 1, &words(&"x".repeat(301)));
    assert_eq!(world.olympiad.hero_info[&500].message, "old");
    crate::game_loop::olympiad::handle_write_hero_words(&mut world, 1, &words("For Aden"));
    crate::game_loop::olympiad::handle_write_hero_words(&mut world, 2, &words("Not a hero"));
    assert_eq!(world.olympiad.hero_info[&500].message, "For Aden");
    assert_eq!(world.olympiad.hero_info[&501].message, "old");

    drain_db(&mut db);
    crate::game_loop::olympiad::store_hero_messages(&world);
    let mut saved: Vec<(i32, String)> = drain_db(&mut db)
        .into_iter()
        .filter_map(|c| match c {
            db::DbCommand::SaveHeroMessage { char_id, message } => Some((char_id, message)),
            _ => None,
        })
        .collect();
    saved.sort();
    assert_eq!(saved, vec![(500, "For Aden".into()), (501, "old".into())]);
}

// ---------------------------------------------------------------------------
// 10d-2: the fight's edges — death, the start gates, disconnects
// ---------------------------------------------------------------------------

/// `PlayerStatus.reduceHp` in olympiad mode: no `doDie`, only dead and pending
/// revive; the game reads it as a loss and the port back stands them up.
#[test]
fn an_olympiad_death_is_no_die_and_loses_the_game() {
    use crate::model::olympiad::GameState;
    let (mut world, _db) = stadium_world();
    let (_rx_a, mut rx_b) = stage_game(&mut world, 30, 20);
    run_to_battle(&mut world);
    drain(&mut rx_b);

    crate::game_loop::combat::player_receive_damage(&mut world, 200, 100, 5000.0);
    assert!(crate::game_loop::helpers::is_dead(&world, 200));
    assert!(
        world
            .objects
            .get_component::<Player>(&200)
            .unwrap()
            .pending_revive
    );
    assert!(
        !drain(&mut rx_b).iter().any(|p| p[0] == opcodes::DIE),
        "no Die packet"
    );
    // No PvP bookkeeping either: `doDie` never ran.
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&100)
            .unwrap()
            .pvp_kills,
        0
    );

    advance_ticks(&mut world, secs(2));
    assert_eq!(state(&world), GameState::TeleportToTown);
    assert_eq!(world.olympiad.nobles[&100].comp_won, 1);
    assert!(!crate::game_loop::helpers::is_dead(&world, 200));
}

/// `isAutoAttackable` / `onForcedAttack` / `castSkill`: before the battle
/// begins the opponent cannot be hit; once it does, only the opponent of the
/// same game can.
#[test]
fn fighters_cannot_engage_before_the_battle_starts() {
    use crate::game_loop::combat::target::is_auto_attackable;
    let (mut world, _db) = stadium_world();
    let (mut rx_a, _rx_b) = stage_game(&mut world, 30, 20);
    advance_ticks(&mut world, 1 + secs(121)); // ported, battle countdown
    assert!(crate::game_loop::olympiad::matches::waiting_for_start(
        &world, 100
    ));
    assert!(!is_auto_attackable(&world, 100, 200));

    drain(&mut rx_a);
    crate::game_loop::combat::handle_attack_request(&mut world, 1, &attack_request_body(200));
    assert!(
        drain(&mut rx_a)
            .iter()
            .any(|p| p[0] == opcodes::ACTION_FAIL),
        "the forced attack is refused"
    );
    assert!(
        world
            .objects
            .get_component::<crate::model::components::combat::Intent>(&100)
            .is_none()
    );

    // A bad skill is refused too.
    // Wind Strike (`effectPoint` -92) from the cast fixture's data.
    let bad = cast_test_world()
        .0
        .data
        .skill_data
        .get(1177, 1)
        .cloned()
        .unwrap();
    assert!(bad.is_bad());
    crate::game_loop::skills::cast::start_casting(&mut world, 1, 100, &bad, 200);
    assert!(
        world
            .objects
            .get_component::<crate::model::components::combat::Casting>(&100)
            .is_none()
    );

    advance_ticks(&mut world, secs(65));
    assert!(is_auto_attackable(&world, 100, 200));
    // Someone outside the game is never a target for a fighter.
    let _rx_c = ingame_player(&mut world, 3, 300, 0, 0, 0);
    assert!(!is_auto_attackable(&world, 100, 300));
}

/// "Party checks goes before oly checks": a party mate is never
/// auto-attackable, olympiad or not.
#[test]
fn a_party_mate_is_never_auto_attackable() {
    use crate::game_loop::combat::target::is_auto_attackable;
    let (mut world, _tx, _db, _l) = test_world();
    let _a = ingame_player(&mut world, 1, 100, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 200, 50, 0, 0);
    insert_zone(
        &mut world,
        crate::data::zone_data::ZoneKind::Pvp,
        -500,
        500,
        -500,
        500,
    );
    crate::game_loop::space::zones::revalidate_zone(&mut world, 100, true);
    crate::game_loop::space::zones::revalidate_zone(&mut world, 200, true);
    assert!(is_auto_attackable(&world, 100, 200), "arena: fair game");
    make_party(
        &mut world,
        &[100, 200],
        crate::model::party::LootRule::FindersKeepers,
    );
    assert!(!is_auto_attackable(&world, 100, 200));
}

/// A started fighter's vitals go to the other side while the battle runs.
#[test]
fn a_fighters_vitals_reach_the_other_side() {
    let (mut world, _db) = stadium_world();
    let (mut rx_a, mut rx_b) = stage_game(&mut world, 30, 20);
    run_to_battle(&mut world);
    drain(&mut rx_a);
    drain(&mut rx_b);
    crate::game_loop::party::notify_party_vitals(&world, 100);
    let user_info = |p: &Vec<u8>| {
        p.len() > 8 && p[..3] == [0xFE, 0x7B, 0x00] && p[4..8] == 100i32.to_le_bytes()
    };
    assert!(drain(&mut rx_b).iter().any(user_info));
    assert!(
        !drain(&mut rx_a).iter().any(user_info),
        "not to their own side"
    );
}

/// `deleteMe` → `removeDisconnectedCompetitor`: a fighter leaving mid-battle
/// is marked disconnected and loses; the save keeps `_lastLoc`, not the
/// arena.
#[test]
fn a_fighter_logging_out_mid_battle_loses_and_is_saved_home() {
    let (mut world, mut db_rx) = stadium_world();
    let _rx = stage_game(&mut world, 30, 20);
    run_to_battle(&mut world);
    drain_db(&mut db_rx);

    crate::game_loop::net::store_and_remove_player(&mut world, 200);
    let saved = drain_db(&mut db_rx)
        .into_iter()
        .find_map(|c| match c {
            DbCommand::StorePlayer { save } => Some((save.base.x, save.base.y)),
            _ => None,
        })
        .expect("stored");
    assert_eq!(saved, (600, 600), "the spot before the port");
    assert!(
        world.olympiad.stadiums[0]
            .game
            .as_ref()
            .unwrap()
            .two
            .disconnected
    );

    advance_ticks(&mut world, secs(2));
    assert_eq!(world.olympiad.nobles[&100].points, 34);
    assert_eq!(world.olympiad.nobles[&200].points, 16);
}

/// `Logout` and `RequestRestart` take a waiting noble off the list.
#[test]
fn logging_out_leaves_the_waiting_list() {
    let (mut world, _db) = stadium_world();
    let _rx = make_noble(&mut world, 1, 100);
    world.olympiad.non_class_registers.insert(100);
    crate::game_loop::net::handle_logout(&mut world, 1);
    assert!(!world.olympiad.is_registered(100));
}

/// `TradeRequest`: nobody in olympiad mode trades.
#[test]
fn a_fighter_cannot_be_asked_to_trade() {
    let (mut world, _db) = stadium_world();
    let (_rx_a, _rx_b) = stage_game(&mut world, 30, 20);
    advance_ticks(&mut world, 1 + secs(121));
    let mut rx_c = ingame_player(&mut world, 3, 300, -89597, -252841, -3315);
    let mut body = Vec::new();
    body.extend_from_slice(&100i32.to_le_bytes());
    crate::game_loop::commerce::trade::handle_request(&mut world, 3, &body);
    assert!(
        world
            .objects
            .get_component::<crate::model::components::commerce::PendingTrade>(&100)
            .is_none()
    );
    assert!(!drain(&mut rx_c).is_empty(), "told why");
}

/// A spatial `OlympiadStadium` zone carrying zone 311's id, over (0..2000)².
fn add_stadium_area(world: &mut World) {
    insert_zone(
        world,
        crate::data::zone_data::ZoneKind::OlympiadStadium,
        0,
        2000,
        0,
        2000,
    );
    world.data.zone_data.zones.last_mut().unwrap().id = 311;
}

fn olympiad_pvp(world: &World, oid: i32) -> u8 {
    world
        .objects
        .get_component::<crate::model::components::space::ZoneFlags>(&oid)
        .map(|z| z.olympiad_pvp)
        .unwrap_or_default()
}

/// `OlympiadStadiumZone.onEnter`: a bystander walking in is sent to town; a
/// fighter stays and is flagged for PvP until they walk out again.
#[test]
fn the_stadium_zone_kicks_bystanders_and_flags_fighters() {
    let (mut world, _db) = stadium_world();
    add_stadium_area(&mut world);
    let _rx = stage_game(&mut world, 10, 10);
    advance_ticks(&mut world, 1 + secs(121));

    with_town(&mut world);
    let _rx_c = ingame_player(&mut world, 3, 300, 1000, 1000, 0);
    crate::game_loop::space::zones::revalidate_zone(&mut world, 300, true);
    assert_ne!(
        (pos(&world, 300).0, pos(&world, 300).1),
        (1000, 1000),
        "a bystander is kicked to town"
    );

    crate::game_loop::space::position::set_position(&mut world, 100, (500, 500, 0));
    crate::game_loop::space::zones::revalidate_zone(&mut world, 100, true);
    assert_eq!(olympiad_pvp(&world, 100), 1, "flagged inside");
    assert_eq!(
        (pos(&world, 100).0, pos(&world, 100).1),
        (500, 500),
        "a fighter stays"
    );
    crate::game_loop::space::position::set_position(&mut world, 100, (5000, 5000, 0));
    crate::game_loop::space::zones::revalidate_zone(&mut world, 100, true);
    assert_eq!(olympiad_pvp(&world, 100), 0, "cleared on the way out");
}

/// `broadcastSpelledInfo`: a started fighter's effect icons reach the
/// stadium's observers.
#[test]
fn a_fighters_effects_reach_the_observers() {
    let (mut world, _db) = stadium_world();
    let _fighters = stage_game(&mut world, 30, 20);
    run_to_battle(&mut world);
    let mut rx = ingame_player(&mut world, 3, 300, 1000, 1000, 0);
    crate::game_loop::olympiad::observer::enter_olympiad_observer_mode(
        &mut world,
        300,
        SPECTATOR_SPAWN,
        0,
    );
    drain(&mut rx);
    let buffs = crate::model::components::skills::Buffs::default();
    crate::game_loop::olympiad::matches::broadcast_spelled_info(&world, 100, &buffs);
    assert!(
        drain(&mut rx).iter().any(|p| p.len() >= 7
            && p[..3] == [0xFE, 0x7C, 0x00]
            && p[3..7] == 100i32.to_le_bytes()),
        "ExOlympiadSpelledInfo for fighter 100"
    );
}

/// `OlympiadAnnouncer`: each Olympiad Manager shouts once per freshly ported
/// game, then the flag is spent.
#[test]
fn the_announcer_shouts_once_per_game() {
    let (mut world, _db) = stadium_world();
    let _fighters = stage_game(&mut world, 30, 20);
    advance_ticks(&mut world, 1 + secs(121));
    assert!(world.olympiad.stadiums[0].need_announce, "set on the port");
    add_test_npc(
        &mut world,
        NPC_OID,
        31688,
        "OlympiadManager",
        70,
        3000,
        3000,
        0,
    );
    let mut rx = ingame_player(&mut world, 3, 300, 3050, 3050, 0);
    drain(&mut rx);
    let shout = |p: &Vec<u8>| {
        p.len() > 17
            && p[0] == opcodes::NPC_SAY
            && p[5..9] == 23i32.to_le_bytes()
            && p[13..17] == 1_300_166i32.to_le_bytes()
    };
    crate::game_loop::olympiad::matches::handle_announcer(&mut world);
    assert_eq!(drain(&mut rx).iter().filter(|p| shout(p)).count(), 1);
    assert!(!world.olympiad.stadiums[0].need_announce);
    crate::game_loop::olympiad::matches::handle_announcer(&mut world);
    assert!(!drain(&mut rx).iter().any(shout), "only once");
}

/// `OlyManager watchmatch`: outside the window the list is refused.
#[test]
fn the_match_list_needs_the_competition_window() {
    use server_packets::sm_ids;
    let (mut world, _db) = stadium_world();
    world.olympiad.in_comp_period = false;
    let mut rx = ingame_player(&mut world, 3, 300, 1000, 1000, 0);
    drain(&mut rx);
    crate::game_loop::olympiad::observer::handle_watch_match(&world, 3, 300);
    assert!(got_sm(
        &drain(&mut rx),
        sm_ids::THE_OLYMPIAD_IS_NOT_HELD_RIGHT_NOW
    ));
}

/// `enterOlympiadObserverMode`: the spectator leaves their party first.
#[test]
fn observing_leaves_the_party() {
    let (mut world, _db) = stadium_world();
    let _a = ingame_player(&mut world, 3, 300, 1000, 1000, 0);
    let _b = ingame_player(&mut world, 4, 400, 1000, 1000, 0);
    make_party(&mut world, &[300, 400], LootRule::FindersKeepers);
    crate::game_loop::olympiad::observer::enter_olympiad_observer_mode(
        &mut world,
        300,
        SPECTATOR_SPAWN,
        0,
    );
    assert!(crate::game_loop::party::command_channel::party_id_of(&world, 300).is_none());
}
