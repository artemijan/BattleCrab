//! Pending invite requests and the join/answer packet pair.

// ---------------------------------------------------------------------------
// Pending requests (Java `PartyRequest` / `_activeRequester`)
// ---------------------------------------------------------------------------

use super::PARTY_REQUEST_TIMEOUT_TICKS;
use super::REQUEST_TIMEOUT_TICKS;
use super::add_party_member;
use super::find_player_by_name;
use crate::game_loop::helpers::player_name_or_empty;
use crate::game_loop::helpers::send_action_failed;
use crate::game_loop::helpers::send_sm_to_player;
use crate::game_loop::helpers::send_to_player;
use crate::model::Player;
use crate::model::components::social::PartyRef;
use crate::model::components::social::PendingRequest;
use crate::model::components::social::RequestKind;
/// Install a linked request on both sides + its timeout tasks.
use crate::model::party::LootRule;
use crate::network::client_packets as cp;
use crate::network::server_packets;
use crate::network::server_packets::SmParam;
use crate::network::server_packets::sm_ids;
use crate::scheduler::ScheduledTask;
use crate::world::World;
pub(crate) fn install_request(
    world: &mut World,
    requestor: i32,
    target: i32,
    kind: RequestKind,
    timeout_ticks: u64,
) {
    let seq = world.next_request_seq();
    world.objects.add_components(
        &requestor,
        PendingRequest {
            kind,
            other: target,
            answerer: false,
            seq,
        },
    );
    world.objects.add_components(
        &target,
        PendingRequest {
            kind,
            other: requestor,
            answerer: true,
            seq,
        },
    );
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

/// Java `Player.getActiveRequester()`: whoever asked this player something
/// still unanswered — a pending request on the answering side, or a trade
/// request.
pub(crate) fn active_requester(world: &World, object_id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<PendingRequest>(&object_id)
        .filter(|r| r.answerer)
        .map(|r| r.other)
        .or_else(|| {
            world
                .objects
                .get_component::<crate::model::components::commerce::PendingTrade>(&object_id)
                .map(|t| t.from)
        })
}

/// `setActiveRequester(null)` on the answerer, then the requestor's
/// `onTransactionResponse()`: the linked request goes from both sides and a
/// pending trade request from the answerer.
pub(crate) fn drop_active_request(world: &mut World, object_id: i32) {
    if world
        .objects
        .get_component::<PendingRequest>(&object_id)
        .is_some_and(|r| r.answerer)
    {
        clear_linked_request(world, object_id);
    }
    world
        .objects
        .remove_component::<crate::model::components::commerce::PendingTrade>(&object_id);
}

/// Drop one side's request slot; returns the removed request.
pub(super) fn take_request(world: &mut World, object_id: i32) -> Option<PendingRequest> {
    let req = world
        .objects
        .get_component::<PendingRequest>(&object_id)
        .copied()?;
    world.objects.remove_component::<PendingRequest>(&object_id);
    Some(req)
}

/// Clear a request from both sides (answer received / a side left the world).
pub(crate) fn clear_linked_request(world: &mut World, object_id: i32) -> Option<PendingRequest> {
    let req = take_request(world, object_id)?;
    if world
        .objects
        .get_component::<PendingRequest>(&req.other)
        .is_some_and(|r| r.seq == req.seq)
    {
        world.objects.remove_component::<PendingRequest>(&req.other);
    }
    Some(req)
}

/// `ScheduledTask::RequestTimeout` — the invite went unanswered.
pub(crate) fn handle_request_timeout(world: &mut World, object_id: i32, seq: u64) {
    let stale = !world
        .objects
        .get_component::<PendingRequest>(&object_id)
        .is_some_and(|r| r.seq == seq);
    if stale {
        return;
    }
    let Some(req) = take_request(world, object_id) else {
        return;
    };
    // `getActiveRequester()` forgets an expired trade request.
    if req.answerer && req.kind == RequestKind::Trade {
        world
            .objects
            .remove_component::<crate::model::components::commerce::PendingTrade>(&object_id);
    }
    // An answered-side timeout for a never-attached fresh party drops it
    // (Java leaks the object to GC; our map needs the explicit remove).
    if req.answerer
        && let RequestKind::PartyInvite { party_id } = req.kind
    {
        drop_party_if_unborn(world, party_id);
    }
}

/// Remove a party that only ever existed inside a pending invite (single
/// member who never got `PartyRef` attached).
pub(super) fn drop_party_if_unborn(world: &mut World, party_id: u32) {
    let unborn = world.parties.get(&party_id).is_some_and(|p| {
        p.members.len() == 1 && !world.objects.has_component::<PartyRef>(&p.leader())
    });
    if unborn {
        world.parties.remove(&party_id);
    }
}

/// A declined invite's one-member party: Java's
/// `removePartyMember(requestor, NONE)`. The leader quitting disbands it
/// (SM 203, the window cleared, both counts taken down, the leader's never
/// having been counted); with `AltLeavePartyLeader` on it is a plain removal,
/// which takes the member count down and leaves the party itself to the
/// garbage collector, still counted.
fn decline_unborn(world: &mut World, party_id: u32, requestor: i32) {
    if world
        .parties
        .get(&party_id)
        .is_none_or(|p| p.members.len() != 1 || !p.contains(requestor))
    {
        return;
    }
    if !world.cfg.character.alt_leave_party_leader {
        super::membership::disband_party(world, party_id);
        return;
    }
    world.party_member_count -= 1;
    send_to_player(
        world,
        requestor,
        server_packets::party_small_window_delete_all(),
    );
    super::apply_tactical_signs(world, party_id, requestor, true);
    world.parties.remove(&party_id);
}

// ---------------------------------------------------------------------------
// Invite (`RequestJoinParty` → `AskJoinParty`)
// ---------------------------------------------------------------------------

/// `RequestJoinParty`'s guards between finding the target and "C1 has been
/// invited", in Java's order; `true` when one refused (its message sent).
///
/// The olympiad test is Java's mode/game/side mismatch: two players of one
/// match are always on opposite sides, so any participant refuses.
fn refuse_invite(world: &mut World, client_id: u32, requestor: i32, target: i32) -> bool {
    use crate::game_loop::helpers::send_message;
    let player = |oid: i32| world.objects.get_component::<crate::model::Player>(&oid);
    let target_name = player_name_or_empty(world, target);
    if player(target).is_some_and(|p| p.offline_play.is_some()) {
        send_message(world, client_id, "Player is in offline mode.");
        return true;
    }
    if crate::game_loop::moderation::punishment::is_party_banned(world, requestor) {
        send_sm_to_player(
            world,
            requestor,
            sm_ids::YOU_HAVE_BEEN_REPORTED_AS_AN_ILLEGAL_PROGRAM_USER_SO_PARTICIPATING_IN_A_PARTY_IS_NOT_ALLOWED,
            &[],
        );
        send_action_failed(world, client_id);
        return true;
    }
    if crate::game_loop::moderation::punishment::is_party_banned(world, target) {
        send_sm_to_player(
            world,
            requestor,
            sm_ids::C1_HAS_BEEN_REPORTED_AS_AN_ILLEGAL_PROGRAM_USER_AND_CANNOT_JOIN_A_PARTY,
            &[SmParam::Text(target_name)],
        );
        return true;
    }
    let event = |oid: i32| player(oid).map_or((false, 0), |p| (p.registered_on_event, p.team));
    let ((req_event, req_team), (tgt_event, tgt_team)) = (event(requestor), event(target));
    if req_event || tgt_event {
        let text = if !world.cfg.general.allow_party_in_same_event
            || !(crate::game_loop::helpers::instance_of(world, requestor)
                == crate::game_loop::helpers::instance_of(world, target)
                && req_event
                && tgt_event)
        {
            Some("Event paticipants cannot be invited to parties.")
        } else if req_team != tgt_team {
            Some("You cannot be invited to a party of another team.")
        } else {
            None
        };
        if let Some(text) = text {
            send_message(world, client_id, text);
            return true;
        }
    }
    if world.objects.has_component::<PartyRef>(&target) {
        send_sm_to_player(
            world,
            requestor,
            sm_ids::C1_IS_A_MEMBER_OF_ANOTHER_PARTY_AND_CANNOT_BE_INVITED,
            &[SmParam::Text(target_name)],
        );
        return true;
    }
    if crate::game_loop::social::chat::block_list::is_blocked(world, target, requestor) {
        send_sm_to_player(
            world,
            requestor,
            sm_ids::C1_HAS_PLACED_YOU_ON_HIS_HER_IGNORE_LIST,
            &[SmParam::Text(target_name)],
        );
        return true;
    }
    if target == requestor {
        send_sm_to_player(world, requestor, sm_ids::THE_TARGET_CANNOT_BE_INVITED, &[]);
        return true;
    }
    if crate::game_loop::character::client_settings::refuses_party_invite(world, target, requestor)
    {
        send_sm_to_player(
            world,
            requestor,
            sm_ids::C1_IS_SET_TO_REFUSE_PARTY_REQUESTS_AND_CANNOT_RECEIVE_A_PARTY_REQUEST,
            &[SmParam::PlayerName(target_name)],
        );
        send_sm_to_player(
            world,
            target,
            sm_ids::PARTY_INVITATION_IS_SET_UP_TO_BE_REJECTED_AT_PREFERENCES_THE_PARTY_INVITATION_OF_C1_IS_AUTOMATICALLY_REJECTED,
            &[SmParam::PlayerName(player_name_or_empty(world, requestor))],
        );
        return true;
    }
    if crate::game_loop::items::cursed_weapon::is_cursed(world, target)
        || crate::game_loop::items::cursed_weapon::is_cursed(world, requestor)
    {
        send_sm_to_player(world, requestor, sm_ids::INVALID_TARGET, &[]);
        return true;
    }
    if player(target).is_some_and(|p| p.jailed) || player(requestor).is_some_and(|p| p.jailed) {
        send_message(
            world,
            client_id,
            "You cannot invite a player while is in Jail.",
        );
        return true;
    }
    if crate::game_loop::olympiad::in_match(world, target)
        || crate::game_loop::olympiad::in_match(world, requestor)
    {
        send_sm_to_player(
            world,
            requestor,
            sm_ids::A_USER_CURRENTLY_PARTICIPATING_IN_THE_OLYMPIAD_CANNOT_SEND_PARTY_AND_FRIEND_INVITATIONS,
            &[],
        );
        return true;
    }
    if world.objects.has_component::<PendingRequest>(&requestor) {
        send_sm_to_player(world, requestor, sm_ids::WAITING_FOR_ANOTHER_REPLY, &[]);
        return true;
    }
    if world.objects.has_component::<PendingRequest>(&target) {
        send_sm_to_player(
            world,
            requestor,
            sm_ids::C1_IS_ON_ANOTHER_TASK_PLEASE_TRY_AGAIN_LATER,
            &[SmParam::Text(player_name_or_empty(world, target))],
        );
        return true;
    }
    if world
        .objects
        .get_component::<PartyRef>(&requestor)
        .and_then(|r| world.parties.get(&r.0))
        .is_some_and(|p| !p.is_leader(requestor))
    {
        send_sm_to_player(
            world,
            requestor,
            sm_ids::ONLY_THE_LEADER_CAN_GIVE_OUT_INVITATIONS,
            &[],
        );
        return true;
    }
    false
}

pub(crate) fn handle_request_join_party(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(requestor) = world.player_oid(client_id) else {
        return;
    };
    let Some(pkt) = cp::party::RequestJoinParty::read(body) else {
        return;
    };
    crate::game_loop::character::client_settings::set_party_contribution_type(
        world,
        requestor,
        pkt.loot_rule_id,
    );

    // A talkable fake player is "invited", and declines 10 s later.
    if let Some(name) = crate::game_loop::npc::fake_player::talkable_name(world, &pkt.name) {
        use crate::game_loop::npc::fake_player;
        send_sm_to_player(
            world,
            requestor,
            sm_ids::C1_HAS_BEEN_INVITED_TO_THE_PARTY,
            &[SmParam::Text(name)],
        );
        if fake_player::is_processing_request(world, requestor) {
            send_sm_to_player(world, requestor, sm_ids::WAITING_FOR_ANOTHER_REPLY, &[]);
        } else {
            fake_player::block_request_and_deny(
                world,
                requestor,
                crate::model::components::social::FakePlayerRequest::Party,
            );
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
    if refuse_invite(world, client_id, requestor, target) {
        return;
    }

    // Java sends "C1 has been invited" before the create/add branches — a
    // later guard failing still leaves this on the requestor's screen.
    send_sm_to_player(
        world,
        requestor,
        sm_ids::C1_HAS_BEEN_INVITED_TO_THE_PARTY,
        &[SmParam::Text(player_name_or_empty(world, target))],
    );

    match world.objects.get_component::<PartyRef>(&requestor).copied() {
        None => {
            // `createNewParty`: the Party exists from the invite on, but the
            // requestor only links to it (`setParty`) when the target accepts.
            let Some(rule) = LootRule::from_id(pkt.loot_rule_id) else {
                return;
            };
            let party_id = super::create_party(world, requestor, rule);
            if let Some(party) = world.parties.get_mut(&party_id) {
                party.pending_invitation = true;
                party.pending_invite_expiry_tick = world.tick + REQUEST_TIMEOUT_TICKS;
            }
            install_request(
                world,
                requestor,
                target,
                RequestKind::PartyInvite { party_id },
                PARTY_REQUEST_TIMEOUT_TICKS,
            );
            send_to_player(
                world,
                target,
                server_packets::ask_join_party(&player_name_or_empty(world, requestor), rule.id()),
            );
        }
        Some(PartyRef(party_id)) => {
            // `addTargetToParty`.
            let Some(party) = world.parties.get(&party_id) else {
                return;
            };
            // The leader and busy-target checks already ran in
            // `refuse_invite`, so `addTargetToParty`'s own repeats are dead.
            if party.members.len() >= world.cfg.character.alt_party_max_members {
                send_sm_to_player(world, requestor, sm_ids::THE_PARTY_IS_FULL, &[]);
            } else if party.pending_invitation && party.pending_invite_expiry_tick > world.tick {
                send_sm_to_player(world, requestor, sm_ids::WAITING_FOR_ANOTHER_REPLY, &[]);
            } else {
                let rule = party.distribution;
                install_request(
                    world,
                    requestor,
                    target,
                    RequestKind::PartyInvite { party_id },
                    PARTY_REQUEST_TIMEOUT_TICKS,
                );
                if let Some(party) = world.parties.get_mut(&party_id) {
                    party.pending_invitation = true;
                    party.pending_invite_expiry_tick = world.tick + REQUEST_TIMEOUT_TICKS;
                }
                send_to_player(
                    world,
                    target,
                    server_packets::ask_join_party(
                        &player_name_or_empty(world, requestor),
                        rule.id(),
                    ),
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Answer (`RequestAnswerJoinParty` → `JoinParty` + `addPartyMember`)
// ---------------------------------------------------------------------------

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
    // Java: a requestor who meanwhile joined a *different* party voids the
    // request.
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
        server_packets::join_party(
            response.clamp(-1, 1),
            crate::game_loop::character::client_settings::client_settings(world, requestor)
                .party_contribution_type,
        ),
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
            // First accept binds the leader (`requestor.setParty(party)`).
            if !world.objects.has_component::<PartyRef>(&requestor) {
                world.objects.add_components(&requestor, PartyRef(party_id));
            }
            add_party_member(world, party_id, player);
            // Java `RequestAnswerJoinParty`: if the inviter runs a matching
            // room, the new party member joins that room too (G30).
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
        // `if (party.getMemberCount() == 1) party.removePartyMember(requestor,
        // NONE)`: with `AltLeavePartyLeader` off that disbands it.
        decline_unborn(world, party_id, requestor);
    }

    if let Some(party) = world.parties.get_mut(&party_id) {
        party.pending_invitation = false;
    }
}

/// `RequestNewInvitePartyInquiry` (0xD0:0x221): a "looking for a party" (type
/// 0) or "looking for a channel" (type 1) line on a chat channel.
///
/// As Java writes it: the read maps only 0, 1, 3, 4 and 8 to a channel, and
/// party (3) then fails the channel test, so only general, shout, clan and
/// trade go out; its alliance branch can never be reached. The ten-second
/// gate is the mail flood protector's. An unranked player (rank 0) passes
/// `rank <= 30` and is sent as grade 2.
pub(crate) fn handle_new_invite_party_inquiry(world: &mut World, client_id: u32, body: &[u8]) {
    use crate::game_loop::helpers;
    let mut r = commons::network::PacketReader::new(body);
    let (Some(req_type), Some(say_type)) = (r.read_u8(), r.read_u8()) else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if crate::game_loop::moderation::punishment::is_chat_banned(world, player) {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_ARE_NOT_ALLOWED_TO_CHAT_WITH_A_CONTACT_WHILE_A_CHATTING_BLOCK_IS_IMPOSED,
        );
        return;
    }
    if !crate::game_loop::client::flood::gate(
        world,
        client_id,
        crate::config::flood_protector::FloodAction::SendMail,
    ) {
        return;
    }
    if world.cfg.general.jail_disable_chat
        && world
            .objects
            .get_component::<Player>(&player)
            .is_some_and(|p| p.jailed && !p.is_gm(&world.data))
    {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::CHATTING_IS_CURRENTLY_PROHIBITED);
        return;
    }
    if crate::game_loop::olympiad::in_match(world, player) {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_CHAT_WHILE_PARTICIPATING_IN_THE_OLYMPIAD,
        );
        return;
    }
    // GENERAL, SHOUT, CLAN, TRADE.
    if !matches!(say_type, 0 | 1 | 4 | 8) {
        return;
    }
    let party = world
        .objects
        .get_component::<PartyRef>(&player)
        .map(|r| r.0);
    match req_type {
        0 if party.is_some() => return,
        1 if party.is_none_or(|id| {
            !world.parties.get(&id).is_some_and(|p| p.is_leader(player))
                || super::command_channel::cc_id_of_party(world, id).is_some()
        }) =>
        {
            return;
        }
        _ => {}
    }
    let observing = crate::game_loop::space::observation::is_observing(world, player)
        || crate::game_loop::olympiad::is_observing(world, player);
    if say_type != 4 && observing {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_CHAT_WHILE_IN_THE_SPECTATOR_MODE,
        );
        return;
    }
    let clan_id = world
        .objects
        .get_component::<Player>(&player)
        .map_or(0, |p| p.clan_id);
    if say_type == 4 && !world.clans.contains_key(&clan_id) {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::YOU_ARE_NOT_IN_A_CLAN);
        return;
    }
    let rank = world.char_ranking.global_rank(player);
    let name = player_name_or_empty(world, player);
    let busy = crate::game_loop::space::timed_hunting::in_timed_hunting_zone(world, player)
        || crate::game_loop::combat::pvp::is_in_siege(world, player)
        || world
            .objects
            .get_component::<Player>(&player)
            .is_some_and(|p| p.registered_on_event);
    let packet = server_packets::ex_request_new_invite_party_inquiry(
        &server_packets::InvitePartyInquiryView {
            name: &name,
            req_type,
            say_type,
            rank_grade: match rank {
                1 => 1,
                ..=30 => 2,
                31..=100 => 3,
                _ => 0,
            },
            castle_id: world.clans.get(&clan_id).map_or(0, |c| c.castle_id),
            busy,
            object_id: player,
        },
    );
    match say_type {
        1 | 8 => world.broadcast_to_all_online(&packet),
        0 => {
            send_to_player(world, player, packet.clone());
            for oid in helpers::visible_players_in_range(
                world,
                player,
                world.cfg.character.alt_party_range,
            ) {
                send_to_player(world, oid, packet.clone());
            }
        }
        _ => crate::game_loop::clans::broadcast_to_clan(world, clan_id, &packet),
    }
}
