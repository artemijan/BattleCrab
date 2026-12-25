//! The waiting lists: `OlympiadManager.registerNoble` / `unRegisterNoble` and
//! their refusal messages. Who may ask at all is the Olympiad Manager's
//! business (`scripts/ai/others/oly_manager.rs`).

use crate::game_loop::helpers::send_sm_bare_to_player as send_sm;
use crate::game_loop::helpers::send_sm_to_player;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::olympiad::CompetitionType;
use data::model::olympiad::OlympiadState;
use data::model::olympiad::REG_CLOSE_BEFORE_END_MS;
use network::server_packets::SmParam;
use network::server_packets::sm_ids;

/// `isRegisteredInComp`: waiting, or drawn for a bout that is not over.
pub(crate) fn is_registered_in_comp(world: &World, object_id: i32) -> bool {
    world.olympiad.is_registered(object_id) || world.olympiad.is_in_competition(object_id)
}

/// Whether the competition period is on, with the refusal when it is not.
fn in_comp_period(world: &World, object_id: i32) -> bool {
    if !world.olympiad.in_comp_period {
        send_sm(
            world,
            object_id,
            sm_ids::THE_OLYMPIAD_GAMES_ARE_NOT_CURRENTLY_IN_PROGRESS,
        );
    }
    world.olympiad.in_comp_period
}

/// `OlympiadManager.registerNoble` — join a match waiting list. Returns whether
/// the character is now registered, sending the appropriate system message
/// either way (Java's behaviour).
pub(crate) fn register(world: &mut World, object_id: i32, kind: CompetitionType) -> bool {
    let Some(p) = world.objects.get_component::<Player>(&object_id) else {
        return false;
    };
    let (name, class_id, base_class_id) = (p.name.clone(), p.class_id, p.base_class_id);
    let on_event = p.is_registered_on_event();
    if !in_comp_period(world, object_id) {
        return false;
    }
    let ms_to_end = world.olympiad.comp_end_tick.saturating_sub(world.tick) * 100;
    if ms_to_end < REG_CLOSE_BEFORE_END_MS {
        send_sm(
            world,
            object_id,
            sm_ids::PARTICIPATION_REQUESTS_ARE_NO_LONGER_BEING_ACCEPTED,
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
            sm_ids::THE_MAXIMUM_MATCHES_YOU_CAN_PARTICIPATE_IN_1_WEEK_IS_30,
        );
        return false;
    }
    // `isRegistered` names the list it found, `isInCompetition` the bout.
    let waits_for = if world.olympiad.non_class_registers.contains(&object_id) {
        Some(CompetitionType::NonClassed)
    } else if world.olympiad.is_registered(object_id) {
        Some(CompetitionType::Classed)
    } else {
        world.olympiad.match_of(object_id).map(|m| m.kind)
    };
    if let Some(kind) = waits_for {
        let sm = match kind {
            CompetitionType::NonClassed => {
                sm_ids::C1_IS_ALREADY_REGISTERED_ON_THE_WAITING_LIST_FOR_THE_ALL_CLASS_BATTLE
            }
            CompetitionType::Classed => {
                sm_ids::C1_IS_ALREADY_REGISTERED_ON_THE_CLASS_MATCH_WAITING_LIST
            }
        };
        send_sm_to_player(world, object_id, sm, &[SmParam::PlayerName(name)]);
        return false;
    }

    let start_points = world.cfg.olympiad.start_points;
    world
        .olympiad
        .noble_points_or_create(object_id, base_class_id, &name, start_points);
    if on_event {
        send_sm_to_player(
            world,
            object_id,
            sm_ids::S1_2,
            &[SmParam::Text(
                "You can't join olympiad while participating on an event.".to_string(),
            )],
        );
        return false;
    }
    match kind {
        CompetitionType::Classed => {
            let group = OlympiadState::class_group(&world.data.categories, class_id, base_class_id);
            world
                .olympiad
                .class_registers
                .entry(group)
                .or_default()
                .insert(object_id);
            send_sm(
                world,
                object_id,
                sm_ids::YOU_HAVE_BEEN_REGISTERED_FOR_THE_OLYMPIAD_WAITING_LIST_FOR_A_CLASS_BATTLE,
            );
        }
        CompetitionType::NonClassed => {
            world.olympiad.non_class_registers.insert(object_id);
            send_sm(
                world,
                object_id,
                sm_ids::YOU_ARE_CURRENTLY_REGISTERED_FOR_A_1V1_CLASS_IRRELEVANT_MATCH,
            );
        }
    }
    true
}

/// `OlympiadManager.unRegisterNoble` — leave the waiting list.
pub(crate) fn unregister(world: &mut World, object_id: i32) -> bool {
    if !in_comp_period(world, object_id) {
        return false;
    }
    let Some(p) = world.objects.get_component::<Player>(&object_id) else {
        return false;
    };
    if !p.is_noble {
        let name = p.name.clone();
        send_sm_to_player(
            world,
            object_id,
            sm_ids::C1_DOES_NOT_MEET_THE_PARTICIPATION_REQUIREMENTS_ONLY_NOBLESSE_EXALTED_CHARACTERS_CAN_PARTICIPATE_IN_THE_OLYMPIAD,
            &[SmParam::PlayerName(name)],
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
    world.olympiad.remove_registration(object_id);
    send_sm(
        world,
        object_id,
        sm_ids::YOU_HAVE_BEEN_REMOVED_FROM_THE_OLYMPIAD_WAITING_LIST,
    );
    true
}

/// Send a system message with a single integer argument (the countdown seconds).
pub(super) fn send_sm_int(world: &World, object_id: i32, sm_id: i16, value: i32) {
    send_sm_to_player(world, object_id, sm_id, &[SmParam::Int(value)]);
}
