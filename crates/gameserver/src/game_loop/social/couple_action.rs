//! Couple socials (Exchange Bows, High Five, Couple Dance): `SocialAction`'s
//! `useCoupleSocial` asks the target over `ExAskCoupleAction`, and
//! `AnswerCoupleAction` plays both sides facing each other.
//!
//! Java's `isCrafting()` never holds here (a craft finishes inside its
//! packet), and its `isInHideoutSiege()` is never set by anything, so both
//! checks are left out; so is the missing `return` after the requester's
//! hideout-siege message, which therefore never runs.

use crate::game_loop::helpers::{self, send_sm_bare_to_client, send_sm_to_client, send_to_client};
use crate::model::Player;
use crate::model::components::social::{CoupleAskNext, MultiSocial};
use crate::model::components::space::Position;
use crate::model::movement::calculate_heading;
use crate::network::server_packets::{self, SmParam, sm_ids};
use crate::world::World;

/// The answer distance window, both ends excluded from success.
const MIN_DISTANCE: i32 = 15;
const MAX_DISTANCE: i32 = 125;

fn position(world: &World, oid: i32) -> Option<Position> {
    world.objects.get_component::<Position>(&oid).copied()
}

/// `(int) calculateDistance2D` outside 15..=125, or the same object.
fn bad_location(world: &World, a: i32, b: i32) -> bool {
    let (Some(pa), Some(pb)) = (position(world, a), position(world, b)) else {
        return true;
    };
    let distance = pa.distance_2d(&pb) as i32;
    !(MIN_DISTANCE..=MAX_DISTANCE).contains(&distance) || a == b
}

fn in_store_mode(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.store_type != 0)
}

fn in_battle(world: &World, oid: i32) -> bool {
    crate::game_loop::client::user_commands::in_combat(world, oid)
        || crate::game_loop::combat::duel::is_in_duel(world, oid)
        || crate::game_loop::combat::has_attack_stance(world, oid)
}

/// `isMounted() || isFlyingMounted() || isInBoat() || isInAirShip()`.
fn riding(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.is_mounted())
        || crate::game_loop::space::shuttles::in_boat_or_air_ship(world, oid)
}

fn transformed(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.transform_id != 0)
}

fn teleporting(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.teleporting)
}

/// `getAI().getIntention() == IDLE`: no order running, not moving and not
/// seated (`AI_INTENTION_REST`, which the seated flag stands in for).
fn idle(world: &World, oid: i32) -> bool {
    use crate::model::components::{combat::Intent, space::Movement};
    !world.objects.has_component::<Intent>(&oid)
        && !world.objects.has_component::<Movement>(&oid)
        && !crate::game_loop::character::sit_stand::is_resting(world, oid)
}

/// The first failing check of Java's requester list, as its message.
fn requester_refusal(world: &World, player: i32) -> Option<i16> {
    if in_store_mode(world, player) {
        return Some(sm_ids::C1_IS_IN_PRIVATE_STORE_MODE_OR_IN_A_BATTLE_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION);
    }
    if in_battle(world, player) {
        return Some(sm_ids::C1_IS_IN_A_BATTLE_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION);
    }
    if crate::game_loop::activities::fishing::is_fishing(world, player) {
        // Sent bare: no name.
        return Some(sm_ids::YOU_CANNOT_DO_THAT_WHILE_FISHING_3);
    }
    if crate::game_loop::pvp::is_pk(world, player) {
        return Some(sm_ids::C1_IS_IN_A_CHAOTIC_STATE_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION);
    }
    if crate::game_loop::olympiad::in_match(world, player) {
        return Some(
            sm_ids::C1_IS_PARTICIPATING_IN_THE_OLYMPIAD_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION,
        );
    }
    if crate::game_loop::combat::pvp::is_in_siege(world, player) {
        return Some(sm_ids::C1_IS_IN_A_CASTLE_SIEGE_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION);
    }
    if riding(world, player) {
        return Some(sm_ids::C1_IS_RIDING_A_SHIP_STEED_OR_STRIDER_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION);
    }
    if transformed(world, player) {
        return Some(
            sm_ids::C1_IS_CURRENTLY_TRANSFORMING_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION,
        );
    }
    if helpers::is_alike_dead(world, player) {
        return Some(sm_ids::C1_IS_CURRENTLY_DEAD_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION);
    }
    None
}

