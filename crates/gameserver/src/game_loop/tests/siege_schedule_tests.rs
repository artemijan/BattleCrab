use super::*;
use commons::number::ToNumber;

use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::siege::next_siege_millis;
use data::model::castle::{Castle, CastleSide};
use data::model::siege::Siege;
use data::siege_data::SiegeScheduleEntry;

const DAY_MS: i64 = 86_400_000;
const HOUR_MS: i64 = 3_600_000;

fn weekday_of(millis: i64) -> u32 {
    (millis.div_euclid(DAY_MS) + 3).rem_euclid(7).to_u32()
}

#[test]
fn next_siege_is_the_next_matching_weekday_and_hour() {
    // 1970-01-01 00:00 UTC was a Thursday (weekday 3).
    let thursday_midnight = 0i64;
    assert_eq!(weekday_of(thursday_midnight), 3, "epoch is Thursday");

    for now in [
        0i64,
        5 * DAY_MS + 3 * HOUR_MS,
        123_456_789_000,
        1_700_000_000_000,
    ] {
        for weekday in 0..7u32 {
            for hour in [0u32, 16, 20, 23] {
                let at = next_siege_millis(now, weekday, hour);
                assert!(at > now, "strictly future: now={now} -> {at}");
                assert_eq!(weekday_of(at), weekday, "on the target weekday");
                assert_eq!(
                    at.rem_euclid(DAY_MS),
                    i64::from(hour) * HOUR_MS,
                    "at hour:00"
                );
                assert!(at - now <= 7 * DAY_MS, "within a week");
            }
        }
    }
}

fn schedule_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    world.castles = vec![castle_row(1, "Gludio"), castle_row(2, "Dion")];
    world.sieges.insert(1, siege_with_attacker(1));
    world.sieges.insert(2, Siege::new(2));
    world.data.siege_schedule.insert(
        1,
        SiegeScheduleEntry {
            weekday: 6,
            hour: 16,
            enabled: true,
        },
    );
    world.data.siege_schedule.insert(
        2,
        SiegeScheduleEntry {
            weekday: 6,
            hour: 20,
            enabled: false,
        },
    );
    (world, db, l)
}

fn pending_siege_starts(world: &World) -> usize {
    armed_tasks(world, |t| matches!(t, ScheduledTask::SiegeStart { .. }))
}

#[test]
fn boot_arms_enabled_castles_and_a_distant_hop_only_re_arms() {
    let (mut world, _db, _l) = schedule_world();

    crate::game_loop::siege::schedule_all_at_boot(&mut world);
    assert_eq!(
        pending_siege_starts(&world),
        1,
        "only the enabled castle is armed"
    );

    // Calling the handler directly leaves the boot-armed task in the heap, so
    // measure the delta each firing adds.
    assert!(!world.sieges[&1].in_progress);
    let before = pending_siege_starts(&world);
    let now = commons::util::now_millis();
    crate::game_loop::siege::run_auto_task(&mut world, 1, now);
    assert!(
        !world.sieges[&1].in_progress,
        "a hop days out re-arms, it does not start the siege"
    );
    assert_eq!(
        pending_siege_starts(&world) - before,
        1,
        "and it arms exactly one next hop"
    );
}

#[test]
fn the_auto_task_ladder_starts_only_once_the_date_passes() {
    let (mut world, _db, _l) = schedule_world();
    let siege_at = next_siege_millis(commons::util::now_millis(), 6, 16);

    // 13_600_000 ms (3 h 46 m 40 s, not 1 h) is the registration-close rung.
    for remaining in [
        2 * DAY_MS,
        DAY_MS - 1,
        13_600_000 - 1,
        600_000 - 1,
        300_000 - 1,
        10_000 - 1,
    ] {
        let (mut w, _d, _l) = schedule_world();
        w.sieges.insert(1, siege_with_attacker(1));
        w.castle_mut(1).unwrap().siege_date = siege_at;
        crate::game_loop::siege::run_auto_task(&mut w, 1, siege_at - remaining);
        assert!(
            !w.sieges[&1].in_progress,
            "{remaining} ms out: re-arm, never start"
        );
        assert_eq!(
            pending_siege_starts(&w),
            1,
            "{remaining} ms out: exactly one next hop armed"
        );
    }

    world.castle_mut(1).unwrap().siege_date = siege_at;
    crate::game_loop::siege::run_auto_task(&mut world, 1, siege_at + 1);
    assert!(
        world.sieges[&1].in_progress,
        "the siege begins once its date is behind us"
    );
}

