use super::POSITION_BROADCAST_TICKS;
use super::broadcast_to_party;
use super::clear_linked_request;
use super::invite::drop_party_if_unborn;
use super::loot::finish_loot_change;
use super::{member_view, party_of};
use crate::game_loop::character::player_info::broadcast_user_info;
use crate::game_loop::helpers::player_and_fields;
use crate::game_loop::helpers::player_name_or_empty;
use crate::game_loop::helpers::send_message;
use crate::game_loop::helpers::send_sm_to_player;
use crate::game_loop::helpers::send_to_player;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::components::social::PartyRef;
use data::model::components::social::RequestKind;
use data::model::party::Party;
use network::server_packets;
use network::server_packets::PartyMemberView;
use network::server_packets::SmParam;
use network::server_packets::sm_ids;

fn send_full_window(world: &World, party: &Party, member: i32) {
    let others: Vec<PartyMemberView> = party
        .members
        .iter()
        .filter(|&&m| m != member)
        .filter_map(|&m| member_view(world, m))
        .collect();
    send_to_player(
        world,
        member,
        server_packets::party_small_window_all(party.leader(), party.distribution.id(), &others),
    );
}

pub(crate) fn add_party_member(world: &mut World, party_id: u32, new_member: i32) {
    let Some(party) = world.parties.get(&party_id) else {
        return;
    };
    if party.contains(new_member) {
        return;
    }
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

    send_full_window(world, party, new_member);
    send_sm_to_player(
        world,
        new_member,
        sm_ids::YOU_HAVE_JOINED_S1_S_PARTY,
        &[SmParam::Text(leader_name)],
    );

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

    super::apply_tactical_signs(world, party_id, new_member, false);

    let open = server_packets::ex_open_mpcc();
    super::command_channel::send_if_in_cc(world, party_id, new_member, open);

    if started_broadcast {
        let seq = world.parties[&party_id].seq;
        world.scheduler.schedule(
            world.tick + POSITION_BROADCAST_TICKS / 2,
            ScheduledTask::PartyPositionBroadcast { party_id, seq },
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LeaveType {
    Left,
    Expelled,
    Disconnected,
    None,
}

const COLISEUM_REFUSAL: &str =
    "You can't dismiss party member when you are in Underground Coliseum.";

pub(crate) fn handle_request_withdrawal_party(world: &mut World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(PartyRef(party_id)) = world.objects.get_component::<PartyRef>(&player).copied() else {
        return;
    };
    if crate::game_loop::events::underground_coliseum::is_fighting(world, player) {
        send_message(world, client_id, COLISEUM_REFUSAL);
        return;
    }
    remove_party_member(world, party_id, player, LeaveType::Left);
    super::rooms::on_party_withdraw(world, player);
}

fn member_request<'w>(
    world: &'w World,
    client_id: u32,
    body: &[u8],
) -> Option<(i32, String, u32, &'w Party)> {
    let (player, name) = player_and_fields::<String>(world, client_id, body)?;
    let (party_id, party) = party_of(world, player)?;
    Some((player, name, party_id, party))
}

pub(crate) fn handle_request_oust_party_member(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, name, party_id, party)) = member_request(world, client_id, body) else {
        return;
    };
    if !party.is_leader(player) {
        return;
    }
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

pub(crate) fn handle_request_change_party_leader(world: &mut World, client_id: u32, body: &[u8]) {
    use network::server_packets::sm_ids::ONLY_THE_LEADER_OF_THE_PARTY_CAN_TRANSFER_PARTY_LEADERSHIP_TO_ANOTHER_PLAYER;
    let Some((player, name, party_id, party)) = member_request(world, client_id, body) else {
        return;
    };
    let is_leader = party.is_leader(player);
    let target = party
        .members
        .iter()
        .copied()
        .find(|&m| player_name_or_empty(world, m).eq_ignore_ascii_case(&name));
    if !is_leader {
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
        send_sm_to_player(
            world,
            player,
            sm_ids::YOU_MAY_ONLY_TRANSFER_PARTY_LEADERSHIP_TO_ANOTHER_MEMBER_OF_THE_PARTY,
            &[],
        );
        return;
    };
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
    super::command_channel::on_party_leader_changed(world, party_id, player, target);
}

pub(super) fn announce_new_leader(world: &mut World, party_id: u32) {
    let leader_name = player_name_or_empty(world, world.parties[&party_id].leader());
    let sm = server_packets::system_message_with(
        sm_ids::C1_HAS_BECOME_THE_PARTY_LEADER,
        &[SmParam::Text(leader_name)],
    );
    broadcast_to_party(world, party_id, &sm, None);

    for m in world.parties[&party_id].members.clone() {
        send_to_player(world, m, server_packets::party_small_window_delete_all());
        send_full_window(world, &world.parties[&party_id], m);
        broadcast_user_info(world, m);
    }
}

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
        // A pending loot-rule vote survives a leave; it still ends by an answer
        // or its timeout.
        party.members.retain(|&m| m != leaver);
    }
    world.objects.remove_component::<PartyRef>(&leaver);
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

    // The channel leader is deliberately left stale when the CC leader
    // disconnects but their party survives.
    let close = server_packets::ex_close_mpcc();
    super::command_channel::send_if_in_cc(world, party_id, leaver, close);

    super::apply_tactical_signs(world, party_id, leaver, true);

    if was_leader {
        announce_new_leader(world, party_id);
    }
}

