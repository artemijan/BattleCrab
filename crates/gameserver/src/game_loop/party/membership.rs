//! Member management: add/remove, withdraw, oust, leader change, disband
//! and the leave-world hook.

use super::POSITION_BROADCAST_TICKS;
use super::broadcast_to_party;
use super::clear_linked_request;
use super::invite::drop_party_if_unborn;
use super::loot::finish_loot_change;
use super::member_view;
use crate::game_loop::character::player_info::broadcast_user_info;
use crate::game_loop::helpers::player_name_or_empty;
use crate::game_loop::helpers::send_message;
use crate::game_loop::helpers::send_sm_to_player;
use crate::game_loop::helpers::send_to_player;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::components::social::PartyRef;
use data::model::components::social::RequestKind;
use network::client_packets as cp;
use network::server_packets;
use network::server_packets::PartyMemberView;
use network::server_packets::SmParam;
use network::server_packets::sm_ids;
/// `Party.addPartyMember` (pets/CC/duel/tactical-sign hooks dropped).
pub(crate) fn add_party_member(world: &mut World, party_id: u32, new_member: i32) {
    let Some(party) = world.parties.get(&party_id) else {
        return;
    };
    if party.contains(new_member) {
        return;
    }
    // A pending loot-rule vote dies on member change.
    if world.parties[&party_id].loot_change.is_some() {
        finish_loot_change(world, party_id, false);
    }

    let started_broadcast = {
        let party = world.parties.get_mut(&party_id).expect("checked");
        let first_add = party.members.len() == 1;
        party.members.push(new_member);
        first_add
    };
    world
        .objects
        .add_components(&new_member, PartyRef(party_id));

    let party = &world.parties[&party_id];
    let (leader, rule, members) = (party.leader(), party.distribution, party.members.clone());
    let leader_name = player_name_or_empty(world, leader);
    let new_name = player_name_or_empty(world, new_member);

    // New member: the full window (everyone but themselves) + "you joined".
    let others: Vec<PartyMemberView> = members
        .iter()
        .filter(|&&m| m != new_member)
        .filter_map(|&m| member_view(world, m))
        .collect();
    send_to_player(
        world,
        new_member,
        server_packets::party_small_window_all(leader, rule.id(), &others),
    );
    send_sm_to_player(
        world,
        new_member,
        sm_ids::YOU_HAVE_JOINED_S1_S_PARTY,
        &[SmParam::Text(leader_name)],
    );

    // "C1 has joined the party" goes to everyone but the joiner (Java
    // `broadcastToPartyMembers(player, msg)`); existing members also get the
    // Add window entry, and everyone the new member's HP bar.
    let joined_sm = server_packets::system_message_with(
        sm_ids::C1_HAS_JOINED_THE_PARTY,
        &[SmParam::Text(new_name)],
    );
    broadcast_to_party(world, party_id, &joined_sm, Some(new_member));
    if let Some(view) = member_view(world, new_member) {
        let add = server_packets::party_small_window_add(leader, rule.id(), &view);
        let su = server_packets::status_update(
            new_member,
            true,
            0,
            &[
                (server_packets::status_update_type::MAX_HP, view.max_hp),
                (server_packets::status_update_type::CUR_HP, view.hp),
            ],
        );
        for &m in &members {
            if m != new_member {
                send_to_player(world, m, add.clone());
            }
            send_to_player(world, m, su.clone());
        }
    }
    // "update partySpelled": every member's party icons, then
    // `member.broadcastUserInfo()` (relation bits refresh), then the full icon
    // update of the member's summons.
    for &m in &members {
        crate::game_loop::skills::effects::icons::update_party_icons(world, m);
        broadcast_user_info(world, m);
        let pet = crate::game_loop::servitor::pet_of(world, m);
        for summon in pet
            .into_iter()
            .chain(crate::game_loop::servitor::servitors_of(world, m))
        {
            crate::game_loop::skills::effects::icons::update_effect_icons(world, summon);
        }
    }

    // The party's tactical signs are pushed to the arriving member's client
    // (Java `addPartyMember`'s `applyTacticalSigns(player, false)` tail) —
    // the markers are party state, so a latecomer sees the ones already set.
    super::apply_tactical_signs(world, party_id, new_member, false);

    // A member joining a channelled party gets the CC window opened (Java
    // `addPartyMember`'s `ExOpenMPCC` tail).
    let open = server_packets::ex_open_mpcc();
    super::command_channel::send_if_in_cc(world, party_id, new_member, open);

    // The 12 s position broadcast starts with the first real member add
    // (Java: `_positionBroadcastTask == null`), initial delay = period / 2.
    if started_broadcast {
        let seq = world.parties[&party_id].seq;
        world.scheduler.schedule(
            world.tick + POSITION_BROADCAST_TICKS / 2,
            ScheduledTask::PartyPositionBroadcast { party_id, seq },
        );
    }
}

