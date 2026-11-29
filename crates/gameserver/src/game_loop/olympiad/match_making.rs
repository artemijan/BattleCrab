//! The Olympiad window's requests: `OlympiadMatchMaking` (0x17A),
//! `OlympiadMatchMakingCancel` (0x17B) and `OlympiadUI` (0x1A3), with
//! `ExOlympiadRecord`.
//!
//! Java quirks kept:
//! - The game-rule type of a match-making and a UI request is always 1; the
//!   client's byte is not read.
//! - Match making answers with the result, `ExOlympiadInfo` state 2 and the
//!   record however the gates went, short of the first four (prison, event,
//!   the zone/instance/cursed weapon/reputation check and the last ten
//!   minutes of the window), which answer nothing more.
//! - Registration needs the 4th class at level 75 here, though
//!   `registerNoble` itself asks for none.
//! - Building the record creates a noble record for anyone who has none
//!   (`getNoblePoints`).
//! - The previous season's fields are the base class's top row in
//!   `olympiad_nobles_eom`, not the player's own: place 1, its wins, losses,
//!   points and class, and its rank among every class. Rows tied on points
//!   keep their load order.
//!
//! Differences:
//! - The season year and month are read in UTC, where Java reads the local
//!   calendar.

use commons::network::PacketReader;

use super::registration::millis_to_comp_end;
use super::{register, remaining_seconds, unregister};
use crate::game_loop::character::prison;
use crate::game_loop::combat::pvp;
use crate::game_loop::helpers::{self, send_message_to_player, send_to_player};
use crate::game_loop::space::timed_hunting;
use crate::game_loop::stats::weight;
use crate::game_loop::time::MILLIS_PER_DAY;
use crate::model::Player;
use crate::model::olympiad::CompetitionType;
use crate::network::server_packets::{self, OlympiadRecord, sm_ids};
use crate::world::World;

/// Java's fixed `_gameRuleType`.
const GAME_RULE_TYPE: i32 = 1;
/// `getMillisToCompEnd() < 600000`.
const MATCH_MAKING_CLOSE_MS: i64 = 600_000;
/// `OlympiadMatchMaking`'s level floor for rule 1.
const MATCH_MAKING_MIN_LEVEL: i32 = 75;

/// `OlympiadMatchMaking`.
pub(crate) fn handle_match_making(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if prison::is_prisoner(world, oid) {
        helpers::send_sm_bare_to_player(
            world,
            oid,
            sm_ids::YOU_CANNOT_USE_THIS_FUNCTION_IN_THE_UNDERGROUND_LABYRINTH,
        );
        return;
    }
    let Some((on_event, cursed, reputation, class_id, level)) =
        world.objects.get_component::<Player>(&oid).map(|p| {
            (
                p.registered_on_event || p.on_event,
                p.cursed_weapon_equipped_id != 0,
                p.reputation,
                p.class_id,
                p.level,
            )
        })
    else {
        return;
    };
    if on_event {
        send_message_to_player(
            world,
            oid,
            "You cannot register to Olympiad while participating in events!",
        );
        return;
    }
    if timed_hunting::in_timed_hunting_zone(world, oid)
        || helpers::instance_of(world, oid) != 0
        || cursed
        || pvp::in_pvp_zone(world, oid)
        || reputation < 0
    {
        send_message_to_player(world, oid, "You cannot register to Olympiad at the moment!");
        return;
    }
    if millis_to_comp_end(world) < MATCH_MAKING_CLOSE_MS {
        helpers::send_sm_bare_to_player(
            world,
            oid,
            sm_ids::GAME_PARTICIPATION_REQUEST_MUST_BE_FILED_NOT_EARLIER_THAN_10_MIN_AFTER_THE_GAME_ENDS,
        );
        return;
    }
    if !world
        .data
        .categories
        .contains("FOURTH_CLASS_GROUP", class_id)
        || level < MATCH_MAKING_MIN_LEVEL
    {
        helpers::send_sm_bare_to_player(world, oid, sm_ids::CHARACTER_S_LEVEL_IS_TOO_LOW);
    } else if !weight::is_inventory_under_80(world, oid) {
        helpers::send_sm_bare_to_player(
            world,
            oid,
            sm_ids::UNABLE_TO_PROCESS_THIS_REQUEST_UNTIL_YOUR_INVENTORY_S_WEIGHT_AND_SLOT_COUNT_ARE_LESS_THAN_80_PERCENT_OF_CAPACITY,
        );
    } else {
        register(world, oid, CompetitionType::NonClassed);
    }
    send_to_player(
        world,
        oid,
        server_packets::ex_olympiad_match_making_result(GAME_RULE_TYPE, 1),
    );
    send_to_player(
        world,
        oid,
        server_packets::ex_olympiad_info(2, remaining_seconds(world)),
    );
    send_record(world, oid, GAME_RULE_TYPE);
}

