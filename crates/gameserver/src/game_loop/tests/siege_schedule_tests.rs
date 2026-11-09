//! The siege schedule: `SiegeSchedule.xml`, Java's `setNextSiegeDate`,
//! the `startAutoTask` chain and `saveCastleSiege`.

use super::*;

use crate::data::siege_data::{SiegeScheduleEntry, load_siege_schedule};
use crate::game_loop::siege::next_siege_date;
use crate::model::castle::{Castle, CastleSide};
use crate::model::siege::{Siege, SiegeClanType};
use crate::network::server_packets::sm_ids;
use crate::scheduler::ScheduledTask;

const DIST: &str = crate::data::DIST_GAME;
const DAY_MS: i64 = 86_400_000;
const HOUR_MS: i64 = 3_600_000;
/// 2026-11-04 00:00 UTC, a Wednesday (epoch day 20761).
const WEDNESDAY: i64 = 20_761 * DAY_MS;
const SUNDAY_BEFORE: i64 = WEDNESDAY - 3 * DAY_MS;

fn weekday_of(millis: i64) -> u32 {
    (millis.div_euclid(DAY_MS) + 3).rem_euclid(7) as u32
}

/// `setNextSiegeDate` from a Wednesday: `DAY_OF_WEEK = SUNDAY` lands on the
/// week's first day, behind now, so `SiegeCycle` weeks are added: the
/// Sunday after next, not the coming one. Now's milliseconds stay.
#[test]
fn the_next_date_is_the_weeks_sunday_plus_the_cycle() {
    assert_eq!(weekday_of(WEDNESDAY), 2, "a Wednesday");
    let now = WEDNESDAY + 10 * HOUR_MS + 1_234;
    let at = next_siege_date(0, now, 6, 20, 2);
    assert_eq!(at, SUNDAY_BEFORE + 14 * DAY_MS + 20 * HOUR_MS + 234);
    assert_eq!(weekday_of(at), 6);
    // A one-week cycle gives the coming Sunday.
    assert_eq!(
        next_siege_date(0, now, 6, 20, 1),
        SUNDAY_BEFORE + 7 * DAY_MS + 20 * HOUR_MS + 234
    );
}

/// On a Sunday before the hour the date stays today; after it, the cycle.
#[test]
fn on_the_day_itself_the_hour_decides() {
    let morning = SUNDAY_BEFORE + 9 * HOUR_MS;
    assert_eq!(
        next_siege_date(0, morning, 6, 20, 2),
        SUNDAY_BEFORE + 20 * HOUR_MS
    );
    let night = SUNDAY_BEFORE + 21 * HOUR_MS;
    assert_eq!(
        next_siege_date(0, night, 6, 20, 2),
        SUNDAY_BEFORE + 14 * DAY_MS + 20 * HOUR_MS
    );
}

/// A stored future date is the base: its own week's Sunday at the hour.
#[test]
fn a_future_stored_date_is_the_base() {
    let stored = WEDNESDAY + 7 * DAY_MS + 5 * HOUR_MS;
    assert_eq!(
        next_siege_date(stored, WEDNESDAY, 6, 16, 2),
        SUNDAY_BEFORE + 7 * DAY_MS + 16 * HOUR_MS
    );
}

/// The dist schedule: Giran and Goddard, Sunday 20:00, five a day; the
/// other castles are commented out.
#[test]
fn the_dist_schedule_has_giran_and_goddard() {
    let sched = load_siege_schedule(DIST);
    let mut ids: Vec<i32> = sched.keys().copied().collect();
    ids.sort_unstable();
    assert_eq!(ids, vec![3, 7]);
    for e in sched.values() {
        assert_eq!((e.weekday, e.hour, e.max_concurrent), (6, 20, 5));
        assert!(e.enabled);
    }
}

fn entry(hour: u32, enabled: bool) -> SiegeScheduleEntry {
    SiegeScheduleEntry {
        weekday: 6,
        hour,
        max_concurrent: 5,
        enabled,
    }
}

/// Castles 1 (enabled, with an attacker registered) and 2 (disabled).
fn schedule_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    world.castles = vec![castle_row(1, "Gludio"), castle_row(2, "Dion")];
    let mut siege = Siege::new(1);
    siege.add_clan(700, SiegeClanType::Attacker);
    world.sieges.insert(1, siege);
    world.sieges.insert(2, Siege::new(2));
    world.data.siege_schedule.insert(1, entry(16, true));
    world.data.siege_schedule.insert(2, entry(20, false));
    (world, db, l)
}

