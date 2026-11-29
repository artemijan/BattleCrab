//! The Essence time-limited hunting zones: the window, entering, the minute
//! countdown, the zone's own enter gate, death and restart inside, the time
//! stones and the resets.

use super::*;
use crate::data::timed_hunting_zone_data::TimedHuntingZoneData;
use crate::game_loop::combat::death::handle_appearing;
use crate::game_loop::helpers::{player_var, set_player_var};
use crate::game_loop::space::timed_hunting;
use crate::model::components::player::{PlayerCorpse, TimedHuntingTask};
use crate::model::components::space::ZoneFlags;
use crate::network::server_packets::{opcodes, sm_ids};

const PLAYER: i32 = 4001;
/// Inside `giran_town_peace1`.
const GIRAN: (i32, i32, i32) = (78000, 148000, -3500);
/// Primeval Isle's entrance — inside `primeval_isle_thz`.
const ISLE: (i32, i32, i32) = (6025, -2274, -2990);

fn world_at((x, y, z): (i32, i32, i32)) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db, _l) = combat_test_world();
    world.data.zone_data = crate::data::zone_data::ZoneData::load_from(crate::data::DIST_GAME);
    world.data.map_region = crate::data::MapRegionData::load_from(crate::data::DIST_GAME);
    world.data.timed_hunting_zones = TimedHuntingZoneData::load_from(crate::data::DIST_GAME);
    let rx = ingame_player(&mut world, 1, PLAYER, x, y, z);
    set_level_class(&mut world, PLAYER, 80, 0);
    give_item(&mut world, PLAYER, 0x7300_0001, 57, 1_000_000);
    (world, rx)
}

fn zone_body(zone_id: i32) -> Vec<u8> {
    zone_id.to_le_bytes().to_vec()
}

fn var(world: &World, key: &str) -> Option<String> {
    player_var(world, PLAYER, key).map(str::to_string)
}

fn pos(world: &World) -> (i32, i32, i32) {
    let p = world.objects.get_component::<Position>(&PLAYER).unwrap();
    (p.x, p.y, p.z)
}

fn in_timed_zone_geometry(world: &World) -> bool {
    let (x, y, z) = pos(world);
    world.data.zone_data.in_timed_hunting_zone(x, y, z)
}

fn texts(out: &[Vec<u8>]) -> Vec<String> {
    out.iter().filter_map(|p| system_message_text(p)).collect()
}

fn i32_at(p: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(p[at..at + 4].try_into().unwrap())
}

/// Enter Primeval Isle from Giran and finish the teleport.
fn enter_isle(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>) {
    zones::revalidate_zone(world, PLAYER, true);
    timed_hunting::handle_enter(world, 1, &zone_body(1));
    handle_appearing(world, 1);
    drain(rx);
}

#[test]
fn the_list_shows_this_weeks_zones_with_their_fresh_allowance() {
    let (mut world, mut rx) = world_at(GIRAN);
    zones::revalidate_zone(&mut world, PLAYER, true);
    drain(&mut rx);
    timed_hunting::handle_list(&mut world, 1);
    let p = drain(&mut rx)
        .into_iter()
        .find(|p| is_ex(p, opcodes::EX_TIME_RESTRICT_FIELD_LIST))
        .expect("list");
    // An even week (the default) hides Pagan Temple, the odd-week swap.
    assert_eq!(i32_at(&p, 3), 14);
    // 63 bytes a row; Java's HashMap order puts Ancient Ruins (32) first and
    // Primeval Isle (1) second.
    let row = |i: usize, at: usize| i32_at(&p, 7 + i * 63 + at);
    assert_eq!(row(0, 20), 32);
    assert_eq!(row(1, 20), 1);
    assert_eq!(row(1, 32), 7200, "initial time");
    assert_eq!(row(1, 36), 7200, "an untouched zone shows its allowance");
    assert_eq!(row(1, 44), 43200, "the refill pool");
    assert_eq!(p[7 + 63 + 52], 1, "field activated outside the zone");
    // Frost Lord's Castle stays closed until its script opens it.
    let frost = (0..14).find(|&i| row(i, 20) == 18).unwrap();
    assert_eq!(p[7 + frost * 63 + 52], 0);
}