/// The first failing check of Java's partner list, as its message.
fn partner_refusal(world: &World, partner: i32) -> Option<i16> {
    if in_store_mode(world, partner) {
        return Some(sm_ids::C1_IS_IN_PRIVATE_STORE_MODE_OR_IN_A_BATTLE_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION);
    }
    if in_battle(world, partner) {
        return Some(sm_ids::C1_IS_IN_A_BATTLE_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION);
    }
    if world
        .objects
        .get_component::<MultiSocial>(&partner)
        .is_some_and(|m| m.action > 0)
    {
        return Some(sm_ids::C1_IS_ALREADY_PARTICIPATING_IN_A_COUPLE_ACTION_AND_CANNOT_BE_REQUESTED_FOR_ANOTHER_COUPLE_ACTION);
    }
    if crate::game_loop::activities::fishing::is_fishing(world, partner) {
        return Some(sm_ids::C1_IS_FISHING_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION);
    }
    if crate::game_loop::pvp::is_pk(world, partner) {
        return Some(sm_ids::C1_IS_IN_A_CHAOTIC_STATE_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION);
    }
    if crate::game_loop::olympiad::in_match(world, partner) {
        return Some(
            sm_ids::C1_IS_PARTICIPATING_IN_THE_OLYMPIAD_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION,
        );
    }
    if crate::game_loop::combat::pvp::is_in_siege(world, partner) {
        return Some(sm_ids::C1_IS_IN_A_CASTLE_SIEGE_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION);
    }
    if riding(world, partner) {
        return Some(sm_ids::C1_IS_RIDING_A_SHIP_STEED_OR_STRIDER_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION);
    }
    if teleporting(world, partner) {
        return Some(
            sm_ids::C1_IS_CURRENTLY_TELEPORTING_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION,
        );
    }
    if transformed(world, partner) {
        return Some(
            sm_ids::C1_IS_CURRENTLY_TRANSFORMING_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION,
        );
    }
    if helpers::is_alike_dead(world, partner) {
        return Some(sm_ids::C1_IS_CURRENTLY_DEAD_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION);
    }
    None
}

/// `SocialAction.useCoupleSocial(player, id)`.
pub(crate) fn use_couple_social(world: &mut World, client_id: u32, player: i32, action: i32) {
    let Some(target) = crate::game_loop::combat::target::current(world, player) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    // `FakePlayerData.isTalkable(target.getName())`: the request is shown
    // sent and denied ten seconds later.
    if let Some(name) = crate::game_loop::npc::fake_player::object_name(world, target)
        && crate::game_loop::npc::fake_player::talkable_name(world, &name).is_some()
    {
        use crate::game_loop::npc::fake_player;
        send_sm_to_client(
            world,
            client_id,
            sm_ids::YOU_HAVE_REQUESTED_A_COUPLE_ACTION_WITH_C1,
            &[SmParam::Text(name.clone())],
        );
        if !crate::game_loop::character::requests::is_processing_request(world, player) {
            fake_player::schedule_deny(world, player, fake_player::DenyKind::Couple, &name);
        }
        return;
    }
    if !world.objects.has_component::<Player>(&target) {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    }
    if bad_location(world, player, target) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THE_REQUEST_CANNOT_BE_COMPLETED_BECAUSE_THE_TARGET_DOES_NOT_MEET_LOCATION_REQUIREMENTS,
        );
        return;
    }
    if let Some(sm) = requester_refusal(world, player) {
        if sm == sm_ids::YOU_CANNOT_DO_THAT_WHILE_FISHING_3 {
            send_sm_bare_to_client(world, client_id, sm);
        } else {
            let name = helpers::player_name_or_empty(world, player);
            send_sm_to_client(world, client_id, sm, &[SmParam::PlayerName(name)]);
        }
        return;
    }
    if let Some(sm) = partner_refusal(world, target) {
        let name = helpers::player_name_or_empty(world, target);
        send_sm_to_client(world, client_id, sm, &[SmParam::PlayerName(name)]);
        return;
    }
    if crate::game_loop::abnormal::all_skills_disabled(world, player)
        || crate::game_loop::abnormal::all_skills_disabled(world, target)
    {
        send_sm_bare_to_client(world, client_id, sm_ids::THE_COUPLE_ACTION_WAS_CANCELLED);
        return;
    }
    world
        .objects
        .add_components(&player, MultiSocial { action, target });
    let name = helpers::player_name_or_empty(world, target);
    send_sm_to_client(
        world,
        client_id,
        sm_ids::YOU_HAVE_REQUESTED_A_COUPLE_ACTION_WITH_C1,
        &[SmParam::PlayerName(name)],
    );
    let casting = world
        .objects
        .has_component::<crate::model::components::combat::Casting>(&player);
    if !idle(world, player) || !idle(world, target) || casting {
        // Java's two `NextAction`s: arrival (any non-idle side) first, then a
        // cast finish.
        let on_cast = idle(world, player) && idle(world, target);
        // `setNextAction` replaces whatever the one slot held.
        world
            .objects
            .remove_component::<crate::model::components::social::SitOnArrival>(&player);
        world.objects.add_components(
            &player,
            CoupleAskNext {
                partner: target,
                action,
                on_cast,
            },
        );
        return;
    }
    ask(world, player, target, action);
}