fn pending_siege_starts(world: &World) -> usize {
    world
        .scheduler
        .pending_tasks_for_test()
        .iter()
        .filter(|t| matches!(t, ScheduledTask::SiegeStart { .. }))
        .count()
}

/// Boot arms one chain per enabled castle and corrects its past date
/// (`correctSiegeDateTime`); a hop days out re-arms rather than starting.
#[test]
fn boot_arms_enabled_castles_and_a_distant_hop_only_re_arms() {
    let (mut world, _db, _l) = schedule_world();
    let now = commons::util::now_millis();

    crate::game_loop::siege::schedule_all_at_boot(&mut world);
    assert_eq!(
        pending_siege_starts(&world),
        1,
        "only the enabled castle is armed"
    );
    let date = world.castles[0].siege_date;
    assert!(date > now && weekday_of(date) == 6, "corrected to a Sunday");
    assert_eq!(world.castles[1].siege_date, 0, "the disabled one is left");
    assert_eq!(world.sieges[&1].registered_date, Some(date));

    let before = pending_siege_starts(&world);
    crate::game_loop::siege::run_auto_task(&mut world, 1, now);
    assert!(!world.sieges[&1].in_progress, "a hop days out re-arms");
    assert_eq!(pending_siege_starts(&world) - before, 1);
}

/// A hop of a chain `startAutoTask` replaced fires as a no-op.
#[test]
fn a_replaced_chain_does_nothing() {
    let (mut world, _db, _l) = schedule_world();
    crate::game_loop::siege::schedule_all_at_boot(&mut world);
    let date = world.castles[0].siege_date;
    world.castles[0].siege_date = commons::util::now_millis() - 1;
    let stale = world.sieges[&1].auto_task_seq - 1;
    crate::game_loop::siege::handle_scheduled_siege_start(&mut world, 1, stale);
    assert!(!world.sieges[&1].in_progress);
    world.castles[0].siege_date = date;
}

/// The ladder walks down Java's rungs and only then starts. The 24 h rung
/// closes registration (`_isRegistrationOver`).
#[test]
fn the_auto_task_ladder_starts_only_once_the_date_passes() {
    let siege_at = WEDNESDAY + 4 * DAY_MS + 16 * HOUR_MS;
    // 13_600_000 is Java's registration-close rung: its comment claims "1 hr"
    // but the literal is 3 h 46 m 40 s.
    for remaining in [
        2 * DAY_MS,
        DAY_MS - 1,
        13_600_000 - 1,
        600_000 - 1,
        300_000 - 1,
        10_000 - 1,
    ] {
        let (mut w, _d, _l) = schedule_world();
        w.castles[0].siege_date = siege_at;
        crate::game_loop::siege::run_auto_task(&mut w, 1, siege_at - remaining);
        assert!(!w.sieges[&1].in_progress, "{remaining} ms out: re-arm");
        assert_eq!(pending_siege_starts(&w), 1, "{remaining} ms out: one hop");
        assert_eq!(
            w.sieges[&1].registration_over,
            remaining == DAY_MS - 1,
            "{remaining} ms out: only the 24 h rung closes registration"
        );
    }

    let (mut world, _db, _l) = schedule_world();
    world.castles[0].siege_date = siege_at;
    crate::game_loop::siege::run_auto_task(&mut world, 1, siege_at + 1);
    assert!(world.sieges[&1].in_progress, "the siege begins");
    assert_eq!(pending_siege_starts(&world), 0, "and the chain ends");
    assert_eq!(world.castles[0].siege_date, siege_at, "the date stays");
}

/// An hour the owner chose after the chain was armed is honoured: every
/// hop re-reads the date.
#[test]
fn an_hour_chosen_after_arming_is_honoured() {
    let (mut world, _db, _l) = schedule_world();
    crate::game_loop::siege::schedule_all_at_boot(&mut world);
    let fixed = world.castles[0].siege_date;
    let chosen = fixed + 4 * HOUR_MS;
    world.castles[0].siege_date = chosen;

    crate::game_loop::siege::run_auto_task(&mut world, 1, fixed + 1);
    assert!(!world.sieges[&1].in_progress, "not at the old hour");
    crate::game_loop::siege::run_auto_task(&mut world, 1, chosen + 1);
    assert!(world.sieges[&1].in_progress, "at the chosen one");
}