// ---------------------------------------------------------------------------
// Leave / oust / disband / leader change
// ---------------------------------------------------------------------------

/// `PartyMessageType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LeaveType {
    Left,
    Expelled,
    Disconnected,
    None,
}

/// Java's refusal text for leaving or expelling during an Underground
/// Coliseum match (`getUCState() != UC_STATE_NONE`), the same string in both
/// packets.
const COLISEUM_REFUSAL: &str =
    "You can't dismiss party member when you are in Underground Coliseum.";

/// `RequestWithDrawalParty`: a party member leaves — and leaves their
/// matching room with it — unless an Underground Coliseum match holds them.
pub(crate) fn handle_request_withdrawal_party(world: &mut World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(PartyRef(party_id)) = world.objects.get_component::<PartyRef>(&player).copied() else {
        return;
    };
    // Not during a match of the Underground Coliseum.
    if crate::game_loop::events::underground_coliseum::is_fighting(world, player) {
        send_message(world, client_id, COLISEUM_REFUSAL);
        return;
    }
    remove_party_member(world, party_id, player, LeaveType::Left);
    // Java `RequestWithDrawalParty` also drops the player from their matching
    // room (G30).
    super::rooms::on_party_withdraw(world, player);
}

/// `RequestOustPartyMember`: the leader expels a member by name, unless an
/// Underground Coliseum match holds the leader.
pub(crate) fn handle_request_oust_party_member(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(name) = cp::social::read_name(body) else {
        return;
    };
    let Some(PartyRef(party_id)) = world.objects.get_component::<PartyRef>(&player).copied() else {
        return;
    };
    if !world
        .parties
        .get(&party_id)
        .is_some_and(|p| p.is_leader(player))
    {
        return;
    }
    // Not during a match of the Underground Coliseum.
    if crate::game_loop::events::underground_coliseum::is_fighting(world, player) {
        send_message(world, client_id, COLISEUM_REFUSAL);
        return;
    }
    let victim = world.parties[&party_id]
        .members
        .iter()
        .copied()
        .find(|&m| player_name_or_empty(world, m).eq_ignore_ascii_case(&name));
    if let Some(victim) = victim {
        remove_party_member(world, party_id, victim, LeaveType::Expelled);
    }
}

/// `RequestChangePartyLeader` → `Party.changePartyLeader` → `setLeader`.
pub(crate) fn handle_request_change_party_leader(world: &mut World, client_id: u32, body: &[u8]) {
    // Java `SystemMessageId.ONLY_THE_LEADER_OF_THE_PARTY_CAN_TRANSFER_PARTY_
    // LEADERSHIP_TO_ANOTHER_PLAYER` (1399); not in `sm_ids` yet.
    use network::server_packets::sm_ids::ONLY_THE_LEADER_OF_THE_PARTY_CAN_TRANSFER_PARTY_LEADERSHIP_TO_ANOTHER_PLAYER;
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(name) = cp::social::read_name(body) else {
        return;
    };
    let Some(PartyRef(party_id)) = world.objects.get_component::<PartyRef>(&player).copied() else {
        return;
    };
    let Some(party) = world.parties.get(&party_id) else {
        return;
    };
    let is_leader = party.is_leader(player);
    let target = party
        .members
        .iter()
        .copied()
        .find(|&m| player_name_or_empty(world, m).eq_ignore_ascii_case(&name));
    if !is_leader {
        // A member naming another member is told only the leader may do it;
        // any other name gets nothing.
        if target.is_some() {
            send_sm_to_player(
                world,
                player,
                ONLY_THE_LEADER_OF_THE_PARTY_CAN_TRANSFER_PARTY_LEADERSHIP_TO_ANOTHER_PLAYER,
                &[],
            );
        }
        return;
    }
    let Some(target) = target else {
        // Java answers this to the *named* player object being absent from
        // the member list.
        send_sm_to_player(
            world,
            player,
            sm_ids::YOU_MAY_ONLY_TRANSFER_PARTY_LEADERSHIP_TO_ANOTHER_MEMBER_OF_THE_PARTY,
            &[],
        );
        return;
    };
    // `Party.setLeader`: `!player.isInDuel()` — leadership cannot go to a
    // member in a duel, and Java says nothing about it.
    if crate::game_loop::combat::duel::is_in_duel(world, target) {
        return;
    }
    if target == player {
        send_sm_to_player(
            world,
            player,
            sm_ids::SLOW_DOWN_YOU_ARE_ALREADY_THE_PARTY_LEADER,
            &[],
        );
        return;
    }
    {
        let party = world.parties.get_mut(&party_id).expect("checked");
        let idx = party
            .members
            .iter()
            .position(|&m| m == target)
            .expect("checked");
        party.members.swap(0, idx);
    }
    announce_new_leader(world, party_id);
    // CC authority follows the leading party's leadership (Java
    // `Party.setLeader`'s CC tail, SM 1589).
    super::command_channel::on_party_leader_changed(world, party_id, player, target);
}

