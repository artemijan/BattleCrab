//! Registration: `OlympiadManager.registerNoble` / `unRegisterNoble` with
//! their refusal messages, as Essence runs them.
//!
//! Java quirks kept:
//! - `registerNoble` has no class or level gate (the match-making request
//!   checks the 4th class and level 75 before it calls in); only
//!   `unRegisterNoble` checks the "Classic noble equivalent" 3rd/4th class
//!   at level 55.
//! - Registration closes 20 minutes before the window ends, with the message
//!   that speaks of "10 min after the game ends".
//! - The noble record is created before the event check, so a refused
//!   character on an event still gets one.
//! - A fighter in a running match is told they are already registered for
//!   all-class battles: every match the sweep makes is non-classed.
//!
//! SKIP(census): the `DualboxCheckMaxOlympiadParticipantsPerIP` limit, 0
//! (off) on the dist.

use crate::game_loop::helpers::send_message_to_player;
use crate::game_loop::helpers::send_sm_bare_to_player as send_sm;
use crate::game_loop::helpers::send_sm_to_player;
use crate::model::Player;
use crate::model::olympiad::CompetitionType;
use crate::model::olympiad::NobleStats;
use crate::model::olympiad::OlympiadState;
use crate::model::olympiad::REG_CLOSE_BEFORE_END_MS;
use crate::network::server_packets::SmParam;
use crate::network::server_packets::sm_ids;
use crate::world::World;

/// The player fields the registration gates and the noble record need.
struct NobleInfo {
    name: String,
    /// The active class (for the unregister category + level check).
    class_id: i32,
    /// The main class the noble competes on (Java `getBaseClass`).
    base_class_id: i32,
    level: i32,
    /// `isRegisteredOnEvent()`: registered on an event or on one.
    on_event: bool,
}

fn noble_info(world: &World, object_id: i32) -> Option<NobleInfo> {
    let p = world.objects.get_component::<Player>(&object_id)?;
    Some(NobleInfo {
        name: p.name.clone(),
        class_id: p.class_id,
        base_class_id: p.base_class_id,
        level: p.level,
        on_event: p.registered_on_event || p.on_event,
    })
}

/// `Olympiad.getMillisToCompEnd()`: the current or next window's end, from
/// now.
pub(crate) fn millis_to_comp_end(world: &World) -> i64 {
    world.olympiad.comp_end_ms - world.now_millis()
}