/// `saveCastleSiege` at the end: the next date (two weeks out on the
/// cycle), 24 h for the owner to pick the hour, the date announced, a new
/// chain.
#[test]
fn ending_a_siege_sets_the_next_date_and_reopens_the_window() {
    let (mut world, _db, _l) = schedule_world();
    let mut rx = ingame_player(&mut world, 1, 9001, 0, 0, 0);
    world.castles[0].time_registration_over = true;
    world.sieges.get_mut(&1).unwrap().in_progress = true;
    drain(&mut rx);

    let before = commons::util::now_millis();
    crate::game_loop::siege::end_siege(&mut world, 1);

    let c = &world.castles[0];
    assert!(
        !c.time_registration_over,
        "the owner may pick the hour again"
    );
    let window = c.siege_time_registration_end - before;
    assert!(
        (DAY_MS - 5_000..=DAY_MS + 5_000).contains(&window),
        "{window}"
    );
    assert!(c.siege_date > before && weekday_of(c.siege_date) == 6);
    assert!(!world.sieges[&1].registration_over);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::S1_HAS_ANNOUNCED_THE_NEXT_CASTLE_SIEGE_TIME
    ));
    assert_eq!(pending_siege_starts(&world), 1, "a new chain");
}

/// A siege with no attackers is cancelled: the owner keeps the castle with
/// the blood-alliance reward, and the next date is set.
#[test]
fn a_siege_without_attackers_is_cancelled() {
    let (mut world, _db, _l) = schedule_world();
    world.sieges.insert(1, Siege::new(1));
    world.clans.insert(
        500,
        Clan {
            castle_id: 1,
            ..test_clan(500, 8002)
        },
    );
    world.cfg.siege.blood_alliance_reward = 1;
    let mut rx = ingame_player(&mut world, 1, 9001, 0, 0, 0);
    drain(&mut rx);

    crate::game_loop::siege::start_siege(&mut world, 1);

    assert!(!world.sieges[&1].in_progress);
    assert_eq!(world.clans[&500].blood_alliance_count, 1);
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::S1_S_SIEGE_WAS_CANCELLED_BECAUSE_THERE_WERE_NO_CLANS_THAT_PARTICIPATED
    ));
    assert!(world.castles[0].siege_date > commons::util::now_millis());

    // Unowned: "lack of interest".
    world.clans.get_mut(&500).unwrap().castle_id = 0;
    crate::game_loop::siege::start_siege(&mut world, 1);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THE_SIEGE_OF_S1_HAS_BEEN_CANCELLED_DUE_TO_LACK_OF_INTEREST
    ));
}

/// `maxConcurrent`: a date already taken by that many castles still moves
/// the castle's date but isn't registered or announced, and registration
/// stays over.
#[test]
fn a_full_date_closes_registration() {
    let (mut world, _db, _l) = schedule_world();
    world.data.siege_schedule.insert(
        1,
        SiegeScheduleEntry {
            max_concurrent: 1,
            ..entry(16, true)
        },
    );
    world.data.siege_schedule.insert(
        2,
        SiegeScheduleEntry {
            max_concurrent: 1,
            ..entry(16, true)
        },
    );
    world.sieges.get_mut(&1).unwrap().in_progress = true;
    world.sieges.get_mut(&2).unwrap().in_progress = true;
    // Both end within the same second (`getSiegeDates` counts dates less
    // than a second apart).
    crate::game_loop::siege::end_siege(&mut world, 1);
    crate::game_loop::siege::end_siege(&mut world, 2);
    let (d1, d2) = (world.castles[0].siege_date, world.castles[1].siege_date);
    assert!((d1 - d2).abs() < 1000, "the same date, both moved");
    assert!(!world.sieges[&1].registration_over);
    assert!(
        world.sieges[&2].registration_over,
        "the second is over the cap"
    );
    assert_eq!(world.sieges[&2].registered_date, None);
}

