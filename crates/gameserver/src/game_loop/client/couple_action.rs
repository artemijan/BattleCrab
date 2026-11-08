//! The couple socials (16 Exchange Bows, 17 High Five, 18 Couple Dance):
//! `SocialAction.useCoupleSocial` asks the targeted player, and
//! `AnswerCoupleAction` (0xD0:0x7A) is that player's answer.
//!
//! As Java writes it:
//! - the asker's request ([`CoupleRequest`]) is cleared only by an answer,
//!   so an ask nobody answers stays, and keeps the asker from being asked
//!   ("already participating", which checks the partner's *own* ask);
//! - an approval out of range sends the range message to both and returns
//!   before the clear, so the ask can still be approved later;
//! - the asker's clan-hall-siege check has no `return`, but nothing on the
//!   datapack ever sets `isInHideoutSiege`, so neither side's check fires
//!   and both are left out;
//! - while either side is not idle the ask waits for the asker's walk to
//!   end (`NextAction(ARRIVED, MOVE_TO)`, here [`PendingCoupleAsk`]); a
//!   partner who is busy while the asker stands still is never asked. The
//!   `isCastingNow` branch after it is unreachable: a caster's intention is
//!   `CAST`, which the first branch already took.

use crate::game_loop::helpers::{self, is_alike_dead, send_sm_bare_to_client};
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position::maybe_position;
use crate::model::Player;
use crate::model::components::social::{CoupleRequest, PendingCoupleAsk};
use crate::network::server_packets::{self, SmParam, sm_ids};
use crate::world::World;

fn name_of(world: &World, oid: i32) -> String {
    world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| p.name.clone())
        .unwrap_or_default()
}

/// `(int) calculateDistance2D`, and whether it is outside 15–125 or the
/// same player.
fn out_of_place(world: &World, a: i32, b: i32) -> bool {
    let (Some(pa), Some(pb)) = (maybe_position(world, a), maybe_position(world, b)) else {
        return true;
    };
    let (dx, dy) = ((pa.x - pb.x) as f64, (pa.y - pb.y) as f64);
    let distance = (dx * dx + dy * dy).sqrt() as i32;
    !(15..=125).contains(&distance) || a == b
}

fn is_fishing(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<crate::model::components::player::FishingSession>(&oid)
        .is_some_and(|f| f.is_fishing)
}

fn in_battle(world: &World, oid: i32) -> bool {
    crate::game_loop::client::user_commands::in_combat(world, oid)
        || crate::game_loop::combat::duel::is_in_duel(world, oid)
        || crate::game_loop::combat::has_attack_stance(world, oid)
}

fn store_or_crafting(world: &World, oid: i32) -> bool {
    helpers::is_in_store_mode(world, oid)
        || crate::game_loop::commerce::crafting::is_crafting(world, oid)
}

/// `isMounted() || isFlyingMounted() || isInBoat() || isInAirShip()`.
fn riding(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(Player::is_mounted)
        || world
            .objects
            .has_component::<crate::model::boat::InVehicle>(&oid)
}

fn player_flag(world: &World, oid: i32, f: impl Fn(&Player) -> bool) -> bool {
    world.objects.get_component::<Player>(&oid).is_some_and(f)
}

/// The asker's checks, in Java's order: the message to send (named after
/// the asker, apart from fishing's).
fn asker_refusal(world: &World, oid: i32) -> Option<(i16, bool)> {
    let named = |id| Some((id, true));
    if store_or_crafting(world, oid) {
        return named(sm_ids::C1_IS_IN_PRIVATE_STORE_MODE_OR_IN_A_BATTLE_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION);
    }
    if in_battle(world, oid) {
        return named(sm_ids::C1_IS_IN_A_BATTLE_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION);
    }
    if is_fishing(world, oid) {
        return Some((sm_ids::YOU_CANNOT_DO_THAT_WHILE_FISHING_3, false));
    }
    if player_flag(world, oid, |p| p.reputation < 0) {
        return named(sm_ids::C1_IS_IN_A_CHAOTIC_STATE_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION);
    }
    if crate::game_loop::olympiad::in_match(world, oid) {
        return named(
            sm_ids::C1_IS_PARTICIPATING_IN_THE_OLYMPIAD_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION,
        );
    }
    if crate::game_loop::combat::pvp::is_in_siege(world, oid) {
        return named(sm_ids::C1_IS_IN_A_CASTLE_SIEGE_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION);
    }
    if riding(world, oid) {
        return named(sm_ids::C1_IS_RIDING_A_SHIP_STEED_OR_STRIDER_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION);
    }
    if player_flag(world, oid, |p| p.transform_id != 0) {
        return named(
            sm_ids::C1_IS_CURRENTLY_TRANSFORMING_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION,
        );
    }
    if is_alike_dead(world, oid) {
        return named(sm_ids::C1_IS_CURRENTLY_DEAD_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION);
    }
    None
}

