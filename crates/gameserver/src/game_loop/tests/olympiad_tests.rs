//! Grand Olympiad (G25) slice 1: noble registration into the 1v1 waiting list
//! and its eligibility/timing gates.

use super::*;

use crate::game_loop::olympiad;
use data::model::olympiad::{CompetitionType, DEFAULT_POINTS};
use db::DbCommand;
use network::server_packets::{opcodes, sm_ids};

/// Makes `class_id` one of the classes the Olympiad crowns.
fn sixth_class(world: &mut World, class_id: i32) {
    world
        .data
        .categories
        .insert_for_test("SIXTH_CLASS_GROUP", &[class_id]);
}

/// A noble whose class (2) the fixture puts among the awakened ones.
fn make_noble(
    world: &mut World,
    client_id: u32,
    object_id: i32,
) -> UnboundedReceiver<bytes::Bytes> {
    sixth_class(world, 2);
    let rx = ingame_player(world, client_id, object_id, 0, 0, 0);
    set_level_class(world, object_id, 85, 2);
    world.player_mut(object_id).is_noble = true;
    rx
}

/// Open the competition window with plenty of time left to register.
fn open_games(world: &mut World) {
    world.olympiad.in_comp_period = true;
    world.olympiad.comp_end_tick = world.tick + 100_000; // ~2.7h at 100ms/tick
}

/// A 1v1 registration to the general list.
fn register_1v1(world: &mut World, oid: i32) -> bool {
    olympiad::register(world, oid, CompetitionType::NonClassed)
}

/// Java starts a new noble's record with the first registration; the second
/// one is refused with its own message.
#[test]
fn a_noble_registers_for_the_1v1_list_once() {
    let (mut world, _tx, _db, _l) = test_world();
    open_games(&mut world);
    let mut rx = make_noble(&mut world, 1, 100);

    assert!(register_1v1(&mut world, 100));
    assert!(
        world.olympiad.non_class_registers.contains(&100),
        "queued in the non-class list"
    );
    let noble = &world.olympiad.nobles[&100];
    assert_eq!(noble.points, DEFAULT_POINTS, "the default points");
    assert_eq!(noble.comp_done_week, 0);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_ARE_CURRENTLY_REGISTERED_FOR_A_1V1_CLASS_IRRELEVANT_MATCH
    ));

    assert!(!register_1v1(&mut world, 100), "a second time");
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::C1_IS_ALREADY_REGISTERED_ON_THE_WAITING_LIST_FOR_THE_ALL_CLASS_BATTLE
    ));
}

#[test]
fn a_registration_is_refused_with_its_reason() {
    type Arrange = fn(&mut World);
    let cases: [(&str, Arrange, Option<i16>); 4] = [
        (
            "the games are not running",
            |w| w.olympiad.in_comp_period = false,
            Some(sm_ids::THE_OLYMPIAD_GAMES_ARE_NOT_CURRENTLY_IN_PROGRESS),
        ),
        (
            // Less than 20 minutes to the end; 1 s here.
            "the list is closed",
            |w| w.olympiad.comp_end_tick = w.tick + 10,
            Some(sm_ids::PARTICIPATION_REQUESTS_ARE_NO_LONGER_BEING_ACCEPTED),
        ),
        (
            "the week's matches are fought",
            |w| {
                insert_noble(w, 100, 2, 10, 30, 0);
                w.olympiad.nobles.get_mut(&100).unwrap().comp_done_week = 30;
            },
            Some(sm_ids::THE_MAXIMUM_MATCHES_YOU_CAN_PARTICIPATE_IN_1_WEEK_IS_30),
        ),
        (
            "in a fight already",
            |w| start_olympiad_match(w, 100, 200),
            None,
        ),
    ];
    for (case, arrange, message) in cases {
        let (mut world, _tx, _db, _l) = test_world();
        open_games(&mut world);
        let mut rx = make_noble(&mut world, 1, 100);
        arrange(&mut world);
        drain(&mut rx);

        assert!(!register_1v1(&mut world, 100), "{case}");
        assert!(!world.olympiad.is_registered(100), "{case}");
        let out = drain(&mut rx);
        assert!(message.is_none_or(|id| has_sm(&out, id)), "{case}");
    }
}

#[test]
fn noble_unregisters_from_the_list() {
    let (mut world, _tx, _db, _l) = test_world();
    open_games(&mut world);
    let mut rx = make_noble(&mut world, 1, 100);

    // Nothing to leave yet.
    assert!(!olympiad::unregister(&mut world, 100));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_ARE_NOT_CURRENTLY_REGISTERED_FOR_THE_OLYMPIAD
    ));

    register_1v1(&mut world, 100);
    let _ = drain(&mut rx);
    assert!(olympiad::unregister(&mut world, 100));
    assert!(!world.olympiad.is_registered(100), "left the queue");
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_HAVE_BEEN_REMOVED_FROM_THE_OLYMPIAD_WAITING_LIST
    ));
}

/// The Grand Olympiad Manager (31688) end-to-end through its `Quest OlyManager`
/// bypasses: the join page, register, and unregister.
#[test]
fn oly_manager_dialog_registers_via_bypass() {
    let (mut world, _db_rx, _link) = quest_test_world();
    add_test_npc(&mut world, 700, 31688, "Folk", 70, 0, 0, 0);
    open_games(&mut world);
    let mut rx = make_noble(&mut world, 1, 100);

    // The join page substitutes the round / week / participant placeholders.
    bypass(&mut world, 1, "npc_700_Script OlyManager joinMatch");
    let html = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("join page served");
    assert!(
        !html.contains("%olympiad_participant%"),
        "placeholders were substituted"
    );

    // The register button enrolls the player and confirms.
    bypass(&mut world, 1, "npc_700_Script OlyManager register1v1");
    assert!(
        world.olympiad.non_class_registers.contains(&100),
        "registered via the NPC"
    );
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_ARE_CURRENTLY_REGISTERED_FOR_A_1V1_CLASS_IRRELEVANT_MATCH
    ));

    // The unregister button removes the player.
    bypass(&mut world, 1, "npc_700_Script OlyManager unregister");
    assert!(
        !world.olympiad.is_registered(100),
        "unregistered via the NPC"
    );
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_HAVE_BEEN_REMOVED_FROM_THE_OLYMPIAD_WAITING_LIST
    ));
}