#[test]
fn an_hour_chosen_after_arming_is_honoured() {
    let (mut world, _db, _l) = schedule_world();
    let now = commons::util::now_millis();
    let fixed = next_siege_millis(now, 6, 16);

    crate::game_loop::siege::schedule_all_at_boot(&mut world);

    // Derived from `fixed`: on a Sunday between 16:00 and 20:00, a second
    // `next_siege_millis(.., 20)` returns today, which is before `fixed`.
    let chosen = fixed + 4 * 60 * 60 * 1000;
    world.castle_mut(1).unwrap().siege_date = chosen;

    crate::game_loop::siege::run_auto_task(&mut world, 1, fixed + 1);
    assert!(
        !world.sieges[&1].in_progress,
        "the fixed hour no longer starts the siege once an hour was chosen"
    );

    crate::game_loop::siege::run_auto_task(&mut world, 1, chosen + 1);
    assert!(
        world.sieges[&1].in_progress,
        "the siege begins at the hour the owner chose"
    );
}

#[test]
fn ending_a_siege_reopens_the_hour_picking_window() {
    let (mut world, _db, _l) = schedule_world();
    world.castle_mut(1).unwrap().time_registration_over = true;
    world.sieges.get_mut(&1).unwrap().in_progress = true;

    let before = commons::util::now_millis();
    crate::game_loop::siege::end_siege(&mut world, 1);

    let c = world.castle(1).unwrap();
    assert!(
        !c.time_registration_over,
        "the owner may pick the next siege's hour again"
    );
    let window = c.siege_time_registration_end - before;
    assert!(
        (DAY_MS - 5_000..=DAY_MS + 5_000).contains(&window),
        "the window is 24 h (got {window} ms)"
    );
}

#[test]
fn castle_info_overlay_carries_owner_tax_and_siege() {
    let (mut world, ..) = test_world();
    world.castles = vec![
        Castle {
            side: CastleSide::Dark,
            siege_date: 1_700_000_000_000,
            ..castle_row(1, "Gludio")
        },
        castle_row(2, "Dion"),
    ];
    // A castle with no owning clan still occupies its slot with an empty name,
    // or every later field shifts.
    let owner = Clan {
        castle_id: 1,
        ..test_clan(10, 100)
    };
    world.clans.insert(10, owner);
    world.cfg.feature.castle_buy_tax_dark = 8;
    world.cfg.feature.castle_buy_tax_neutral = 15;
    let mut siege = Siege::new(1);
    siege.in_progress = true;
    world.sieges.insert(1, siege);

    let pkt = crate::game_loop::siege::residence_info::ex_show_castle_info(&world);
    let mut r = commons::network::PacketReader::new(&pkt[3..]);
    assert_eq!(r.read_i32().unwrap(), 2, "one entry per castle in the list");

    // An unowned castle writes an empty name. The tax follows the side, whose
    // ordinal comes last. The siege date is in seconds, not the stored millis,
    // and 0 when none is scheduled.
    for (castle, id, owner, tax, siege_date, under_siege, side) in [
        ("Gludio", 1, "Clan10", 8, 1_700_000_000, 1, 2),
        ("Dion", 2, "", 15, 0, 0, 0),
    ] {
        assert_eq!(r.read_i32().unwrap(), id, "{castle}: id");
        assert_eq!(r.read_string().unwrap(), owner, "{castle}: owner clan name");
        assert_eq!(r.read_i32().unwrap(), tax, "{castle}: buy tax");
        assert_eq!(r.read_i32().unwrap(), siege_date, "{castle}: siege date");
        assert_eq!(r.read_u8().unwrap(), under_siege, "{castle}: in progress");
        assert_eq!(r.read_u8().unwrap(), side, "{castle}: CastleSide ordinal");
    }
}

