use super::PARTY_INVITE_GRACE_TICKS;
use super::add_party_member;
use super::find_player_by_name;
use crate::game_loop::character::requests;
use crate::game_loop::helpers::send_action_failed;
use crate::game_loop::helpers::send_sm_to_player;
use crate::game_loop::helpers::send_to_player;
use crate::game_loop::helpers::{self, client_for_player, player_name_or_empty, send_message};
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::Player;
use data::model::components::social::PartyRef;
use data::model::components::social::PendingPartnerRequest;
use data::model::components::social::PendingRequest;
use data::model::components::social::RequestKind;
use data::model::party::LootRule;
use data::model::party::Party;
use network::client_packets as cp;
use network::server_packets;
use network::server_packets::SmParam;
use network::server_packets::sm_ids;
pub(crate) fn install_request(
    world: &mut World,
    requestor: i32,
    target: i32,
    kind: RequestKind,
    timeout_ticks: u64,
) {
    let seq = world.next_request_seq();
    let partner = !matches!(kind, RequestKind::PartyInvite { .. });
    for (oid, other, answerer) in [(requestor, target, false), (target, requestor, true)] {
        let req = PendingRequest {
            kind,
            other,
            answerer,
            seq,
        };
        if partner {
            world
                .objects
                .add_components(&oid, PendingPartnerRequest(req));
        } else {
            world.objects.add_components(&oid, req);
        }
    }
    let at = world.tick + timeout_ticks;
    world.scheduler.schedule(
        at,
        ScheduledTask::RequestTimeout {
            object_id: requestor,
            seq,
        },
    );
    world.scheduler.schedule(
        at,
        ScheduledTask::RequestTimeout {
            object_id: target,
            seq,
        },
    );
}

/// `partner` selects the clan and alliance invite slot; false is the party one.
fn slot(world: &World, object_id: i32, partner: bool) -> Option<PendingRequest> {
    if partner {
        world
            .objects
            .get_component::<PendingPartnerRequest>(&object_id)
            .map(|r| r.0)
    } else {
        world
            .objects
            .get_component::<PendingRequest>(&object_id)
            .copied()
    }
}

fn take_slot(world: &mut World, object_id: i32, partner: bool) -> Option<PendingRequest> {
    let req = slot(world, object_id, partner)?;
    if partner {
        world
            .objects
            .remove_component::<PendingPartnerRequest>(&object_id);
    } else {
        world.objects.remove_component::<PendingRequest>(&object_id);
    }
    Some(req)
}

fn clear_linked_slot(world: &mut World, object_id: i32, partner: bool) -> Option<PendingRequest> {
    let req = take_slot(world, object_id, partner)?;
    if slot(world, req.other, partner).is_some_and(|r| r.seq == req.seq) {
        take_slot(world, req.other, partner);
    }
    Some(req)
}

pub(crate) fn clear_linked_request(world: &mut World, object_id: i32) -> Option<PendingRequest> {
    clear_linked_slot(world, object_id, false)
}

pub(crate) fn clear_linked_partner_request(
    world: &mut World,
    object_id: i32,
) -> Option<PendingRequest> {
    clear_linked_slot(world, object_id, true)
}

pub(crate) fn partner_request(world: &World, object_id: i32) -> Option<PendingRequest> {
    slot(world, object_id, true)
}

pub(crate) fn handle_request_timeout(world: &mut World, object_id: i32, seq: u64) {
    let Some(partner) = [false, true]
        .into_iter()
        .find(|&partner| slot(world, object_id, partner).is_some_and(|r| r.seq == seq))
    else {
        return;
    };
    let Some(req) = take_slot(world, object_id, partner) else {
        return;
    };
    if !req.answerer && matches!(req.kind, RequestKind::PartyInvite { .. }) {
        send_to_player(world, object_id, server_packets::join_party(0));
    }
    if req.answerer
        && let RequestKind::PartyInvite { party_id } = req.kind
    {
        drop_party_if_unborn(world, party_id);
    }
}

pub(super) fn drop_party_if_unborn(world: &mut World, party_id: u32) {
    let unborn = world.parties.get(&party_id).is_some_and(|p| {
        p.members.len() == 1 && !world.objects.has_component::<PartyRef>(&p.leader())
    });
    if unborn {
        world.parties.remove(&party_id);
    }
}