/// A subclass-active character is turned away at the register button.
#[test]
fn oly_manager_rejects_subclass() {
    let (mut world, _db_rx, _link) = quest_test_world();
    add_test_npc(&mut world, 700, 31688, "Folk", 70, 0, 0, 0);
    sixth_class(&mut world, 2);
    open_games(&mut world);
    let mut rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    {
        let p = world.player_mut(100);
        p.class_id = 2;
        p.base_class_id = 2;
        p.level = 55;
        p.class_index = 1; // on a subclass
    }

    bypass(&mut world, 1, "npc_700_Script OlyManager register1v1");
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

/// `OlympiadEnabled`: off, the stored round and heroes are not taken, no season
/// clock is armed, and the shutdown does not write the empty state over them.
#[test]
fn a_disabled_olympiad_loads_runs_and_saves_nothing() {
    for enabled in [true, false] {
        let (mut world, _tx, mut db_rx, _l) = test_world();
        world.cfg.olympiad.enabled = enabled;
        let timers = world.scheduler.len();
        let round = db::DbEvent::OlympiadLoaded {
            current_cycle: 3,
            period: 0,
            olympiad_end: i64::MAX / 4,
            validation_end: 0,
            next_weekly_change: i64::MAX / 4,
            nobles: Vec::new(),
            eom: Vec::new(),
        };
        handle_db_event(&mut world, round);
        let heroes = db::DbEvent::HeroesLoaded {
            heroes: Vec::new(),
            counts: vec![(500, 1)],
            diary: Vec::new(),
            fights: Vec::new(),
        };
        handle_db_event(&mut world, heroes);

        let cycle = world.olympiad.current_cycle;
        assert_eq!(cycle == 3, enabled, "enabled {enabled}: the cycle");
        let counted = !world.olympiad.hero_counts.is_empty();
        assert_eq!(counted, enabled, "enabled {enabled}: the heroes");
        let clock = world.scheduler.len() > timers;
        assert_eq!(clock, enabled, "enabled {enabled}: the clock");

        drain_db(&mut db_rx);
        olympiad::save_all(&world);
        let saved = drain_db(&mut db_rx);
        let written = matches!(saved[..], [DbCommand::SaveOlympiad { .. }]);
        assert_eq!(written, enabled, "enabled {enabled}: the save");
        assert_eq!(saved.is_empty(), !enabled, "enabled {enabled}: the save");
    }
}

/// The scripts a disabled Olympiad leaves out are real ones, and only they go.
#[test]
fn a_disabled_olympiad_leaves_its_scripts_out() {
    let all = crate::scripts::build_registry();
    let rest = all.without(&olympiad::SCRIPTS);
    for name in olympiad::SCRIPTS {
        assert!(all.by_name(name).is_some(), "{name} is registered");
        assert!(rest.by_name(name).is_none(), "{name} is left out");
    }
    let manager = data::model::olympiad::OLYMPIAD_MANAGER_NPC;
    assert!(rest.first_talk_quests(manager).is_empty(), "no menu");
    let count = |registry: &game_loop::quests::QuestRegistry| registry.names().len();
    assert_eq!(count(&rest) + olympiad::SCRIPTS.len(), count(&all));
}

/// The boot load populates the state, and the shutdown save emits the same
/// noble record back to the DB.
#[test]
fn olympiad_persistence_round_trips() {
    use db::OlympiadNobleRow;
    let (mut world, _tx, mut db_rx, _l) = test_world();

    // Boot load: period 1 of cycle 3, one noble with earned points.
    olympiad::apply_loaded(
        &mut world,
        3,
        1,
        111,
        222,
        333,
        vec![OlympiadNobleRow {
            char_id: 500,
            name: "Fifth".into(),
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
    assert_eq!(n.name, "Fifth");
    assert_eq!(n.comp_won, 4);
    assert_eq!(n.comp_done_week, 2);

    // Shutdown save: the SaveOlympiad command carries the loaded state back.
    olympiad::save_all(&world);
    let mut sent = drain_db(&mut db_rx).into_iter();
    let Some(DbCommand::SaveOlympiad {
        current_cycle,
        period,
        nobles,
        ..
    }) = sent.find(|c| matches!(c, DbCommand::SaveOlympiad { .. }))
    else {
        panic!("SaveOlympiad emitted");
    };
    assert_eq!((current_cycle, period), (3, 1));
    assert_eq!(nobles.len(), 1);
    assert_eq!(nobles[0].char_id, 500);
    assert_eq!(nobles[0].points, 45);
    assert_eq!(nobles[0].comp_won, 4);
}

// Epoch day 2 (1970-01-03) was a Saturday; day 4 a Monday. 18:00 UTC on each.
const MS_PER_DAY: i64 = 86_400_000;
const SAT_1800: i64 = 2 * MS_PER_DAY + 18 * 3600 * 1000;
const MON_1800: i64 = 4 * MS_PER_DAY + 18 * 3600 * 1000;

/// The season clock follows `Olympiad.ini`: start hour, window length and
/// competition days were all `const`, so an operator moving the Olympiad to
/// weekday evenings changed nothing.
#[test]
fn the_competition_window_follows_the_configured_clock() {
    use olympiad::{in_comp_window, next_comp_start_delay_ms};
    const MINUTE: i64 = 60_000;
    const HOUR: i64 = 60 * MINUTE;
    // As shipped: 20:00, four hours, Friday and Saturday.
    let shipped = data::config::OlympiadConfig::default();
    // Monday, 20:30, for two hours.
    let mut moved = shipped.clone();
    moved.competition_days = vec![1];
    moved.start_hour = 20;
    moved.start_minute = 30;
    moved.comp_period_ms = 2 * HOUR;

    let sat_2000 = SAT_1800 + 2 * HOUR;
    let mon_2000 = MON_1800 + 2 * HOUR;
    let mon_2030 = mon_2000 + 30 * MINUTE;
    for (case, cfg, at, open) in [
        ("Sat 20:30", &shipped, sat_2000 + 30 * MINUTE, true),
        ("Sat 19:00", &shipped, sat_2000 - HOUR, false),
        // Past the 4 h window.
        ("Sun 01:00", &shipped, sat_2000 + 5 * HOUR, false),
        // Sunday and the weekdays before Friday are never competition days.
        (
            "Sun 20:30",
            &shipped,
            sat_2000 + MS_PER_DAY + 30 * MINUTE,
            false,
        ),
        ("Mon 20:30", &shipped, mon_2030, false),
        ("moved: Mon 20:31", &moved, mon_2030 + MINUTE, true),
        ("moved: Mon 20:29", &moved, mon_2030 - MINUTE, false),
        ("moved: Mon 23:30", &moved, mon_2030 + 3 * HOUR, false),
        // Saturday is no longer a competition day at all.
        ("moved: Sat 21:00", &moved, SAT_1800 + 3 * HOUR, false),
    ] {
        assert_eq!(in_comp_window(cfg, at), open, "{case}");
    }

    for (case, cfg, from, delay) in [
        ("Mon 20:00 to Fri 20:00", &shipped, mon_2000, 4 * MS_PER_DAY),
        ("Sat 19:00 to Sat 20:00", &shipped, sat_2000 - HOUR, HOUR),
        (
            "moved: Sat 18:00 to Mon 20:30",
            &moved,
            SAT_1800,
            2 * MS_PER_DAY + 2 * HOUR + 30 * MINUTE,
        ),
    ] {
        assert_eq!(next_comp_start_delay_ms(cfg, from), delay, "{case}");
    }
}

/// The round length follows `OlympiadPeriod` x `OlympiadPeriodMultiplier`, and
/// ends at noon, less the validation day.
#[test]
fn the_round_length_follows_the_configured_period() {
    // `OlympiadPeriod = MONTH`: one calendar month on.
    let month = data::config::OlympiadConfig::default();
    let mut week = month.clone();
    week.period = data::config::olympiad::OlympiadPeriod::Week;
    week.period_multiplier = 1;
    for (case, cfg, day) in [("a month: Feb 2", month, 32), ("a week: Jan 9", week, 8)] {
        let end = olympiad::next_olympiad_end(&cfg, SAT_1800);
        assert_eq!(end, day * MS_PER_DAY + 12 * 3600 * 1000, "{case}");
    }
}

#[test]
fn comp_start_opens_the_window_outside_validation_and_comp_end_closes_it() {
    let (mut world, _tx, _db, _l) = test_world();
    world.olympiad.period = 1;
    olympiad::handle_comp_start(&mut world);
    assert!(!world.olympiad.in_comp_period, "not during validation");

    world.olympiad.period = 0;
    olympiad::handle_comp_start(&mut world);
    assert!(world.olympiad.in_comp_period, "window opened");

    // A registrant, then the window closes and the queue is cleared.
    world.olympiad.non_class_registers.insert(42);
    olympiad::handle_comp_end(&mut world);
    assert!(!world.olympiad.in_comp_period, "window closed");
    assert!(
        world.olympiad.non_class_registers.is_empty(),
        "waiting list cleared at comp end"
    );
}

#[test]
fn weekly_change_adds_points_and_resets_matches() {
    use data::model::olympiad::NobleStats;
    let (mut world, _tx, _db, _l) = test_world();
    world.olympiad.period = 0;
    let mut noble = NobleStats::fresh(2, "N".into(), DEFAULT_POINTS); // 10 points
    noble.comp_done_week = 7;
    world.olympiad.nobles.insert(500, noble);

    olympiad::handle_weekly_change(&mut world);
    let n = &world.olympiad.nobles[&500];
    assert_eq!(n.points, 20, "weekly points added");
    assert_eq!(n.comp_done_week, 0, "weekly matches reset");

    // During validation the refresh is skipped.
    world.olympiad.period = 1;
    world.olympiad.nobles.get_mut(&500).unwrap().comp_done_week = 5;
    olympiad::handle_weekly_change(&mut world);
    let n = &world.olympiad.nobles[&500];
    assert_eq!(n.points, 20, "no points during validation");
    assert_eq!(n.comp_done_week, 5, "not reset during validation");
}

/// Queue `count` online players (object ids 1000..) into the non-class list.
fn queue_online(world: &mut World, count: i32) {
    for oid in 1000..1000 + count {
        let _ = ingame_player(world, oid.cast_unsigned(), oid, 0, 0, 0);
        world.olympiad.non_class_registers.insert(oid);
    }
}

#[test]
fn game_manager_pairs_waiting_nobles_into_stadiums() {
    let (mut world, _tx, _db, _l) = test_world();
    world.olympiad.in_comp_period = true;
    queue_online(&mut world, 21);

    olympiad::handle_game_manager(&mut world);

    // Eighty stadiums: everybody but the odd one out is drawn.
    assert_eq!(world.olympiad.matches.len(), 10);
    assert_eq!(world.olympiad.non_class_registers.len(), 1);
    assert!(world.olympiad.in_mode.is_empty(), "nobody is ported yet");
    let arenas: rustc_hash::FxHashSet<usize> =
        world.olympiad.matches.iter().map(|m| m.arena).collect();
    assert_eq!(arenas, (0..10).collect(), "the first ten stadiums");
    for m in &world.olympiad.matches {
        let [a, b] = [m.fighters[0].object_id, m.fighters[1].object_id];
        assert_ne!(a, b, "two distinct fighters");
        for oid in [a, b] {
            assert!(world.olympiad.is_in_competition(oid));
            assert!(!world.olympiad.is_registered(oid));
        }
    }
}

#[test]
fn game_manager_needs_the_minimum_before_making_matches() {
    let (mut world, _tx, _db, _l) = test_world();
    world.olympiad.in_comp_period = true;
    queue_online(&mut world, 9); // below the 10 non-classed threshold

    olympiad::handle_game_manager(&mut world);
    assert!(
        world.olympiad.matches.is_empty(),
        "no matches below the minimum"
    );
    assert_eq!(
        world.olympiad.non_class_registers.len(),
        9,
        "queue untouched"
    );
}

/// Stage a running battle between two nobles with the given points; returns
/// player A's outbound packet receiver.
fn stage_match(
    world: &mut World,
    a: i32,
    b: i32,
    pts_a: i32,
    pts_b: i32,
) -> UnboundedReceiver<bytes::Bytes> {
    use data::model::olympiad::{MatchState, NobleStats};
    let rx_a = ingame_player(world, a.cast_unsigned(), a, 500, 500, 0);
    let _rb = ingame_player(world, b.cast_unsigned(), b, 600, 600, 0);
    for (oid, pts, name) in [(a, pts_a, "A"), (b, pts_b, "B")] {
        let mut n = NobleStats::fresh(2, name.into(), DEFAULT_POINTS);
        n.points = pts;
        world.olympiad.nobles.insert(oid, n);
        let v = world.vitals_mut(oid);
        v.max_hp = 100;
        v.cur_hp = 100.0;
    }
    start_olympiad_match(world, a, b);
    let m = &mut world.olympiad.matches[0];
    m.state = MatchState::BattleInProgress;
    m.fighters[0].return_pos = Some((500, 500, 0));
    m.fighters[1].return_pos = Some((600, 600, 0));
    rx_a
}

/// The stadium's clock, until the bout is settled.
fn run_to_verdict(world: &mut World) {
    use data::model::olympiad::MatchState;
    for _ in 0..400 {
        if world
            .olympiad
            .match_in(0)
            .is_none_or(|m| m.state > MatchState::GameStopped)
        {
            return;
        }
        olympiad::handle_game_task(world, 0);
    }
    panic!("the bout never ended");
}

/// The dead one pays a fifth of the smaller of the two scores, but at least 1.
#[test]
fn a_death_moves_a_fifth_of_the_smaller_score() {
    for (before, after) in [((30, 20), (34, 16)), ((3, 3), (4, 2))] {
        let (mut world, _tx, _db, _l) = test_world();
        stage_match(&mut world, 100, 200, before.0, before.1);
        world.vitals_mut(200).dead = true;
        run_to_verdict(&mut world);

        let win = &world.olympiad.nobles[&100];
        let lose = &world.olympiad.nobles[&200];
        assert_eq!((win.points, lose.points), after, "from {before:?}");
        assert_eq!((win.comp_won, win.comp_done, win.comp_done_week), (1, 1, 1));
        assert_eq!(
            (lose.comp_lost, lose.comp_done, lose.comp_done_week),
            (1, 1, 1)
        );
    }
}

/// Nobody fell and nobody dealt more: both pay a fifth of their own points.
#[test]
fn a_timed_out_match_is_a_draw() {
    let (mut world, _tx, _db, _l) = test_world();
    stage_match(&mut world, 100, 200, 30, 20);

    run_to_verdict(&mut world);

    for (oid, points) in [(100, 24), (200, 16)] {
        let n = &world.olympiad.nobles[&oid];
        assert_eq!((n.comp_won, n.comp_lost, n.comp_done), (0, 0, 1));
        assert_eq!(n.comp_drawn, 1);
        assert_eq!(n.points, points);
    }
}

/// Time runs out with both standing: whoever dealt more wins.
#[test]
fn the_damage_decides_a_bout_nobody_lost() {
    let (mut world, _tx, _db, _l) = test_world();
    stage_match(&mut world, 100, 200, 30, 20);
    olympiad::matches::add_damage(&mut world, 200, 100, 40);
    olympiad::matches::add_damage(&mut world, 100, 200, 39);

    run_to_verdict(&mut world);

    assert_eq!(world.olympiad.nobles[&200].comp_won, 1);
    assert_eq!(world.olympiad.nobles[&200].points, 24);
    assert_eq!(world.olympiad.nobles[&100].comp_lost, 1);
    assert_eq!(world.olympiad.nobles[&100].points, 26);
}

/// Insert a noble record with the given competition record.
fn insert_noble(world: &mut World, oid: i32, class: i32, points: i32, done: i32, won: i32) {
    use data::model::olympiad::NobleStats;
    let mut n = NobleStats::fresh(class, format!("N{oid}"), DEFAULT_POINTS);
    n.points = points;
    n.comp_done = done;
    n.comp_won = won;
    world.olympiad.nobles.insert(oid, n);
}

/// The round ends with noble 100 the best, and only, one of class 88.
fn crown_in_a_round(world: &mut World) {
    insert_noble(world, 100, 88, 50, 15, 5);
    world.olympiad.period = 0;
    olympiad::handle_olympiad_end(world);
}

/// The heroes of the first `SaveHeroes` sent to the database.
#[track_caller]
fn saved_heroes(db_rx: &mut db::CmdRx) -> Vec<db::HeroRow> {
    let saved = drain_db(db_rx).into_iter().find_map(|c| match c {
        DbCommand::SaveHeroes { heroes } => Some(heroes),
        _ => None,
    });
    saved.expect("SaveHeroes emitted")
}

#[test]
fn heroes_are_the_top_eligible_noble_per_class() {
    let (mut world, _tx, _db, _l) = test_world();
    sixth_class(&mut world, 88);

    for (oid, class, points, done, won) in [
        (100, 88, 50, 15, 5),  // eligible, most points
        (200, 2, 70, 12, 3),   // another class
        (300, 88, 100, 5, 2),  // too few matches (< 10)
        (400, 88, 100, 15, 0), // no wins
    ] {
        insert_noble(&mut world, oid, class, points, done, won);
    }

    assert_eq!(
        olympiad::compute_heroes(&world),
        vec![(100, 88)],
        "the eligible noble of the class with the most points is hero"
    );
}

#[test]
fn olympiad_end_crowns_heroes_then_validation_starts_a_new_cycle() {
    let (mut world, _tx, _db, _l) = test_world();
    sixth_class(&mut world, 88);
    let _rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    insert_noble(&mut world, 100, 88, 50, 15, 5);
    world.olympiad.current_cycle = 3;
    world.olympiad.period = 0;

    // Round ends → validation period, the hero is crowned (online).
    olympiad::handle_olympiad_end(&mut world);
    assert_eq!(world.olympiad.period, 1, "entered validation");
    assert_eq!(world.olympiad.heroes, vec![(100, 88)]);
    // The crown alone grants nothing — Java's `computeNewHeroes` never calls
    // `setHero(true)`; the title comes from claiming it at the monument.
    assert!(
        !world.player(100).is_hero,
        "crowned but unclaimed carries no status"
    );
    olympiad::claim_hero(&mut world, 100);
    assert!(world.player(100).is_hero, "claiming grants it");

    // Validation ends → new cycle, clean noble table.
    olympiad::handle_validation_end(&mut world);
    assert_eq!(world.olympiad.period, 0, "back to competition");
    assert_eq!(world.olympiad.current_cycle, 4, "cycle advanced");
    assert!(world.olympiad.nobles.is_empty(), "noble table reset");
}

#[test]
fn heroes_persist_and_apply_on_login() {
    use db::HeroRow;
    let (mut world, _tx, mut db_rx, _l) = test_world();
    sixth_class(&mut world, 88);

    // Boot-load an existing hero crowned twice before.
    olympiad::apply_heroes_loaded(
        &mut world,
        &[HeroRow {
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
        vec![],
    );
    assert!(world.olympiad.is_hero(100), "loaded into the crown");

    // On login the crowned character regains hero status.
    let _rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    olympiad::on_enter_world(&mut world, 100);
    assert!(world.player(100).is_hero, "hero status re-applied on login");

    // A fresh round re-crowns them; the count increments and is persisted.
    crown_in_a_round(&mut world);
    let heroes = saved_heroes(&mut db_rx);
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

/// The round end banks a noble's trade points: with the player when online, in
/// `character_variables` when not.
#[test]
fn round_end_banks_trade_points() {
    use data::model::components::player::PlayerVariables;
    for online in [true, false] {
        let (mut world, _tx, mut db_rx, _l) = test_world();
        sixth_class(&mut world, 88);
        let _rx = online.then(|| ingame_player(&mut world, 1, 100, 0, 0, 0));
        // The sole classified noble: rank 1, and crowned hero.
        insert_noble(&mut world, 100, 88, 50, 15, 5);
        world.olympiad.period = 0;

        olympiad::handle_olympiad_end(&mut world);

        let banked = if online {
            let vars = world.comp::<PlayerVariables>(100);
            Some(vars.get_int(olympiad::UNCLAIMED_POINTS_VAR, 0).to_string())
        } else {
            banked_points(&drain_db(&mut db_rx), 100)
        };
        // Hero (30) + rank 1 (60) + a match won (10).
        assert_eq!(banked.as_deref(), Some("100"), "online: {online}");
        let left = world.olympiad.nobles[&100].points;
        assert_eq!(left, 0, "online: {online}: paid out once");
    }
}

/// The Olympiad Manager changes the banked points into Marks of Battle, but
/// not into a bag more than 80 % full: then the points stay banked.
#[test]
fn point_mark_exchange_gives_marks_of_battle() {
    use data::model::components::player::PlayerVariables;
    use olympiad::UNCLAIMED_POINTS_VAR;
    const EXCHANGE: &str = "npc_700_Script OlyManager calculatePointsDone";
    let banked = |world: &World| {
        let vars = world.comp::<PlayerVariables>(100);
        vars.get_int(UNCLAIMED_POINTS_VAR, 0)
    };
    let (mut world, _db_rx, _link) = quest_test_world();
    add_test_npc(&mut world, 700, 31688, "Folk", 70, 0, 0, 0);
    let mut rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    add_quest_items(&mut world, &[(45584, "Mark of Battle", true)]);
    world
        .comp_mut::<PlayerVariables>(100)
        .set_int(UNCLAIMED_POINTS_VAR, 10);
    let marks = world.cfg.olympiad.comp_reward_item;

    // A one-slot bag with one item in it.
    let slots = std::mem::replace(&mut world.cfg.character.inventory_max_no_dwarf, 1);
    give_item(&mut world, 100, 9_000_100, 57, 1000);
    drain(&mut rx);
    bypass(&mut world, 1, EXCHANGE);
    assert_eq!(item_count(&world, 100, marks), 0, "the bag is full");
    assert_eq!(banked(&world), 10, "banked points preserved");
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::UNABLE_TO_PROCESS_THIS_REQUEST_UNTIL_YOUR_INVENTORY_S_WEIGHT_AND_SLOT_COUNT_ARE_LESS_THAN_80_PERCENT_OF_CAPACITY
    ));

    // 10 points x 20 marks.
    world.cfg.character.inventory_max_no_dwarf = slots;
    bypass(&mut world, 1, EXCHANGE);
    assert_eq!(item_count(&world, 100, marks), 200);
    assert_eq!(banked(&world), 0, "banked points consumed");
}

#[test]
fn equipment_reward_opens_the_multisell() {
    let (mut world, _db_rx, _link) = quest_test_world();
    world
        .data
        .multisells
        .insert_for_test(data::multisell_data::MultisellList {
            list_id: 917,
            is_chance_multisell: false,
            apply_taxes: false,
            maintain_enchantment: false,
            ingredient_multiplier: 1.0,
            product_multiplier: 1.0,
            entries: Vec::new(),
            npcs_allowed: Some(rustc_hash::FxHashSet::from_iter([-1])),
        });
    add_test_npc(&mut world, 700, 31688, "Folk", 70, 0, 0, 0);
    let mut rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    set_level_class(&mut world, 100, 85, 148);
    world
        .data
        .categories
        .insert_for_test("SIXTH_SIGEL_GROUP", &[148]);

    bypass(
        &mut world,
        1,
        "npc_700_Script OlyManager showEquipmentReward",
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
    sixth_class(&mut world, 88);
    let mut rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    world.olympiad.period = 0;
    world.olympiad.current_cycle = 7;

    olympiad::handle_olympiad_end(&mut world);

    assert!(
        has_sm(
            &drain(&mut rx),
            sm_ids::ROUND_S1_OF_THE_OLYMPIAD_GAMES_HAS_NOW_ENDED
        ),
        "the round-ended announcement reaches online players"
    );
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
    sixth_class(&mut world, 2);
    let rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    set_level_class(&mut world, 100, 85, 2);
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
            (30392, "Infinity Shaper", false),
            (6842, "Hero Circlet", false),
        ],
    );

    // Pick an Infinity weapon from the list.
    bypass(&mut world, 1, "npc_701_Script MonumentOfHeroes give_30392");
    assert_eq!(
        inv_count(&world, 30392),
        1,
        "hero received the Infinity Shaper"
    );
    // A weapon id not on the list hands over nothing.
    bypass(&mut world, 1, "npc_701_Script MonumentOfHeroes give_9999");
    assert_eq!(inv_count(&world, 9999), 0, "a non-list id gives nothing");

    // The circlet, once.
    bypass(&mut world, 1, "npc_701_Script MonumentOfHeroes heroCirclet");
    assert_eq!(inv_count(&world, 6842), 1, "hero received the circlet");
    bypass(&mut world, 1, "npc_701_Script MonumentOfHeroes heroCirclet");
    assert_eq!(inv_count(&world, 6842), 1, "the circlet is not duplicated");
    drain(&mut rx);
}

/// **A non-hero is refused the hero rewards** — the weapon and the circlet
/// buttons each serve their "not a hero" page and grant nothing.
#[test]
fn monument_non_hero_is_refused() {
    let (mut world, _db, _l, mut rx) = monument_world();
    // Not pushed into `olympiad.heroes` → not a hero.
    add_quest_items(
        &mut world,
        &[
            (30392, "Infinity Shaper", false),
            (6842, "Hero Circlet", false),
        ],
    );
    let page = |file: &str| {
        dist_page(
            &format!("data/scripts/ai/others/MonumentOfHeroes/MonumentOfHeroes-{file}.html"),
            701,
        )
    };
    drain(&mut rx);

    bypass(&mut world, 1, "npc_701_Script MonumentOfHeroes give_30392");
    assert_eq!(inv_count(&world, 30392), 0, "F259: no weapon either");
    drain(&mut rx);

    bypass(&mut world, 1, "npc_701_Script MonumentOfHeroes heroWeapon");
    assert_eq!(any_html(&mut rx), page("weaponNo"));

    bypass(&mut world, 1, "npc_701_Script MonumentOfHeroes heroCirclet");
    assert_eq!(inv_count(&world, 6842), 0, "a non-hero gets no circlet");
    assert_eq!(any_html(&mut rx), page("circletNo"));
}

// ---------------------------------------------------------------------------
// Observer mode (spectating matches)
// ---------------------------------------------------------------------------

/// **The observer round-trip** — a spectator enters an arena (teleported in,
/// scoped to the match's instance, `ExOlympiadMode(3)`), then leaves (teleported
/// back, `ExOlympiadMode(0)`, observer state dropped).
#[test]
fn olympiad_observer_round_trip() {
    use data::model::components::player::OlympiadObserver;
    use data::model::components::space::InstanceId;
    let (mut world, _tx, _db, _l) = test_world();
    world.olympiad.in_comp_period = true;
    let _fighters = stage_match(&mut world, 100, 200, 10, 10);

    // The spectator, standing at a known return point, not in the match.
    let mut rx = ingame_player(&mut world, 3, 300, 1000, 1000, 0);
    drain(&mut rx);

    olympiad::enter_observer(&mut world, 3, 300, 0);
    assert!(olympiad::is_observing(&world, 300), "now observing");
    assert_eq!(
        world.comp::<OlympiadObserver>(300).return_pos,
        (1000, 1000, 0),
        "the return point was saved"
    );
    assert_eq!(
        world.objects.get_component::<InstanceId>(&300).map(|i| i.0),
        world.olympiad.stadiums.get(&0).copied(),
        "scoped into the stadium's instance"
    );
    let pos = world.position(300);
    assert_eq!(
        (pos.x, pos.y),
        (-88077, -252_849),
        "teleported to the stand"
    );
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[..4] == [0xFE, 0x7D, 0x00, 0x03]),
        "ExOlympiadMode(3) was sent"
    );

    olympiad::leave_observer(&mut world, 3, 300);
    assert!(!olympiad::is_observing(&world, 300), "no longer observing");
    assert!(
        world.objects.get_component::<InstanceId>(&300).is_none(),
        "back on the overworld"
    );
    // `exitOlympiadObserverMode` → `teleToLocation(_lastLoc, true)`: the return
    // is one of Java's four *scattering* teleports, so it lands within
    // `MaxOffsetOnTeleport` of where the spectator left rather than on it.
    let offset = world.cfg.character.teleport_offset();
    let pos = world.position(300);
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

/// A competitor (or a queued noble) can't observe.
#[test]
fn a_competitor_cannot_observe() {
    let (mut world, _tx, _db, _l) = test_world();
    world.olympiad.in_comp_period = true;
    let _fighters = stage_match(&mut world, 100, 200, 10, 10);
    add_test_npc(&mut world, 700, 31688, "Folk", 70, 500, 500, 0);
    world
        .objects
        .add_components(&100, data::model::components::player::LastFolkNpc(700));

    olympiad::change_arena(&mut world, 100, 100, 0);
    assert!(
        !olympiad::is_observing(&world, 100),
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

    bypass(&mut world, 1, "npc_701_Script MonumentOfHeroes heroList");

    let pkt = find_ex_opcode(&mut rx, 0x7A).expect("ExHeroList (0xFE 0x7A) was sent");
    let mut r = commons::network::PacketReader::new(&pkt[3..]);
    assert_eq!(r.read_i32(), Some(1), "one hero is listed");
    assert_eq!(r.read_string().as_deref(), Some("Aragorn"));
    assert_eq!(r.read_i32(), Some(88), "the class");
    assert_eq!(r.read_string().as_deref(), Some(""), "no clan");
    assert_eq!(r.read_i32(), Some(0), "no clan crest");
    assert_eq!(r.read_string().as_deref(), Some(""), "no alliance");
    assert_eq!(r.read_i32(), Some(0), "no alliance crest");
    assert_eq!(r.read_i32(), Some(3), "how many times a hero");
}

#[test]
fn hero_diary_window_renders_with_the_deed_list() {
    let (mut world, _tx, _rx, _l) = test_world();
    // The diary template lives in the dist html tree.
    world.data.root = data::DIST_GAME.to_string();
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

    olympiad::show_hero_diary(&mut world, 1, "?class=88&page=1");

    let pkts = drain(&mut rx);
    let pkt = pkts
        .iter()
        .find(|p| p[0] == server_packets::opcodes::NPC_HTML_MESSAGE)
        .expect("the diary page");
    // Java's `new NpcHtmlMessage()`: no NPC object id.
    assert_eq!(&pkt[1..5], &[0, 0, 0, 0]);
    let html = decode_npc_html(pkt).unwrap();
    for text in ["Aragorn", "For Gondor", "Gained Hero status"] {
        assert!(html.contains(text), "{text}: {html}");
    }

    // The hero's words are text: no button, and no page token filled in.
    world.olympiad.hero_info.get_mut(&100).unwrap().message =
        r#"<a action="bypass admin_heal">Gondor</a> %list%"#.into();
    olympiad::show_hero_diary(&mut world, 1, "?class=88&page=1");
    let html = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("the diary page");
    assert!(
        html.contains("&lt;a action=&quot;bypass admin_heal&quot;&gt;Gondor&lt;/a&gt; %list%"),
        "{html}"
    );
}

/// Java `Hero.isHero` is *crowned and claimed*: a hero who has not been to the
/// Monument of Heroes logs in without the status. `claimHero` (the monument's
/// `heroConfirm`, or a GM's `//givehero`) is what turns the crown into the
/// title — and pays the clan its `HeroPoints`.
#[test]
fn a_crowned_hero_has_no_status_until_they_claim_it() {
    let (mut world, _tx, mut db_rx, _l) = test_world();
    sixth_class(&mut world, 88);
    let mut rx = ingame_player(&mut world, 1, 100, 0, 0, 0);

    // Crown them, as the round end does.
    crown_in_a_round(&mut world);
    assert!(world.olympiad.is_unclaimed_hero(100), "crowned, unclaimed");
    assert!(!world.olympiad.is_hero(100), "not a hero yet");

    // Logging in grants nothing while the crown is unclaimed.
    olympiad::on_enter_world(&mut world, 100);
    assert!(
        !world.player(100).is_hero,
        "an unclaimed crown carries no hero status"
    );

    // A clan of level 5+ is paid the hero reputation on the claim.
    let clan_id = hero_clan(&mut world, 100, 5);
    let before = world.clans[&clan_id].reputation_score;
    drain(&mut rx);
    drain_db(&mut db_rx);

    olympiad::claim_hero(&mut world, 100);

    assert!(world.olympiad.is_hero(100), "claimed");
    assert!(world.player(100).is_hero, "hero status granted");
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
    // `setHeroGained` + `loadDiary`: in the window at once, not after a restart.
    let actions: Vec<(i8, i32)> = world.olympiad.hero_diary[&100]
        .iter()
        .map(|e| (e.action, e.param))
        .collect();
    assert_eq!(actions, vec![(2, 0)], "ACTION_HERO_GAINED, live");
    let out = drain(&mut rx);
    assert!(
        out.iter().any(|p| p[0] == opcodes::SOCIAL_ACTION),
        "the hero animation is broadcast"
    );
}

/// A level-`level` clan holding `member`, returning its id.
fn hero_clan(world: &mut World, member: i32, level: i32) -> i32 {
    let clan_id = 0x4200_0001;
    let mut clan = test_clan(clan_id, member);
    clan.level = level;
    clan.members = vec![clan_leader(member)];
    world.clans.insert(clan_id, clan);
    world.player_mut(member).clan_id = clan_id;
    clan_id
}

/// `Olympiad.updateMonthlyData` + `getClassLeaderBoard`: the round end freezes
/// the nobles into `olympiad_nobles_eom`, and the Olympiad Manager's rank page
/// reads *that* snapshot — `OlympiadShowMonthlyWinners = True` on this dist, so
/// the board shows the last completed cycle rather than the live one.
#[test]
fn the_round_end_snapshots_the_class_leaderboard() {
    let (mut world, _tx, mut db_rx, _l) = test_world();
    sixth_class(&mut world, 88);

    // Four class-88 nobles: two qualify (≥ 10 matches), ranked by points; one is
    // short of the match minimum; one is a different class.
    insert_noble(&mut world, 100, 88, 90, 12, 8);
    insert_noble(&mut world, 101, 88, 120, 11, 9);
    insert_noble(&mut world, 102, 88, 500, 9, 9); // 9 matches — not ranked
    insert_noble(&mut world, 103, 89, 999, 20, 20); // another class
    world.olympiad.period = 0;

    // Before the round ends the board is empty — the snapshot is the source.
    commons::assert_empty!(olympiad::class_leader_board(&world, 88));

    olympiad::handle_olympiad_end(&mut world);

    assert_eq!(
        olympiad::class_leader_board(&world, 88),
        vec!["N101".to_string(), "N100".to_string()],
        "ranked by points, descending; the sub-minimum noble is excluded"
    );
    assert_eq!(
        olympiad::class_leader_board(&world, 89),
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

/// **A fresh noble starts on `OlympiadStartPoints`, and the weekly cap is
/// `OlympiadMaxWeeklyMatches`.** Both were constants in `model::olympiad`.
#[test]
fn start_points_and_weekly_cap_follow_the_config() {
    let (mut world, _tx, _db, _l) = test_world();
    world.cfg.olympiad.start_points = 42;
    world.cfg.olympiad.max_weekly_matches = 2;
    open_games(&mut world);
    let mut rx = make_noble(&mut world, 1, 100);

    let registers_after = |world: &mut World, matches_done: i32| {
        if let Some(noble) = world.olympiad.nobles.get_mut(&100) {
            noble.comp_done_week = matches_done;
        }
        let taken = register_1v1(world, 100);
        world.olympiad.remove_registration(100);
        taken
    };
    assert!(registers_after(&mut world, 0));
    assert_eq!(world.olympiad.nobles[&100].points, 42);
    assert!(registers_after(&mut world, 1), "one of the two is left");
    drain(&mut rx);
    assert!(!registers_after(&mut world, 2), "both are fought");
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THE_MAXIMUM_MATCHES_YOU_CAN_PARTICIPATE_IN_1_WEEK_IS_30
    ));
}

/// R12b: `Hero.computeNewHeroes` takes the old hero's hero items — worn ones
/// come off first — and `deleteItemsInDb` clears the stored ones.
#[test]
fn a_season_end_strips_the_old_heroes_hero_items() {
    let (mut world, _tx, mut db_rx, _l) = test_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0100;
    let _rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    world.olympiad.heroes = vec![(100, 88)];
    world.player_mut(100).is_hero = true;
    // Infinity Blade, worn, and a plain sword next to it.
    let blade = inventory::add_inventory_item(&mut world, 100, 6611, 1).unwrap()[0];
    inventory::add_inventory_item(&mut world, 100, 1, 1).unwrap();
    {
        let World { data, objects, .. } = &mut world;
        objects
            .get_component_mut::<Inventory>(&100)
            .unwrap()
            .equip_item(
                &data.item_data,
                blade,
                data::model::inventory::OpenSlots::NONE,
            );
    }
    world.olympiad.period = 0;
    olympiad::handle_olympiad_end(&mut world);
    let inv = world.bag(100);
    assert_eq!(inv.count_of(6611), 0, "the hero weapon is gone");
    assert_eq!(inv.paperdoll_slot_of(blade), None);
    assert_eq!(inv.count_of(1), 1, "other items stay");
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(
        c,
        DbCommand::DeleteHeroItems { item_ids } if item_ids.contains(&6611)
    )));
}

// ---------------------------------------------------------------------------
// Parity audit 3: Olympiad and heroes
// ---------------------------------------------------------------------------

/// `ValidationEndTask.deleteNobles`: `TRUNCATE olympiad_nobles` goes to the
/// database ahead of the new round's save, so a restart cannot bring the old
/// round's nobles back.
#[test]
fn a_new_round_deletes_the_noble_rows() {
    let (mut world, _tx, mut db_rx, _l) = test_world();
    insert_noble(&mut world, 100, 88, 50, 15, 5);
    world.olympiad.period = 1;
    drain_db(&mut db_rx);

    olympiad::handle_validation_end(&mut world);

    let cmds = drain_db(&mut db_rx);
    let delete = cmds
        .iter()
        .position(|c| matches!(c, DbCommand::DeleteOlympiadNobles))
        .expect("the noble rows are deleted");
    let save = cmds
        .iter()
        .position(|c| matches!(c, DbCommand::SaveOlympiad { .. }))
        .expect("the new round is saved");
    assert!(delete < save, "deleted before the new round's save");
}

/// The bank of one offline noble's trade points, from the round end's
/// `StoreCharVar` commands.
fn banked_points(cmds: &[DbCommand], oid: i32) -> Option<String> {
    cmds.iter().find_map(|c| match c {
        DbCommand::StoreCharVar {
            char_id,
            var,
            value,
        } if *char_id == oid && var == olympiad::UNCLAIMED_POINTS_VAR => Some(value.clone()),
        _ => None,
    })
}

/// `loadNoblesRank` orders by points, then matches, then wins. Two nobles on
/// equal points: rank 1 (60) goes to the one with more matches, the other
/// falls to rank 3 (45); each adds 10 for a won match. The ids are chosen so
/// that an id order would pick the other one.
#[test]
fn rank_ties_go_to_matches_then_wins() {
    // How many each fought and won.
    for (label, first, second) in [
        ("more matches come first", (15, 5), (12, 5)),
        ("equal matches: more wins come first", (15, 6), (15, 5)),
    ] {
        let (mut world, _tx, mut db_rx, _l) = test_world();
        world.olympiad.period = 0;
        insert_noble(&mut world, 300, 2, 50, first.0, first.1);
        insert_noble(&mut world, 200, 2, 50, second.0, second.1);

        olympiad::handle_olympiad_end(&mut world);
        let cmds = drain_db(&mut db_rx);
        for (oid, points) in [(300, "70"), (200, "55")] {
            let banked = banked_points(&cmds, oid);
            assert_eq!(banked.as_deref(), Some(points), "{label}: {oid}");
        }
    }
}

/// `Olympiad.load` with the round's end already past: `setNewOlympiadEnd`
/// moves the weekly refresh a full week on from boot, instead of firing the
/// overdue one at once.
#[test]
fn an_expired_round_at_boot_moves_the_weekly_refresh_on() {
    let (mut world, _tx, _db, _l) = test_world();
    world.olympiad.period = 0;
    world.olympiad.olympiad_end = MON_1800 - 40 * MS_PER_DAY;
    world.olympiad.next_weekly_change = MON_1800 - 30 * MS_PER_DAY;

    olympiad::schedule_at_boot_at(&mut world, MON_1800);

    assert_eq!(
        world.olympiad.next_weekly_change,
        MON_1800 + world.cfg.olympiad.weekly_period_ms,
        "a week from boot"
    );
    assert!(world.olympiad.olympiad_end > MON_1800, "a new round end");

    // A round still running keeps its persisted refresh.
    let (mut world, _tx, _db, _l) = test_world();
    world.olympiad.period = 0;
    world.olympiad.olympiad_end = MON_1800 + 10 * MS_PER_DAY;
    world.olympiad.next_weekly_change = MON_1800 + 2 * MS_PER_DAY;

    olympiad::schedule_at_boot_at(&mut world, MON_1800);

    assert_eq!(world.olympiad.next_weekly_change, MON_1800 + 2 * MS_PER_DAY);
    assert_eq!(world.olympiad.olympiad_end, MON_1800 + 10 * MS_PER_DAY);
}

/// `Hero.claimHero` pays the clan only from clan level 5.
#[test]
fn a_level_4_clan_gets_no_hero_reputation() {
    let (mut world, _tx, _db, _l) = test_world();
    sixth_class(&mut world, 88);
    let mut rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    crown_in_a_round(&mut world);
    let clan_id = hero_clan(&mut world, 100, 4);
    drain(&mut rx);

    olympiad::claim_hero(&mut world, 100);

    assert_eq!(world.clans[&clan_id].reputation_score, 0, "no reputation");
    assert!(
        !has_sm(
            &drain(&mut rx),
            sm_ids::CLAN_MEMBER_C1_WAS_NAMED_A_HERO_S2_POINTS_HAVE_BEEN_ADDED_TO_YOUR_CLAN_REPUTATION
        ),
        "and no clan message"
    );
    assert!(
        world.olympiad.is_hero(100),
        "the claim itself still goes through"
    );
}

/// `Attackable`'s raid-point award: `Hero.setRBkilled` for each noble who
/// gets raid points — a `heroes_diary` row (action 1, the boss's npc id) and
/// the live entry. A non-noble gets no diary line.
#[test]
fn a_raid_kill_reaches_a_nobles_hero_diary() {
    const BOSS_NPC: i32 = 29001;
    let (mut world, mut db_rx, _l) = combat_test_world();
    register_npc_hp(&mut world, BOSS_NPC, "RaidBoss", 20, 100_000.0);
    let mut t = world.data.npc_data.get(BOSS_NPC).unwrap().clone();
    t.raid_points = 100.0;
    world.data.npc_data.insert_for_test(t);

    for (noble, oid) in [(true, 9950_i32), (false, 9951)] {
        let boss = NPC_OID + 40 + (oid - 9950);
        let _rx = ingame_caster(&mut world, oid.cast_unsigned(), oid, 0, 0);
        if noble {
            world.player_mut(oid).is_noble = true;
        }
        add_test_npc(&mut world, boss, BOSS_NPC, "RaidBoss", 20, 60, 0, 0);
        world
            .comp_mut::<AggroList>(boss)
            .0
            .entry(oid)
            .or_default()
            .damage = 500.0;
        drain_db(&mut db_rx);

        crate::game_loop::npc::death::npc_do_die(&mut world, boss, oid);

        let rows: Vec<(i32, i32)> = drain_db(&mut db_rx)
            .into_iter()
            .filter_map(|c| match c {
                DbCommand::SaveHeroDiary {
                    char_id,
                    action,
                    param,
                    ..
                } => Some((char_id, action * 100_000 + param)),
                _ => None,
            })
            .collect();
        let live: Vec<(i8, i32)> = world
            .olympiad
            .hero_diary
            .get(&oid)
            .map_or_default(|d| d.iter().map(|e| (e.action, e.param)).collect());
        if noble {
            assert_eq!(rows, vec![(oid, 100_000 + BOSS_NPC)], "the diary row");
            assert_eq!(live, vec![(1, BOSS_NPC)], "and the live entry");
        } else {
            assert!(rows.is_empty() && live.is_empty(), "not a noble: no diary");
        }
    }
}

/// `computeNewHeroes` keeps every `heroes` row (`played = 0`) and counts on
/// from it: a hero who sat a round out is on their second crown, not a first.
#[test]
fn a_hero_who_skipped_a_round_counts_on() {
    let (mut world, _tx, mut db_rx, _l) = test_world();
    sixth_class(&mut world, 88);
    // No current crown; char 100 was hero once, two rounds ago.
    olympiad::apply_heroes_loaded(&mut world, &[], vec![(100, 1)], vec![], vec![]);
    drain_db(&mut db_rx);

    crown_in_a_round(&mut world);

    let heroes = saved_heroes(&mut db_rx);
    assert_eq!(heroes[0].count, 2, "second crown");
    assert_eq!(world.olympiad.hero_counts[&100], 2);
}

const HERO_SKILL: i32 = 395;

/// `setHero(false)` removes the hero skills with `cancelEffect`, so a running
/// hero buff ends with the crown.
#[test]
fn losing_the_crown_ends_a_running_hero_buff() {
    let (mut world, _tx, _db, _l) = test_world();
    world
        .data
        .skill_trees
        .set_hero_skills_for_test(vec![(HERO_SKILL, 1)]);
    let _rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    crate::game_loop::admin::hero::set_hero(&mut world, 100, true);
    assert!(knows(&world, HERO_SKILL, 100));
    give_flag_buff(&mut world, 100, HERO_SKILL, 0);

    crate::game_loop::admin::hero::set_hero(&mut world, 100, false);

    assert!(!knows(&world, HERO_SKILL, 100), "the skill is gone");
    assert!(
        !all_buff_ids(&world, 100).contains(&HERO_SKILL),
        "and so is its running effect"
    );
}

/// The subclass bank does not keep the hero skills: uncrowned while on a
/// subclass, a former hero gets none back on returning to the base class. A
/// hero still crowned gets them back (`regiveTemporarySkills`).
#[test]
fn hero_skills_do_not_come_back_from_the_subclass_bank() {
    use crate::game_loop::character::subclass::{add_subclass, set_active_class};
    for still_hero in [false, true] {
        let (mut world, _db, _l) = combat_test_world();
        let base = world.data.player_templates.get(0).unwrap().clone();
        let mut sub = base.clone();
        sub.class_id = 3;
        world.data.player_templates = data::PlayerTemplateData::from_vec(vec![base, sub]).into();
        world
            .data
            .skill_trees
            .set_hero_skills_for_test(vec![(HERO_SKILL, 1)]);
        let _rx = ingame_caster(&mut world, 1, 2001, 0, 0);
        add_subclass(&mut world, 2001, 3).unwrap();
        crate::game_loop::admin::hero::set_hero(&mut world, 2001, true);
        assert!(knows(&world, HERO_SKILL, 2001));

        assert!(set_active_class(&mut world, 2001, 1));
        assert!(!knows(&world, HERO_SKILL, 2001), "none on the subclass");
        if !still_hero {
            crate::game_loop::admin::hero::set_hero(&mut world, 2001, false);
        }
        assert!(set_active_class(&mut world, 2001, 0));

        assert_eq!(
            knows(&world, HERO_SKILL, 2001),
            still_hero,
            "hero skills on the base class only while still a hero"
        );
    }
}