fn ask(world: &World, player: i32, partner: i32, action: i32) {
    if let Some(client) = helpers::client_for_player(world, partner) {
        send_to_client(
            world,
            client,
            server_packets::ex_ask_couple_action(player, action),
        );
    }
}

/// `NextAction(ARRIVED, MOVE_TO, …)`: the requester arrived.
pub(crate) fn on_arrived(world: &World, player: i32) {
    if let Some(&next) = world.objects.get_component::<CoupleAskNext>(&player)
        && !next.on_cast
    {
        ask(world, player, next.partner, next.action);
    }
}

/// `NextAction(FINISH_CASTING, CAST, …)`: the requester's cast ended.
pub(crate) fn on_finish_casting(world: &World, player: i32) {
    if let Some(&next) = world.objects.get_component::<CoupleAskNext>(&player)
        && next.on_cast
    {
        ask(world, player, next.partner, next.action);
    }
}

/// A new order of the kind that drops the parked ask: MOVE_TO drops the
/// arrival one, CAST the cast one.
pub(crate) fn on_intention(world: &mut World, player: i32, cast: bool) {
    if world
        .objects
        .get_component::<CoupleAskNext>(&player)
        .is_some_and(|n| n.on_cast == cast)
    {
        world.objects.remove_component::<CoupleAskNext>(&player);
    }
}

/// `AnswerCoupleAction`: `player` answers `requester`'s couple social.
pub(crate) fn handle_answer_couple_action(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = commons::network::PacketReader::new(body);
    let (Some(action), Some(answer), Some(requester)) = (r.read_i32(), r.read_i32(), r.read_i32())
    else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(requester_client) = helpers::client_for_player(world, requester) else {
        return;
    };
    if !world
        .objects
        .get_component::<MultiSocial>(&requester)
        .is_some_and(|m| m.target == player && m.action == action)
    {
        return;
    }
    match answer {
        0 => send_sm_bare_to_client(
            world,
            requester_client,
            sm_ids::THE_COUPLE_ACTION_WAS_DENIED,
        ),
        1 => {
            if bad_location(world, player, requester) {
                let sm = sm_ids::THE_REQUEST_CANNOT_BE_COMPLETED_BECAUSE_THE_TARGET_DOES_NOT_MEET_LOCATION_REQUIREMENTS;
                send_sm_bare_to_client(world, client_id, sm);
                send_sm_bare_to_client(world, requester_client, sm);
                // Java returns before the reset: the request stays open.
                return;
            }
            face(world, player, requester);
            face(world, requester, player);
            crate::game_loop::net::broadcast::broadcast_including_self(
                world,
                player,
                &server_packets::social_action(player, action),
            );
            crate::game_loop::net::broadcast::broadcast_including_self(
                world,
                requester,
                &server_packets::social_action(requester, action),
            );
        }
        -1 => {
            let name = helpers::player_name_or_empty(world, player);
            send_sm_to_client(
                world,
                requester_client,
                sm_ids::C1_IS_SET_TO_REFUSE_COUPLE_ACTIONS_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION,
                &[SmParam::PlayerName(name)],
            );
        }
        _ => {}
    }
    world.objects.remove_component::<MultiSocial>(&requester);
}

/// `calculateHeadingFrom(who, other)` → `ExRotation` + `setHeading`.
fn face(world: &mut World, who: i32, other: i32) {
    let (Some(a), Some(b)) = (position(world, who), position(world, other)) else {
        return;
    };
    let heading = calculate_heading(f64::from(b.x - a.x), f64::from(b.y - a.y));
    if let Some(p) = world.objects.get_component_mut::<Position>(&who) {
        p.heading = heading;
    }
    crate::game_loop::net::broadcast::broadcast_including_self(
        world,
        who,
        &server_packets::ex_rotation(who, heading),
    );
}