pub(crate) fn handle_request_join_party(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(requestor) = world.player_oid(client_id) else {
        return;
    };
    let Some(pkt) = cp::party::RequestJoinParty::read(body) else {
        return;
    };

    if let Some(name) = crate::game_loop::npc::fake_player::talkable_name(world, &pkt.name) {
        use crate::game_loop::npc::fake_player;
        send_sm_to_player(
            world,
            requestor,
            sm_ids::C1_HAS_BEEN_INVITED_TO_THE_PARTY,
            &[SmParam::Text(name.clone())],
        );
        if requests::is_processing_request(world, requestor) {
            send_sm_to_player(world, requestor, sm_ids::WAITING_FOR_ANOTHER_REPLY, &[]);
        } else {
            fake_player::schedule_deny(world, requestor, fake_player::DenyKind::Party, &name);
        }
        return;
    }

    let Some((_, target)) = find_player_by_name(world, &pkt.name) else {
        send_sm_to_player(
            world,
            requestor,
            sm_ids::YOU_MUST_FIRST_SELECT_A_USER_TO_INVITE_TO_YOUR_PARTY,
            &[],
        );
        return;
    };
    if client_for_player(world, target).is_none() {
        send_message(world, client_id, "Player is in offline mode.");
        return;
    }
    if crate::game_loop::moderation::punishment::is_party_banned(world, requestor) {
        send_sm_to_player(
            world,
            requestor,
            sm_ids::YOU_HAVE_BEEN_REPORTED_AS_AN_ILLEGAL_PROGRAM_USER_SO_PARTICIPATING_IN_A_PARTY_IS_NOT_ALLOWED,
            &[],
        );
        send_action_failed(world, client_id);
        return;
    }
    let target_name = player_name_or_empty(world, target);
    if crate::game_loop::moderation::punishment::is_party_banned(world, target) {
        send_sm_to_player(
            world,
            requestor,
            sm_ids::C1_HAS_BEEN_REPORTED_AS_AN_ILLEGAL_PROGRAM_USER_AND_CANNOT_JOIN_A_PARTY,
            &[SmParam::Text(target_name)],
        );
        return;
    }
    let player = |oid| world.objects.get_component::<Player>(&oid);
    let on_event = |oid| player(oid).is_some_and(data::model::Player::is_registered_on_event);
    if on_event(requestor) || on_event(target) {
        let refusal = if !(world.cfg.general.allow_party_in_same_event
            && helpers::instance_of(world, requestor) == helpers::instance_of(world, target)
            && on_event(requestor)
            && on_event(target))
        {
            Some("Event paticipants cannot be invited to parties.")
        } else if player(requestor).map(|p| p.team) != player(target).map(|p| p.team) {
            Some("You cannot be invited to a party of another team.")
        } else {
            None
        };
        if let Some(text) = refusal {
            send_message(world, client_id, text);
            return;
        }
    }
    if world.objects.has_component::<PartyRef>(&target) {
        send_sm_to_player(
            world,
            requestor,
            sm_ids::C1_IS_A_MEMBER_OF_ANOTHER_PARTY_AND_CANNOT_BE_INVITED,
            &[SmParam::Text(target_name)],
        );
        return;
    }
    if crate::game_loop::social::chat::block_list::is_blocked(world, target, requestor) {
        send_sm_to_player(
            world,
            requestor,
            sm_ids::C1_HAS_PLACED_YOU_ON_HIS_HER_IGNORE_LIST,
            &[SmParam::Text(target_name)],
        );
        return;
    }
    if target == requestor {
        send_sm_to_player(
            world,
            requestor,
            sm_ids::YOU_HAVE_INVITED_THE_WRONG_TARGET,
            &[],
        );
        return;
    }
    let cursed = |oid| player(oid).is_some_and(|p| p.cursed_weapon_equipped_id != 0);
    if cursed(target) || cursed(requestor) {
        send_sm_to_player(world, requestor, sm_ids::INVALID_TARGET, &[]);
        return;
    }
    let jailed = |oid| player(oid).is_some_and(|p| p.jailed);
    if jailed(target) || jailed(requestor) {
        send_message(
            world,
            client_id,
            "You cannot invite a player while is in Jail.",
        );
        return;
    }
    if world.olympiad.is_in_mode(target) || world.olympiad.is_in_mode(requestor) {
        send_sm_to_player(
            world,
            requestor,
            sm_ids::A_USER_CURRENTLY_PARTICIPATING_IN_THE_OLYMPIAD_CANNOT_SEND_PARTY_AND_FRIEND_INVITATIONS,
            &[],
        );
        return;
    }
    if requests::is_processing_request(world, requestor) {
        send_sm_to_player(world, requestor, sm_ids::WAITING_FOR_ANOTHER_REPLY, &[]);
        return;
    }
    if requests::is_processing_request(world, target) {
        send_sm_to_player(
            world,
            requestor,
            sm_ids::C1_IS_ON_ANOTHER_TASK_PLEASE_TRY_AGAIN_LATER,
            &[SmParam::Text(player_name_or_empty(world, target))],
        );
        return;
    }
    if world
        .objects
        .get_component::<PartyRef>(&requestor)
        .and_then(|r| world.parties.get(&r.0))
        .is_some_and(|party| !party.is_leader(requestor))
    {
        send_sm_to_player(
            world,
            requestor,
            sm_ids::ONLY_THE_LEADER_CAN_GIVE_OUT_INVITATIONS,
            &[],
        );
        return;
    }

    send_sm_to_player(
        world,
        requestor,
        sm_ids::C1_HAS_BEEN_INVITED_TO_THE_PARTY,
        &[SmParam::Text(player_name_or_empty(world, target))],
    );

    let timeout_secs = world.cfg.character.party_invite_timeout_secs;
    let timeout_ticks = timeout_secs.to_u64() * 10 + PARTY_INVITE_GRACE_TICKS;
    match world.objects.get_component::<PartyRef>(&requestor).copied() {
        None => {
            // The party exists from the invite on, but the requestor links to
            // it only when the target accepts.
            let Some(rule) = LootRule::from_id(pkt.loot_rule_id) else {
                return;
            };
            if world.objects.has_component::<PendingRequest>(&target) {
                send_sm_to_player(world, requestor, sm_ids::WAITING_FOR_ANOTHER_REPLY, &[]);
                return;
            }
            let party_id = world.next_party_id;
            world.next_party_id += 1;
            let seq = world.next_request_seq();
            let mut party = Party::new(requestor, rule, seq);
            party.pending_invitation = true;
            party.pending_invite_expiry_tick = world.tick + timeout_ticks;
            world.parties.insert(party_id, party);
            install_request(
                world,
                requestor,
                target,
                RequestKind::PartyInvite { party_id },
                timeout_ticks,
            );
            send_to_player(
                world,
                target,
                server_packets::ask_join_party(
                    &player_name_or_empty(world, requestor),
                    rule.id(),
                    timeout_secs,
                ),
            );
        }
        Some(PartyRef(party_id)) => {
            let Some(party) = world.parties.get(&party_id) else {
                return;
            };
            if !party.is_leader(requestor) {
                send_sm_to_player(
                    world,
                    requestor,
                    sm_ids::ONLY_THE_LEADER_CAN_GIVE_OUT_INVITATIONS,
                    &[],
                );
            } else if party.members.len() >= world.cfg.character.alt_party_max_members {
                send_sm_to_player(world, requestor, sm_ids::THE_PARTY_IS_FULL, &[]);
            } else if party.pending_invitation && party.pending_invite_expiry_tick > world.tick {
                send_sm_to_player(world, requestor, sm_ids::WAITING_FOR_ANOTHER_REPLY, &[]);
            } else if !world.objects.has_component::<PendingRequest>(&target) {
                let rule = party.distribution;
                install_request(
                    world,
                    requestor,
                    target,
                    RequestKind::PartyInvite { party_id },
                    timeout_ticks,
                );
                if let Some(party) = world.parties.get_mut(&party_id) {
                    party.pending_invitation = true;
                    party.pending_invite_expiry_tick = world.tick + timeout_ticks;
                }
                send_to_player(
                    world,
                    target,
                    server_packets::ask_join_party(
                        &player_name_or_empty(world, requestor),
                        rule.id(),
                        timeout_secs,
                    ),
                );
            } else {
                send_sm_to_player(
                    world,
                    requestor,
                    sm_ids::C1_IS_ON_ANOTHER_TASK_PLEASE_TRY_AGAIN_LATER,
                    &[SmParam::Text(player_name_or_empty(world, target))],
                );
            }
        }
    }
}