/// The partner's checks, in Java's order, each named after the partner.
fn partner_refusal(world: &World, oid: i32) -> Option<i16> {
    let checks: [(bool, i16); 11] = [
        (
            store_or_crafting(world, oid),
            sm_ids::C1_IS_IN_PRIVATE_STORE_MODE_OR_IN_A_BATTLE_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION,
        ),
        (
            in_battle(world, oid),
            sm_ids::C1_IS_IN_A_BATTLE_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION,
        ),
        (
            world.objects.has_component::<CoupleRequest>(&oid),
            sm_ids::C1_IS_ALREADY_PARTICIPATING_IN_A_COUPLE_ACTION_AND_CANNOT_BE_REQUESTED_FOR_ANOTHER_COUPLE_ACTION,
        ),
        (
            is_fishing(world, oid),
            sm_ids::C1_IS_FISHING_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION,
        ),
        (
            player_flag(world, oid, |p| p.reputation < 0),
            sm_ids::C1_IS_IN_A_CHAOTIC_STATE_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION,
        ),
        (
            crate::game_loop::olympiad::in_match(world, oid),
            sm_ids::C1_IS_PARTICIPATING_IN_THE_OLYMPIAD_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION,
        ),
        (
            crate::game_loop::combat::pvp::is_in_siege(world, oid),
            sm_ids::C1_IS_IN_A_CASTLE_SIEGE_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION,
        ),
        (
            riding(world, oid),
            sm_ids::C1_IS_RIDING_A_SHIP_STEED_OR_STRIDER_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION,
        ),
        (
            player_flag(world, oid, |p| p.teleporting),
            sm_ids::C1_IS_CURRENTLY_TELEPORTING_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION,
        ),
        (
            player_flag(world, oid, |p| p.transform_id != 0),
            sm_ids::C1_IS_CURRENTLY_TRANSFORMING_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION,
        ),
        (
            is_alike_dead(world, oid),
            sm_ids::C1_IS_CURRENTLY_DEAD_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION,
        ),
    ];
    checks.into_iter().find(|(hit, _)| *hit).map(|(_, id)| id)
}

/// `SocialAction.useCoupleSocial(player, id)`.
pub(in crate::game_loop) fn use_couple_social(
    world: &mut World,
    client_id: u32,
    oid: i32,
    social_id: i32,
) {
    use crate::game_loop::npc::fake_player;
    let Some(target) = crate::game_loop::combat::target::current(world, oid) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let name = helpers::maybe_object_name(world, target).unwrap_or_default();
    if fake_player::talkable_name(world, &name).is_some() {
        helpers::send_sm_to_player(
            world,
            oid,
            sm_ids::YOU_HAVE_REQUESTED_A_COUPLE_ACTION_WITH_C1,
            &[SmParam::Text(name)],
        );
        if !fake_player::is_processing_request(world, oid) {
            fake_player::block_request_and_deny(
                world,
                oid,
                crate::model::components::social::FakePlayerRequest::CoupleAction,
            );
        }
        return;
    }
    if !world.objects.has_component::<Player>(&target) {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    }
    if out_of_place(world, oid, target) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THE_REQUEST_CANNOT_BE_COMPLETED_BECAUSE_THE_TARGET_DOES_NOT_MEET_LOCATION_REQUIREMENTS,
        );
        return;
    }
    if let Some((id, named)) = asker_refusal(world, oid) {
        if named {
            let me = SmParam::PlayerName(name_of(world, oid));
            helpers::send_sm_to_player(world, oid, id, &[me]);
        } else {
            send_sm_bare_to_client(world, client_id, id);
        }
        return;
    }
    if let Some(id) = partner_refusal(world, target) {
        let partner = SmParam::PlayerName(name_of(world, target));
        helpers::send_sm_to_player(world, oid, id, &[partner]);
        return;
    }
    if crate::game_loop::abnormal::all_skills_disabled(world, oid)
        || crate::game_loop::abnormal::all_skills_disabled(world, target)
    {
        send_sm_bare_to_client(world, client_id, sm_ids::THE_COUPLE_ACTION_WAS_CANCELLED);
        return;
    }
    world.objects.add_components(
        &oid,
        CoupleRequest {
            social_id,
            partner: target,
        },
    );
    let partner = SmParam::PlayerName(name_of(world, target));
    helpers::send_sm_to_player(
        world,
        oid,
        sm_ids::YOU_HAVE_REQUESTED_A_COUPLE_ACTION_WITH_C1,
        &[partner],
    );
    let idle = |w: &World, o: i32| {
        super::actions::ai_idle(w, o)
            && !w
                .objects
                .has_component::<crate::model::components::combat::Casting>(&o)
    };
    if !idle(world, oid) || !idle(world, target) {
        world.objects.add_components(
            &oid,
            PendingCoupleAsk {
                social_id,
                partner: target,
            },
        );
        return;
    }
    helpers::send_to_player(
        world,
        target,
        server_packets::ex_ask_couple_action(oid, social_id),
    );
}