#[test]
fn a_participant_standing_in_the_siege_zone_earns_fame_until_they_leave() {
    use data::model::siege::{Siege, SiegeClanType};
    use network::server_packets::sm_ids;

    const DIST: &str = data::DIST_GAME;
    const POS: (i32, i32, i32) = (-17964, 110_730, -1000);
    const PLAYER: i32 = 6101;
    const CASTLE: i32 = 1;
    const CID: u32 = 1;

    let build_at = |level: i32, class_id: i32| {
        let (mut world, _db, _l) = combat_test_world();
        world.data.zone_data = data::zone_data::ZoneData::load_from(DIST).into();
        world.cfg.character.castle_zone_fame_task_frequency = 300;
        world.cfg.character.castle_zone_fame_acquire_points = 125;
        // The dist ships `MaxPersonalFamePoints` 0, which would clamp the award
        // away; raise it.
        world.cfg.character.max_personal_fame_points = 1_000_000;
        world.cfg.character.fame_for_dead_players = false;
        let rx = ingame_caster(&mut world, CID, PLAYER, POS.0, POS.1);
        world.position_mut(PLAYER).z = POS.2;
        {
            let p = world.player_mut(PLAYER);
            p.clan_id = 700;
            p.level = level;
            p.class_id = class_id;
        }
        let mut siege = Siege::new(CASTLE);
        siege.in_progress = true;
        siege.add_clan(700, SiegeClanType::Attacker);
        world.sieges.insert(CASTLE, siege);
        zones::revalidate_zone(&mut world, PLAYER, true);
        (world, rx)
    };
    let build = || build_at(40, 2);

    let fame = |w: &World| w.player(PLAYER).fame;

    for (level, class_id) in [(39, 2), (40, 1)] {
        let (world, _rx) = build_at(level, class_id);
        assert!(
            !world.siege_fame_armed.contains_key(&PLAYER),
            "level {level}, class {class_id}: no fame task"
        );
    }

    let (mut world, mut rx) = build();
    assert!(
        world.siege_fame_armed.contains_key(&PLAYER),
        "standing in the zone as a participant arms the task"
    );
    assert_eq!(fame(&world), 0, "and pays nothing before the first tick");
    drain(&mut rx);
    advance_world(&mut world, 3001);
    assert_eq!(fame(&world), 125, "one payment after the frequency elapses");
    assert!(has_system_message(
        &drain(&mut rx),
        sm_ids::YOU_HAVE_ACQUIRED_S1_FAME
    ));
    advance_world(&mut world, 3001);
    assert_eq!(fame(&world), 250, "and it keeps ticking");

    let (mut world, _rx) = build();
    world.position_mut(PLAYER).x = 0;
    advance_world(&mut world, 3001);
    assert_eq!(fame(&world), 0, "no pay outside the zone");
    assert!(
        !world.siege_fame_armed.contains_key(&PLAYER),
        "and the task is not re-armed"
    );

    // A corpse is skipped while `FameForDeadPlayers` is off, but the task keeps
    // running.
    let (mut world, _rx) = build();
    world.vitals_mut(PLAYER).dead = true;
    advance_world(&mut world, 3001);
    assert_eq!(fame(&world), 0, "a corpse earns nothing…");
    world.vitals_mut(PLAYER).dead = false;
    advance_world(&mut world, 3001);
    assert_eq!(fame(&world), 125, "…but earns again once it stands up");
}

/// The next siege is the schedule's weekday and hour in the base date's week
/// (Sunday to Saturday), plus `SiegeCycle` (2) weeks if that is past; a stored
/// date still ahead is kept.
#[test]
fn the_next_castle_siege_is_two_weeks_on() {
    use crate::game_loop::siege::next_siege_date;
    // 1970-01-04 was a Sunday.
    let sunday = 3 * DAY_MS;
    let slot = sunday + 16 * HOUR_MS;
    let ended = slot + 2 * HOUR_MS;
    assert_eq!(next_siege_date(slot, ended, 6, 16, 2), slot + 14 * DAY_MS);
    let wednesday = sunday + 3 * DAY_MS;
    assert_eq!(next_siege_date(0, wednesday, 6, 16, 2), slot + 14 * DAY_MS);
    let saturday = sunday + 6 * DAY_MS;
    assert_eq!(next_siege_date(0, saturday, 6, 16, 2), slot + 14 * DAY_MS);
    let ahead = slot + 14 * DAY_MS;
    assert_eq!(next_siege_date(ahead, ended, 6, 16, 2), ahead);
    assert_eq!(next_siege_date(slot, ended, 6, 16, 1), slot + 7 * DAY_MS);
}

#[test]
fn the_auto_task_corrects_a_missed_date_and_seats_the_owner() {
    let (mut world, _db, _l) = schedule_world();
    let owner = Clan {
        castle_id: 1,
        ..test_clan(10, 100)
    };
    world.clans.insert(10, owner);
    let sunday = 3 * DAY_MS;
    world.castle_mut(1).unwrap().siege_date = sunday + 16 * HOUR_MS;
    let mut rx = ingame_player(&mut world, 9, 9009, 0, 0, 0);
    drain(&mut rx);

    let now = sunday + 2 * DAY_MS;
    crate::game_loop::siege::start_auto_task(&mut world, 1, now);

    let c = world.castle(1).unwrap();
    assert_eq!(c.siege_date, sunday + 16 * HOUR_MS + 14 * DAY_MS);
    assert!(has_system_message(
        &drain(&mut rx),
        server_packets::sm_ids::S1_HAS_ANNOUNCED_THE_NEXT_CASTLE_SIEGE_TIME
    ));
    assert!(world.sieges[&1].is_defender(10), "the owner is seated");
}

#[test]
fn registering_during_a_siege_hears_the_deadline_has_passed() {
    use crate::game_loop::siege::{RegisterOutcome, check_can_register, is_registration_over};
    let (mut world, _db, _l) = schedule_world();
    world.clans.insert(
        77,
        Clan {
            level: 5,
            ..test_clan(77, 7700)
        },
    );
    let siege_at = 3 * DAY_MS + 16 * HOUR_MS;
    world.castle_mut(1).unwrap().siege_date = siege_at;

    crate::game_loop::siege::run_auto_task(&mut world, 1, siege_at + 1);
    assert!(world.sieges[&1].in_progress);

    let later = siege_at + 30 * 60_000;
    assert!(is_registration_over(&world, 1, later));
    assert_eq!(
        check_can_register(&world, 1, 77, true, later),
        RegisterOutcome::RegistrationOver
    );
}