pub(crate) fn handle_request_answer_join_party(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let response = cp::party::read_answer(body).unwrap_or(0);

    let Some(req) = world
        .objects
        .get_component::<PendingRequest>(&player)
        .copied()
    else {
        return;
    };
    let (RequestKind::PartyInvite { party_id }, true) = (req.kind, req.answerer) else {
        return;
    };
    clear_linked_request(world, player);
    let requestor = req.other;

    if !world.parties.contains_key(&party_id) {
        return;
    }
    if world
        .objects
        .get_component::<PartyRef>(&requestor)
        .is_some_and(|r| r.0 != party_id)
    {
        if let Some(party) = world.parties.get_mut(&party_id) {
            party.pending_invitation = false;
        }
        drop_party_if_unborn(world, party_id);
        return;
    }

    send_to_player(
        world,
        requestor,
        server_packets::join_party(response.clamp(-1, 1)),
    );

    if response == 1 {
        let (member_count, max) = (
            world.parties[&party_id].members.len(),
            world.cfg.character.alt_party_max_members,
        );
        if member_count >= max {
            send_sm_to_player(world, player, sm_ids::THE_PARTY_IS_FULL, &[]);
            send_sm_to_player(world, requestor, sm_ids::THE_PARTY_IS_FULL, &[]);
        } else {
            if !world.objects.has_component::<PartyRef>(&requestor) {
                world.objects.add_components(&requestor, PartyRef(party_id));
            }
            add_party_member(world, party_id, player);
            super::rooms::on_party_invite_accepted(world, requestor, player);
        }
    } else {
        if response == -1 {
            send_sm_to_player(
                world,
                requestor,
                sm_ids::C1_IS_SET_TO_REFUSE_PARTY_REQUESTS_AND_CANNOT_RECEIVE_A_PARTY_REQUEST,
                &[SmParam::PlayerName(player_name_or_empty(world, player))],
            );
        }
        if world
            .parties
            .get(&party_id)
            .is_some_and(|p| p.members.len() == 1)
        {
            send_to_player(
                world,
                requestor,
                server_packets::party_small_window_delete_all(),
            );
        }
        drop_party_if_unborn(world, party_id);
    }

    if let Some(party) = world.parties.get_mut(&party_id) {
        party.pending_invitation = false;
    }
}