#[test]
fn entering_is_refused_outside_a_peace_zone_and_out_of_level() {
    let (mut world, mut rx) = world_at((50000, 50000, -3000));
    zones::revalidate_zone(&mut world, PLAYER, true);
    assert!(!zones::has_zone_flag(
        &world,
        PLAYER,
        crate::data::zone_data::ZoneKind::Peace
    ));
    drain(&mut rx);
    timed_hunting::handle_enter(&mut world, 1, &zone_body(1));
    assert_eq!(texts(&drain(&mut rx)), ["Can only enter to a peace zone."]);

    let (mut world, mut rx) = world_at(GIRAN);
    zones::revalidate_zone(&mut world, PLAYER, true);
    set_level_class(&mut world, PLAYER, 70, 0);
    drain(&mut rx);
    timed_hunting::handle_enter(&mut world, 1, &zone_body(1));
    assert_eq!(
        texts(&drain(&mut rx)),
        ["Your level does not correspond the zone equivalent."]
    );
    assert_eq!(var(&world, "LAST_HUNTING_ZONE_ID"), None);
}

#[test]
fn entering_charges_the_fee_starts_the_clock_and_lands_inside() {
    let (mut world, mut rx) = world_at(GIRAN);
    zones::revalidate_zone(&mut world, PLAYER, true);
    drain(&mut rx);
    timed_hunting::handle_enter(&mut world, 1, &zone_body(1));
    let out = drain(&mut rx);
    let enter = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_TIME_RESTRICT_FIELD_USER_ENTER))
        .expect("enter packet");
    assert_eq!(enter[3], 1);
    assert_eq!(i32_at(enter, 4), 1);
    assert_eq!(i32_at(enter, 12), 7200 + 59);
    assert_eq!(inventory::adena(&world, PLAYER), 990_000);
    assert_eq!(var(&world, "LAST_HUNTING_ZONE_ID").as_deref(), Some("1"));
    assert_eq!(
        var(&world, "HUNTING_ZONE_TIME_1").as_deref(),
        Some("7200000")
    );
    assert!(var(&world, "HUNTING_ZONE_ENTRY_1").is_some());

    handle_appearing(&mut world, 1);
    assert!(in_timed_zone_geometry(&world));
    assert!(
        world
            .objects
            .get_component::<ZoneFlags>(&PLAYER)
            .unwrap()
            .timed_hunting
    );
    assert_eq!(
        world
            .objects
            .get_component::<TimedHuntingTask>(&PLAYER)
            .map(|t| t.zone_id),
        Some(1)
    );
}

#[test]
fn a_spent_zone_refuses_entry_until_its_reset() {
    let (mut world, mut rx) = world_at(GIRAN);
    zones::revalidate_zone(&mut world, PLAYER, true);
    let now = commons::util::now_millis();
    set_player_var(&mut world, PLAYER, "HUNTING_ZONE_ENTRY_1", now.to_string());
    set_player_var(&mut world, PLAYER, "HUNTING_ZONE_TIME_1", "0");
    drain(&mut rx);
    timed_hunting::handle_enter(&mut world, 1, &zone_body(1));
    assert_eq!(
        texts(&drain(&mut rx)),
        ["You don't have enough time available to enter the hunting zone."]
    );
    assert_eq!(inventory::adena(&world, PLAYER), 1_000_000);
}