/// `ExShowCastleInfo` reports live ownership rather than the static
/// all-unowned list it sent until 2026-08-05.
///
/// The overlay is what the world map draws, so every field is a visible claim:
/// who holds the castle, what it taxes, when it is next besieged, and whether
/// a siege is running right now.
#[test]
fn castle_info_overlay_carries_owner_tax_and_siege() {
    use crate::network::server_packets;

    let (mut world, ..) = test_world();
    world.castles = vec![
        Castle {
            side: CastleSide::Dark,
            siege_date: 1_700_000_000_000,
            ..castle_row(1, "Gludio")
        },
        castle_row(2, "Dion"),
    ];
    // Gludio is held; Dion is not. A castle with no owning clan must still
    // occupy its slot with an empty name, or every field after it shifts.
    world.clans.insert(10, owning_clan(10, 1));
    world.cfg.feature.castle_buy_tax_dark = 8;
    // A neutral castle's percent is its owner's `TAX_RATE_<id>`.
    crate::game_loop::upkeep::global_vars::set(&mut world, "TAX_RATE_2", 15);
    let mut siege = Siege::new(1);
    siege.in_progress = true;
    world.sieges.insert(1, siege);

    let pkt = server_packets::ex_show_castle_info(&world);
    let mut r = commons::network::PacketReader::new(&pkt[3..]);
    assert_eq!(r.read_i32().unwrap(), 2, "one entry per castle in the list");

    assert_eq!(r.read_i32().unwrap(), 1, "Gludio id");
    assert_eq!(r.read_string().unwrap(), "Clan10", "owner clan name");
    assert_eq!(r.read_i32().unwrap(), 8, "buy tax follows the DARK side");
    assert_eq!(
        r.read_i32().unwrap(),
        1_700_000_000,
        "siege date in SECONDS, not the millis it is stored as"
    );
    assert_eq!(r.read_u8().unwrap(), 1, "siege in progress");
    assert_eq!(r.read_u8().unwrap(), 2, "CastleSide::Dark ordinal");

    assert_eq!(r.read_i32().unwrap(), 2, "Dion id");
    assert_eq!(r.read_string().unwrap(), "", "unowned writes an empty name");
    assert_eq!(r.read_i32().unwrap(), 15, "NEUTRAL tax");
    assert_eq!(r.read_i32().unwrap(), 0, "no siege scheduled");
    assert_eq!(r.read_u8().unwrap(), 0, "no siege running");
    assert_eq!(r.read_u8().unwrap(), 0, "CastleSide::Neutral ordinal");
}

/// A minimal clan holding `castle_id` — enough for the overlay's owner lookup.
fn owning_clan(id: i32, castle_id: i32) -> Clan {
    Clan {
        sub_pledge_skills: Default::default(),
        mercenaries: Default::default(),
        exp: 0,
        rank: 0,
        vars: Default::default(),
        id,
        name: format!("Clan{id}"),
        leader_id: id * 10,
        level: 5,
        reputation_score: 0,
        castle_id,
        members: Vec::new(),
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
    }
}

// ---------------------------------------------------------------------------
// The siege-zone fame task
// ---------------------------------------------------------------------------