/// `OlympiadMatchMakingCancel`: rule 1 leaves the waiting list; any rule
/// gets the answer.
pub(crate) fn handle_match_making_cancel(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(rule) = PacketReader::new(body).read_u8() else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let rule = i32::from(rule as i8);
    if rule == GAME_RULE_TYPE {
        unregister(world, oid);
    }
    send_to_player(
        world,
        oid,
        server_packets::ex_olympiad_match_making_result(rule, 0),
    );
    let open = world.cfg.olympiad.enabled && world.olympiad.in_comp_period;
    send_to_player(
        world,
        oid,
        server_packets::ex_olympiad_info(open as u8, remaining_seconds(world)),
    );
    send_record(world, oid, rule);
}

/// `OlympiadUI`: the record.
pub(crate) fn handle_ui(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    send_record(world, oid, GAME_RULE_TYPE);
}

fn send_record(world: &mut World, oid: i32, game_rule_type: i32) {
    if let Some(record) = olympiad_record(world, oid, game_rule_type) {
        send_to_player(world, oid, server_packets::ex_olympiad_record(&record));
    }
}

/// `new ExOlympiadRecord(player, gameRuleType)`.
pub(crate) fn olympiad_record(
    world: &mut World,
    oid: i32,
    game_rule_type: i32,
) -> Option<OlympiadRecord> {
    let (base_class, name) = world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| (p.base_class_id, p.name.clone()))?;
    let registered = world.olympiad.is_registered(oid);
    let start_points = world.cfg.olympiad.start_points;
    let points = world
        .olympiad
        .noble_points_or_create(oid, base_class, &name, start_points);
    let (won, lost) = world
        .olympiad
        .nobles
        .get(&oid)
        .map_or((0, 0), |n| (n.comp_won, n.comp_lost));
    let mut record = OlympiadRecord {
        points,
        won,
        lost,
        remaining_weekly_matches: world
            .olympiad
            .remaining_weekly_matches(oid, world.cfg.olympiad.max_weekly_matches),
        in_comp_period: world.olympiad.in_comp_period,
        current_cycle: world.olympiad.current_cycle,
        registered,
        game_rule_type,
        ..Default::default()
    };
    // `ORDER BY olympiad_points DESC`, the first row; a stable sort keeps
    // ties in load order.
    let mut class_rows: Vec<_> = world
        .olympiad
        .eom_nobles
        .iter()
        .filter(|r| r.class_id == base_class)
        .collect();
    class_rows.sort_by_key(|r| std::cmp::Reverse(r.points));
    if let Some(top) = class_rows.first() {
        record.previous_place = 1;
        record.previous_wins = top.comp_won;
        record.previous_loses = top.comp_lost;
        record.previous_points = top.points;
        record.previous_class = top.class_id;
        let above = world
            .olympiad
            .eom_nobles
            .iter()
            .filter(|r| r.points > top.points)
            .count();
        record.previous_place_total = above as i32 + 1;
    }
    let (year, month, _) =
        commons::util::civil_from_days(world.now_millis().div_euclid(MILLIS_PER_DAY));
    record.season_year = year as i32;
    record.season_month = month as i32;
    Some(record)
}