/// `OlympiadManager.registerNoble` — join a match waiting list. Returns whether
/// the character is now registered, sending the appropriate system message
/// either way (Java's behaviour).
pub(crate) fn register(world: &mut World, object_id: i32, kind: CompetitionType) -> bool {
    let Some(info) = noble_info(world, object_id) else {
        return false;
    };
    if !world.olympiad.in_comp_period {
        send_sm(world, object_id, sm_ids::THE_OLYMPIAD_IS_NOT_HELD_RIGHT_NOW);
        return false;
    }
    if millis_to_comp_end(world) < REG_CLOSE_BEFORE_END_MS {
        send_sm(
            world,
            object_id,
            sm_ids::GAME_PARTICIPATION_REQUEST_MUST_BE_FILED_NOT_EARLIER_THAN_10_MIN_AFTER_THE_GAME_ENDS,
        );
        return false;
    }
    if world
        .olympiad
        .remaining_weekly_matches(object_id, world.cfg.olympiad.max_weekly_matches)
        < 1
    {
        send_sm(
            world,
            object_id,
            sm_ids::THE_MAXIMUM_NUMBER_OF_MATCHES_YOU_CAN_PARTICIPATE_IN_1_WEEK_IS_25,
        );
        return false;
    }

    // `isRegistered(player, player, true)`, then `isInCompetition`.
    if world.olympiad.is_registered(object_id) {
        let sm = if world.olympiad.non_class_registers.contains(&object_id) {
            sm_ids::C1_IS_ALREADY_REGISTERED_FOR_ALL_CLASS_BATTLES
        } else {
            sm_ids::C1_IS_ALREADY_REGISTERED_ON_THE_CLASS_MATCH_WAITING_LIST
        };
        send_sm_c1(world, object_id, sm, &info.name);
        return false;
    }
    if world.olympiad.is_in_competition(object_id) {
        send_sm_c1(
            world,
            object_id,
            sm_ids::C1_IS_ALREADY_REGISTERED_FOR_ALL_CLASS_BATTLES,
            &info.name,
        );
        return false;
    }

    // First-ever registration creates the noble's record with
    // `OlympiadStartPoints`.
    let start_points = world.cfg.olympiad.start_points;
    world
        .olympiad
        .nobles
        .entry(object_id)
        .or_insert_with(|| NobleStats::fresh(info.base_class_id, info.name.clone(), start_points));

    if info.on_event {
        send_message_to_player(
            world,
            object_id,
            "You can't join olympiad while participating on an event.",
        );
        return false;
    }
    match kind {
        CompetitionType::Classed => {
            world
                .olympiad
                .class_registers
                .entry(OlympiadState::class_group(info.base_class_id))
                .or_default()
                .insert(object_id);
            send_sm(
                world,
                object_id,
                sm_ids::YOU_VE_BEEN_REGISTERED_FOR_THE_OLYMPIAD_CLASS_MATCHES,
            );
        }
        CompetitionType::NonClassed => {
            world.olympiad.non_class_registers.insert(object_id);
            send_sm(
                world,
                object_id,
                sm_ids::YOU_HAVE_REGISTERED_IN_THE_WORLD_OLYMPIAD,
            );
        }
    }
    true
}

/// `OlympiadManager.unRegisterNoble` — leave the waiting list.
pub(crate) fn unregister(world: &mut World, object_id: i32) -> bool {
    let Some(info) = noble_info(world, object_id) else {
        return false;
    };
    if !world.olympiad.in_comp_period {
        send_sm(world, object_id, sm_ids::THE_OLYMPIAD_IS_NOT_HELD_RIGHT_NOW);
        return false;
    }
    // The "Classic noble equivalent" check: 3rd or 4th class, level 55.
    let cats = &world.data.categories;
    let class_ok = cats.contains("THIRD_CLASS_GROUP", info.class_id)
        || cats.contains("FOURTH_CLASS_GROUP", info.class_id);
    if !class_ok || info.level < 55 {
        send_sm_to_player(
            world,
            object_id,
            sm_ids::C1_DOES_NOT_MEET_THE_REQUIREMENTS_ONLY_CHARACTERS_WITH_THE_2ND_CLASS_CHANGE_COMPLETED_CAN_TAKE_PART_IN_THE_OLYMPIAD,
            &[SmParam::Text(info.name)],
        );
        return false;
    }
    if !world.olympiad.is_registered(object_id) {
        send_sm(
            world,
            object_id,
            sm_ids::YOU_ARE_NOT_CURRENTLY_REGISTERED_FOR_THE_OLYMPIAD,
        );
        return false;
    }
    if world.olympiad.is_in_competition(object_id) {
        return false;
    }
    if world.olympiad.remove_registration(object_id).is_some() {
        send_sm(
            world,
            object_id,
            sm_ids::YOU_HAVE_BEEN_REMOVED_FROM_THE_OLYMPIAD_WAITING_LIST,
        );
        return true;
    }
    false
}

/// Send a system message with a single integer argument (the countdown seconds).
pub(super) fn send_sm_int(world: &World, object_id: i32, sm_id: i16, value: i32) {
    send_sm_to_player(world, object_id, sm_id, &[SmParam::Int(value)]);
}

pub(super) fn send_sm_c1(world: &World, object_id: i32, sm_id: i16, name: &str) {
    send_sm_to_player(
        world,
        object_id,
        sm_id,
        &[SmParam::PlayerName(name.to_string())],
    );
}