/// SM 1384 + `broadcastToPartyMembersNewLeader` (window rebuild for all).
pub(super) fn announce_new_leader(world: &mut World, party_id: u32) {
    let leader_name = player_name_or_empty(world, world.parties[&party_id].leader());
    let sm = server_packets::system_message_with(
        sm_ids::C1_HAS_BECOME_THE_PARTY_LEADER,
        &[SmParam::Text(leader_name)],
    );
    broadcast_to_party(world, party_id, &sm, None);

    let party = &world.parties[&party_id];
    let (leader, rule, members) = (party.leader(), party.distribution, party.members.clone());
    for &m in &members {
        send_to_player(world, m, server_packets::party_small_window_delete_all());
        let others: Vec<PartyMemberView> = members
            .iter()
            .filter(|&&o| o != m)
            .filter_map(|&o| member_view(world, o))
            .collect();
        send_to_player(
            world,
            m,
            server_packets::party_small_window_all(leader, rule.id(), &others),
        );
        broadcast_user_info(world, m);
    }
}

/// `Party.removePartyMember(player, type)`.
pub(crate) fn remove_party_member(
    world: &mut World,
    party_id: u32,
    leaver: i32,
    leave_type: LeaveType,
) {
    let Some(party) = world.parties.get(&party_id) else {
        return;
    };
    if !party.contains(leaver) {
        return;
    }
    let was_leader = party.is_leader(leaver);
    let two_left = party.members.len() == 2;
    let leader_quit = was_leader
        && !world.cfg.character.alt_leave_party_leader
        && leave_type != LeaveType::Disconnected
        && leave_type != LeaveType::None;
    if two_left || leader_quit {
        disband_party(world, party_id);
        return;
    }

    {
        let party = world.parties.get_mut(&party_id).expect("checked");
        // A pending loot-rule vote survives the leave: Java's
        // `removePartyMember` leaves `_changeRequestDistributionType` and its
        // timer alone while two or more members remain, so the vote still
        // ends by an answer or by the timeout's `finishLootRequest(false)` —
        // the cancel packet and SM for everyone left.
        party.members.retain(|&m| m != leaver);
    }
    world.objects.remove_component::<PartyRef>(&leaver);
    // `if (player.isInDuel()) DuelManager.onRemoveFromParty(player)`.
    crate::game_loop::combat::duel::on_remove_from_party(world, leaver);

    let leaver_name = player_name_or_empty(world, leaver);
    match leave_type {
        LeaveType::Expelled => {
            send_sm_to_player(
                world,
                leaver,
                sm_ids::YOU_HAVE_BEEN_EXPELLED_FROM_THE_PARTY,
                &[],
            );
            let sm = server_packets::system_message_with(
                sm_ids::C1_WAS_EXPELLED_FROM_THE_PARTY,
                &[SmParam::Text(leaver_name.clone())],
            );
            broadcast_to_party(world, party_id, &sm, None);
        }
        LeaveType::Left | LeaveType::Disconnected => {
            send_sm_to_player(
                world,
                leaver,
                sm_ids::YOU_HAVE_WITHDRAWN_FROM_THE_PARTY,
                &[],
            );
            let sm = server_packets::system_message_with(
                sm_ids::C1_HAS_LEFT_THE_PARTY,
                &[SmParam::Text(leaver_name.clone())],
            );
            broadcast_to_party(world, party_id, &sm, None);
        }
        LeaveType::None => {}
    }

    send_to_player(
        world,
        leaver,
        server_packets::party_small_window_delete_all(),
    );
    let delete = server_packets::party_small_window_delete(leaver, &leaver_name);
    broadcast_to_party(world, party_id, &delete, None);
    broadcast_user_info(world, leaver);

    // The leaver's CC window closes (Java `removePartyMember`'s `ExCloseMPCC`
    // tail). Java also leaves `CommandChannel._commandLeader` stale when the
    // CC leader disconnects but their party survives — kept.
    let close = server_packets::ex_close_mpcc();
    super::command_channel::send_if_in_cc(world, party_id, leaver, close);

    // `applyTacticalSigns(player, true)` — the leaver's client drops the
    // markers; the party keeps the signs themselves for whoever stays.
    super::apply_tactical_signs(world, party_id, leaver, true);

    if was_leader {
        announce_new_leader(world, party_id);
    }
}