#[test]
fn the_countdown_warns_under_five_minutes_and_expels_at_zero() {
    let (mut world, mut rx) = world_at(GIRAN);
    enter_isle(&mut world, &mut rx);
    let seq = world
        .objects
        .get_component::<TimedHuntingTask>(&PLAYER)
        .unwrap()
        .seq;

    timed_hunting::handle_minute(&mut world, PLAYER, seq);
    assert_eq!(
        var(&world, "HUNTING_ZONE_TIME_1").as_deref(),
        Some("7140000")
    );
    assert!(!has_sm(
        &drain(&mut rx),
        sm_ids::THE_TIME_FOR_HUNTING_IN_THIS_ZONE_EXPIRES_IN_S1_MIN_PLEASE_ADD_MORE_TIME
    ));

    set_player_var(&mut world, PLAYER, "HUNTING_ZONE_TIME_1", "240000");
    timed_hunting::handle_minute(&mut world, PLAYER, seq);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THE_TIME_FOR_HUNTING_IN_THIS_ZONE_EXPIRES_IN_S1_MIN_PLEASE_ADD_MORE_TIME
    ));
    assert_eq!(
        var(&world, "HUNTING_ZONE_TIME_1").as_deref(),
        Some("180000")
    );

    // A stale beat does nothing.
    timed_hunting::handle_minute(&mut world, PLAYER, seq + 1);
    assert_eq!(
        var(&world, "HUNTING_ZONE_TIME_1").as_deref(),
        Some("180000")
    );

    set_player_var(&mut world, PLAYER, "HUNTING_ZONE_TIME_1", "0");
    timed_hunting::handle_minute(&mut world, PLAYER, seq);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THE_HUNTING_ZONE_S_USE_TIME_HAS_EXPIRED_SO_YOU_WERE_MOVED_OUTSIDE
    ));
    assert!(!world.objects.has_component::<TimedHuntingTask>(&PLAYER));
    handle_appearing(&mut world, 1);
    assert!(!in_timed_zone_geometry(&world));
    // `onTeleported`: out of the area, so the window closes.
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| is_ex(p, opcodes::EX_TIME_RESTRICT_FIELD_USER_EXIT))
    );
    assert_eq!(var(&world, "LAST_HUNTING_ZONE_ID").as_deref(), Some("0"));
}

#[test]
fn walking_in_without_time_sends_the_player_to_town() {
    let (mut world, _rx) = world_at(ISLE);
    zones::revalidate_zone(&mut world, PLAYER, true);
    handle_appearing(&mut world, 1);
    assert!(!in_timed_zone_geometry(&world));
    assert!(
        !world
            .objects
            .get_component::<ZoneFlags>(&PLAYER)
            .unwrap()
            .timed_hunting
    );
}

#[test]
fn a_death_inside_offers_only_the_restart_place_and_restarts_at_the_entrance() {
    let (mut world, mut rx) = world_at(GIRAN);
    // Restarts land with Java's random offset; this checks the destination.
    world.cfg.character.offset_on_teleport_enabled = false;
    enter_isle(&mut world, &mut rx);
    crate::game_loop::combat::death::player_do_die(&mut world, PLAYER, 0);
    assert!(crate::game_loop::combat::death::die_options(&world, PLAYER).timed_hunting);
    let out = drain(&mut rx);
    let die = out.iter().find(|p| p[0] == opcodes::DIE).expect("Die");
    assert_eq!(
        i64::from_le_bytes(die[5..13].try_into().unwrap()),
        -32388608
    );
    assert!(
        out.iter()
            .any(|p| is_ex(p, opcodes::EX_TIME_RESTRICT_FIELD_DIE_LIMIT_TIME))
    );
    assert!(world.objects.has_component::<PlayerCorpse>(&PLAYER));

    // Any type without a case of its own lands back at the entrance.
    handle_request_restart_point(&mut world, 1, &0i32.to_le_bytes());
    let p = pos(&world);
    assert_eq!((p.0, p.1), (ISLE.0, ISLE.1));
}

#[test]
fn restart_place_leaves_for_town_and_the_corpse_clock_too() {
    let (mut world, mut rx) = world_at(GIRAN);
    enter_isle(&mut world, &mut rx);
    crate::game_loop::combat::death::player_do_die(&mut world, PLAYER, 0);
    handle_request_restart_point(&mut world, 1, &25i32.to_le_bytes());
    assert!(!in_timed_zone_geometry(&world));

    let (mut world, mut rx) = world_at(GIRAN);
    enter_isle(&mut world, &mut rx);
    crate::game_loop::combat::death::player_do_die(&mut world, PLAYER, 0);
    let seq = world
        .objects
        .get_component::<PlayerCorpse>(&PLAYER)
        .unwrap()
        .0;
    crate::game_loop::death::handle_player_decay(&mut world, PLAYER, seq);
    assert!(!in_timed_zone_geometry(&world));
    assert!(!world.objects.has_component::<TimedHuntingTask>(&PLAYER));
}