/// The deferred ask's `EVT_ARRIVED`: a player whose plain walk just ended
/// (no attack/follow/interact intent) asks its partner now.
pub(crate) fn on_player_arrived(world: &mut World, oid: i32) {
    let Some(&ask) = world.objects.get_component::<PendingCoupleAsk>(&oid) else {
        return;
    };
    if world
        .objects
        .has_component::<crate::model::components::combat::Intent>(&oid)
    {
        return;
    }
    world.objects.remove_component::<PendingCoupleAsk>(&oid);
    helpers::send_to_player(
        world,
        ask.partner,
        server_packets::ex_ask_couple_action(oid, ask.social_id),
    );
}

/// `heading` from `a` toward `b` (`LocationUtil.calculateHeadingFrom`), set
/// on `a` and broadcast as `ExRotation`.
fn face(world: &mut World, a: i32, b: i32) {
    let (Some(pa), Some(pb)) = (maybe_position(world, a), maybe_position(world, b)) else {
        return;
    };
    let heading =
        crate::model::movement::calculate_heading((pb.x - pa.x) as f64, (pb.y - pa.y) as f64);
    broadcast::broadcast_including_self(
        world,
        a,
        &crate::network::enter_world::ex_rotation(a, heading),
    );
    if let Some(p) = world
        .objects
        .get_component_mut::<crate::model::components::space::Position>(&a)
    {
        p.heading = heading;
    }
}

/// `AnswerCoupleAction`: `actionId`, `answer` (0 cancel, 1 approve, -1
/// refuse), the asker's `objectId`.
pub(crate) fn handle_answer_couple_action(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = commons::network::PacketReader::new(body);
    let (Some(action_id), Some(answer), Some(asker)) = (r.read_i32(), r.read_i32(), r.read_i32())
    else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if helpers::client_for_player(world, asker).is_none() {
        return;
    }
    let asked = world
        .objects
        .get_component::<CoupleRequest>(&asker)
        .copied();
    if asked
        != Some(CoupleRequest {
            social_id: action_id,
            partner: oid,
        })
    {
        return;
    }
    match answer {
        0 => helpers::send_sm_bare_to_player(
            world,
            asker,
            sm_ids::THE_COUPLE_ACTION_REQUEST_HAS_BEEN_DENIED,
        ),
        1 => {
            if out_of_place(world, oid, asker) {
                let id = sm_ids::THE_REQUEST_CANNOT_BE_COMPLETED_BECAUSE_THE_TARGET_DOES_NOT_MEET_LOCATION_REQUIREMENTS;
                helpers::send_sm_bare_to_player(world, oid, id);
                helpers::send_sm_bare_to_player(world, asker, id);
                return;
            }
            face(world, oid, asker);
            face(world, asker, oid);
            broadcast::broadcast_including_self(
                world,
                oid,
                &server_packets::social_action(oid, action_id),
            );
            broadcast::broadcast_including_self(
                world,
                asker,
                &server_packets::social_action(asker, action_id),
            );
        }
        -1 => {
            let me = SmParam::PlayerName(name_of(world, oid));
            helpers::send_sm_to_player(
                world,
                asker,
                sm_ids::C1_IS_SET_TO_REFUSE_COUPLE_ACTIONS_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION,
                &[me],
            );
        }
        _ => {}
    }
    world.objects.remove_component::<CoupleRequest>(&asker);
}