/// `Party.disbandParty` — SM 203 to everyone, all windows cleared, party
/// gone. (Java re-enters `removePartyMember` per member with `_disbanding`
/// set; the observable packets are the dissolve SM + each member's
/// `PartySmallWindowDeleteAll`, which this sends directly.)
pub(crate) fn disband_party(world: &mut World, party_id: u32) {
    // A collapsing party takes its command channel down with it when it is
    // the CC leader's party, or just detaches otherwise (Java
    // `removePartyMember`'s size==1 branch).
    super::command_channel::on_party_dissolving(world, party_id);
    let Some(party) = world.parties.get_mut(&party_id) else {
        return;
    };
    party.seq = party.seq.wrapping_add(1); // kill outstanding tasks
    let members = party.members.clone();
    let sm = server_packets::system_message_with(sm_ids::THE_PARTY_HAS_DISPERSED, &[]);
    for &m in &members {
        // Java reaches this through `removePartyMember` per member, so every
        // one of them gets the sign wipe; done here for the same reason the
        // dissolve SM is.
        super::apply_tactical_signs(world, party_id, m, true);
        world.objects.remove_component::<PartyRef>(&m);
        // Java's per-member `removePartyMember` → `onRemoveFromParty`.
        crate::game_loop::combat::duel::on_remove_from_party(world, m);
        send_to_player(world, m, sm.clone());
        send_to_player(world, m, server_packets::party_small_window_delete_all());
    }
    world.parties.remove(&party_id);
    for &m in &members {
        broadcast_user_info(world, m);
    }
}

/// After `player` is renamed: the other members' party windows are wiped
/// and redrawn (`broadcastToPartyMembers(player, PartySmallWindowDeleteAll)`,
/// then `PartySmallWindowAll` to each of them).
pub(crate) fn redraw_windows_of_others(world: &mut World, player: i32) {
    let Some(PartyRef(party_id)) = world.objects.get_component::<PartyRef>(&player).copied() else {
        return;
    };
    let Some(party) = world.parties.get(&party_id) else {
        return;
    };
    let (leader, rule, members) = (party.leader(), party.distribution, party.members.clone());
    for &m in members.iter().filter(|&&m| m != player) {
        send_to_player(world, m, server_packets::party_small_window_delete_all());
        let others: Vec<PartyMemberView> = members
            .iter()
            .filter(|&&o| o != m)
            .filter_map(|&o| member_view(world, o))
            .collect();
        send_to_player(
            world,
            m,
            server_packets::party_small_window_all(leader, rule.id(), &others),
        );
    }
}

/// Player left the world (logout/restart/disconnect): party + request
/// cleanup. Called by `store_and_remove_player`.
pub(crate) fn on_player_leave_world(world: &mut World, object_id: i32) {
    if let Some(req) = clear_linked_request(world, object_id) {
        // A vanished inviter's embryo party dies with the invite.
        if let RequestKind::PartyInvite { party_id } = req.kind {
            // A vanished invitee can no longer answer: the inviter is told as
            // for a decline and may invite again at once.
            if req.answerer {
                send_to_player(world, req.other, server_packets::join_party(0));
                if let Some(party) = world.parties.get_mut(&party_id) {
                    party.pending_invitation = false;
                }
            }
            drop_party_if_unborn(world, party_id);
        }
    }
    super::clear_linked_partner_request(world, object_id);
    if let Some(PartyRef(party_id)) = world.objects.get_component::<PartyRef>(&object_id).copied() {
        remove_party_member(world, party_id, object_id, LeaveType::Disconnected);
    }
}

/// `ClassChange`'s party refresh: every other member drops its party window
/// and rebuilds it, so the switched member's class shows.
pub(crate) fn refresh_windows_after_class_change(world: &mut World, player: i32) {
    let Some(party_id) = super::command_channel::party_id_of(world, player) else {
        return;
    };
    let party = &world.parties[&party_id];
    let (leader, rule, members) = (party.leader(), party.distribution, party.members.clone());
    for &m in members.iter().filter(|&&m| m != player) {
        send_to_player(world, m, server_packets::party_small_window_delete_all());
    }
    for &m in members.iter().filter(|&&m| m != player) {
        let others: Vec<PartyMemberView> = members
            .iter()
            .filter(|&&o| o != m)
            .filter_map(|&o| member_view(world, o))
            .collect();
        send_to_player(
            world,
            m,
            server_packets::party_small_window_all(leader, rule.id(), &others),
        );
    }
}