pub(crate) fn disband_party(world: &mut World, party_id: u32) {
    super::command_channel::on_party_dissolving(world, party_id);
    let Some(party) = world.parties.get_mut(&party_id) else {
        return;
    };
    party.seq = party.seq.wrapping_add(1);
    let members = party.members.clone();
    let sm = server_packets::system_message_with(sm_ids::THE_PARTY_HAS_DISPERSED, &[]);
    for &m in &members {
        super::apply_tactical_signs(world, party_id, m, true);
        world.objects.remove_component::<PartyRef>(&m);
        crate::game_loop::combat::duel::on_remove_from_party(world, m);
        send_to_player(world, m, sm.clone());
        send_to_player(world, m, server_packets::party_small_window_delete_all());
    }
    world.parties.remove(&party_id);
    for &m in &members {
        broadcast_user_info(world, m);
    }
}

pub(crate) fn redraw_windows_of_others(world: &mut World, player: i32) {
    let Some((_, party)) = party_of(world, player) else {
        return;
    };
    for &m in party.members.iter().filter(|&&m| m != player) {
        send_to_player(world, m, server_packets::party_small_window_delete_all());
        send_full_window(world, party, m);
    }
}

pub(crate) fn on_player_leave_world(world: &mut World, object_id: i32) {
    if let Some(req) = clear_linked_request(world, object_id)
        && let RequestKind::PartyInvite { party_id } = req.kind
    {
        if req.answerer {
            send_to_player(world, req.other, server_packets::join_party(0));
            if let Some(party) = world.parties.get_mut(&party_id) {
                party.pending_invitation = false;
            }
        }
        drop_party_if_unborn(world, party_id);
    }
    super::clear_linked_partner_request(world, object_id);
    if let Some(PartyRef(party_id)) = world.objects.get_component::<PartyRef>(&object_id).copied() {
        remove_party_member(world, party_id, object_id, LeaveType::Disconnected);
    }
}

pub(crate) fn refresh_windows_after_class_change(world: &mut World, player: i32) {
    let Some(party_id) = super::command_channel::party_id_of(world, player) else {
        return;
    };
    let party = &world.parties[&party_id];
    for &m in party.members.iter().filter(|&&m| m != player) {
        send_to_player(world, m, server_packets::party_small_window_delete_all());
    }
    for &m in party.members.iter().filter(|&&m| m != player) {
        send_full_window(world, party, m);
    }
}