/// `SiegeZone.onEnter` → `startFameTask`, `FameTask.run`, `stopFameTask`.
///
/// Everything about this is inert on the shipped dist, where
/// `CastleZoneFameAquirePoints = 0` — so the test raises the amount, which is
/// exactly the operator change the port has to keep working.
#[test]
fn a_participant_standing_in_the_siege_zone_earns_fame_until_they_leave() {
    use crate::model::siege::{Siege, SiegeClanType};
    use crate::network::server_packets::sm_ids;

    const DIST: &str = crate::data::DIST_GAME;
    const POS: (i32, i32, i32) = (-17964, 110730, -1000);
    const PLAYER: i32 = 6101;
    const CASTLE: i32 = 1;
    const CID: u32 = 1;

    let build = || {
        let (mut world, _db, _l) = combat_test_world();
        world.data.zone_data = crate::data::zone_data::ZoneData::load_from(DIST);
        world.cfg.character.castle_zone_fame_task_frequency = 300;
        world.cfg.character.castle_zone_fame_acquire_points = 125;
        // `Player.setFame` clamps to `[0, MaxPersonalFamePoints]`, and this
        // dist ships **0** — fame is disabled there, so the award below would
        // be clamped straight back. Raised here so the *task* is what this
        // test measures; the clamp itself is pinned in
        // `character_config_tests::fame_is_clamped_to_max_personal_fame_points`.
        world.cfg.character.max_personal_fame_points = 1_000_000;
        world.cfg.character.fame_for_dead_players = false;
        let rx = ingame_caster(&mut world, CID, PLAYER, POS.0, POS.1);
        world
            .objects
            .get_component_mut::<Position>(&PLAYER)
            .unwrap()
            .z = POS.2;
        world
            .objects
            .get_component_mut::<Player>(&PLAYER)
            .unwrap()
            .clan_id = 700;
        let mut siege = Siege::new(CASTLE);
        siege.in_progress = true;
        siege.add_clan(700, SiegeClanType::Attacker);
        world.sieges.insert(CASTLE, siege);
        zones::revalidate_zone(&mut world, PLAYER, true);
        (world, rx)
    };

    let fame = |w: &World| w.objects.get_component::<Player>(&PLAYER).unwrap().fame;

    // Entering the zone arms the task; it pays on the configured cadence.
    let (mut world, mut rx) = build();
    assert!(
        world.siege_fame_armed.contains(&PLAYER),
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
    // It re-arms, so a second period pays again.
    advance_world(&mut world, 3001);
    assert_eq!(fame(&world), 250, "and it keeps ticking");

    // Walking out ends it — the task notices at its next firing and stops
    // re-arming, which is this port's stand-in for `stopFameTask()`.
    let (mut world, _rx) = build();
    world
        .objects
        .get_component_mut::<Position>(&PLAYER)
        .unwrap()
        .x = 0;
    advance_world(&mut world, 3001);
    assert_eq!(fame(&world), 0, "no pay outside the zone");
    assert!(
        !world.siege_fame_armed.contains(&PLAYER),
        "and the task is not re-armed"
    );

    // A corpse in the zone is skipped while `FameForDeadPlayers` is off, but
    // the task keeps running — Java only skips the payment, not the task.
    let (mut world, _rx) = build();
    world
        .objects
        .get_component_mut::<Vitals>(&PLAYER)
        .unwrap()
        .dead = true;
    advance_world(&mut world, 3001);
    assert_eq!(fame(&world), 0, "a corpse earns nothing…");
    world
        .objects
        .get_component_mut::<Vitals>(&PLAYER)
        .unwrap()
        .dead = false;
    advance_world(&mut world, 3001);
    assert_eq!(fame(&world), 125, "…but earns again once it stands up");
}

/// `Siege.endSiege`'s announcements: "The $s1 siege has finished." and the
/// winner line with the castle's name as text, and no sound (Java plays one
/// at the start only).
#[test]
fn ending_a_siege_names_the_winner_and_plays_no_sound() {
    let (mut world, _db, _l) = schedule_world();
    let mut rx = ingame_player(&mut world, 1, 5001, 100, 200, 0);
    let mut clan = test_clan(77, 5001);
    clan.castle_id = 1;
    world.clans.insert(77, clan);
    world.sieges.get_mut(&1).unwrap().in_progress = true;
    drain(&mut rx);

    crate::game_loop::siege::end_siege(&mut world, 1);
    let out = drain(&mut rx);
    assert!(
        !out.iter()
            .any(|p| p[0] == crate::network::server_packets::opcodes::PLAY_SOUND)
    );
    let win = out
        .iter()
        .find(|p| {
            p[0] == crate::network::server_packets::opcodes::SYSTEM_MESSAGE
                && i16::from_le_bytes([p[1], p[2]])
                    == crate::network::server_packets::sm_ids::CLAN_S1_IS_VICTORIOUS_OVER_S2_S_CASTLE_SIEGE
        })
        .expect("the winner line");
    let utf16 = |s: &str| -> Vec<u8> { s.encode_utf16().flat_map(u16::to_le_bytes).collect() };
    // Two text params: the clan, then the castle's name.
    let expected = [
        vec![2u8, 0],
        utf16("Clan77"),
        vec![0, 0, 0],
        utf16("Gludio"),
        vec![0, 0],
    ]
    .concat();
    assert_eq!(win[3..], expected[..]);
}