#[test]
fn a_time_stone_charges_from_the_pool_within_the_cap() {
    let (mut world, mut rx) = world_at(GIRAN);
    drain(&mut rx);
    // An untouched zone charges on top of its fresh allowance.
    assert!(timed_hunting::add_time(&mut world, PLAYER, 1, 3_600_000));
    assert_eq!(
        var(&world, "HUNTING_ZONE_TIME_1").as_deref(),
        Some("10800000")
    );
    assert_eq!(
        var(&world, "HUNTING_ZONE_REMAIN_REFILL_1").as_deref(),
        Some("39600")
    );
    let charge = drain(&mut rx)
        .into_iter()
        .find(|p| is_ex(p, opcodes::EX_TIME_RESTRICT_FIELD_USER_CHARGE_RESULT))
        .expect("charge result");
    assert_eq!(
        [
            i32_at(&charge, 3),
            i32_at(&charge, 7),
            i32_at(&charge, 11),
            i32_at(&charge, 15)
        ],
        [1, 10800, 39600, 3600]
    );

    // Past the 14-hour cap.
    set_player_var(&mut world, PLAYER, "HUNTING_ZONE_TIME_1", "48000000");
    assert!(!timed_hunting::add_time(&mut world, PLAYER, 1, 3_600_000));
    // The pool compares seconds against milliseconds: a pool "above" the
    // charge refuses, and so does an empty one.
    set_player_var(&mut world, PLAYER, "HUNTING_ZONE_TIME_1", "0");
    set_player_var(
        &mut world,
        PLAYER,
        "HUNTING_ZONE_REMAIN_REFILL_1",
        "4000000",
    );
    assert!(!timed_hunting::add_time(&mut world, PLAYER, 1, 3_600_000));
    set_player_var(&mut world, PLAYER, "HUNTING_ZONE_REMAIN_REFILL_1", "0");
    assert!(!timed_hunting::add_time(&mut world, PLAYER, 1, 3_600_000));
}

#[test]
fn the_daily_reset_clears_daily_zones_and_wednesday_the_weekly_ones() {
    let (mut world, _rx) = world_at(GIRAN);
    for zone in [1, 4] {
        for prefix in [
            "HUNTING_ZONE_ENTRY_",
            "HUNTING_ZONE_TIME_",
            "HUNTING_ZONE_REMAIN_REFILL_",
        ] {
            set_player_var(&mut world, PLAYER, &format!("{prefix}{zone}"), "5");
        }
    }
    timed_hunting::reset(&mut world, false);
    assert_eq!(var(&world, "HUNTING_ZONE_TIME_1"), None);
    assert_eq!(var(&world, "HUNTING_ZONE_REMAIN_REFILL_1"), None);
    assert_eq!(var(&world, "HUNTING_ZONE_TIME_4").as_deref(), Some("5"));
    timed_hunting::reset(&mut world, true);
    assert_eq!(var(&world, "HUNTING_ZONE_ENTRY_4"), None);

    // The week swap flips once and stamps the next Wednesday.
    timed_hunting::check_week_swap(&mut world);
    assert!(!crate::game_loop::upkeep::global_vars::get_bool(
        &world,
        "IS_EVEN_WEEK",
        true
    ));
    timed_hunting::check_week_swap(&mut world);
    assert!(!crate::game_loop::upkeep::global_vars::get_bool(
        &world,
        "IS_EVEN_WEEK",
        true
    ));
    assert!(
        crate::game_loop::upkeep::global_vars::get_i64(&world, "NEXT_EVEN_WEEK_SWAP", 0)
            > commons::util::now_millis()
    );
}

#[test]
fn a_character_that_logged_out_inside_comes_back_in_town() {
    let (world, _rx) = world_at(GIRAN);
    let mut chr = dummy_char(PLAYER + 1, "Logged");
    (chr.x, chr.y, chr.z) = ISLE;
    let mut bundle = Player::from_char(&world.data, &chr);
    bundle.variables.set("LAST_HUNTING_ZONE_ID", 1);
    timed_hunting::relocate_on_select(&world, &mut bundle);
    let p = bundle.position;
    assert!(!world.data.zone_data.in_timed_hunting_zone(p.x, p.y, p.z));
    assert_eq!(bundle.variables.get_str("LAST_HUNTING_ZONE_ID"), None);
}
