use crate::game_loop::helpers::{object_name, send_action_failed, send_to_player};
use crate::game_loop::npc::is_creature;
use crate::game_loop::world::World;
use data::model::components::social::PartyRef;
use network::server_packets::{self, SmParam, sm_ids};

use super::broadcast_to_party;

/// Indexed by sign id (0 unused); the values are `SysString` ids.
const TACTICAL_SYS_STRINGS: [i32; 5] = [0, 2664, 2665, 2666, 2667];

pub(crate) fn handle_tactical_sign_use(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    sign_id: i32,
) {
    let party_id = world
        .objects
        .get_component::<PartyRef>(&object_id)
        .map(|&PartyRef(id)| id);
    let target = crate::game_loop::combat::target::current(world, object_id);
    let (Some(party_id), Some(target)) = (party_id, target) else {
        send_action_failed(world, client_id);
        return;
    };
    if !is_creature(world, target) {
        send_action_failed(world, client_id);
        return;
    }
    add_tactical_sign(world, party_id, object_id, sign_id, target);
}

pub(crate) fn handle_tactical_sign_target(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    sign_id: i32,
) {
    let Some(&PartyRef(party_id)) = world.objects.get_component::<PartyRef>(&object_id) else {
        send_action_failed(world, client_id);
        return;
    };
    set_target_based_on_tactical_sign_id(world, client_id, object_id, party_id, sign_id);
}

fn add_tactical_sign(world: &mut World, party_id: u32, actor: i32, sign_id: i32, target: i32) {
    let Some(party) = world.parties.get(&party_id) else {
        return;
    };
    let current = party.tactical_signs.get(&sign_id).copied();
    match current {
        None => {
            // No clear packet for the stripped sign: the new sign's packet
            // overwrites the marker on the client.
            let party = world.parties.get_mut(&party_id).expect("checked");
            party.tactical_signs.retain(|_, &mut t| t != target);
            party.tactical_signs.insert(sign_id, target);

            let sm = used_message(world, actor, target, sign_id);
            let sign = server_packets::ex_tactical_sign(target, sign_id);
            broadcast_to_party(world, party_id, &sign, None);
            broadcast_to_party(world, party_id, &sm, None);
        }
        Some(previous) if previous == target => {
            world
                .parties
                .get_mut(&party_id)
                .expect("checked")
                .tactical_signs
                .remove(&sign_id);
            let clear = server_packets::ex_tactical_sign(target, 0);
            broadcast_to_party(world, party_id, &clear, None);
        }
        Some(previous) => {
            // Moving a sign does not strip the new target's other sign, so a
            // creature can wear two.
            world
                .parties
                .get_mut(&party_id)
                .expect("checked")
                .tactical_signs
                .insert(sign_id, target);

            let sm = used_message(world, actor, target, sign_id);
            let clear = server_packets::ex_tactical_sign(previous, 0);
            let sign = server_packets::ex_tactical_sign(target, sign_id);
            broadcast_to_party(world, party_id, &clear, None);
            broadcast_to_party(world, party_id, &sign, None);
            broadcast_to_party(world, party_id, &sm, None);
        }
    }
}

fn used_message(world: &World, actor: i32, target: i32, sign_id: i32) -> Vec<u8> {
    let sys_string = usize::try_from(sign_id)
        .ok()
        .and_then(|id| TACTICAL_SYS_STRINGS.get(id))
        .copied()
        .unwrap_or(0);
    server_packets::system_message_with(
        sm_ids::C1_USED_S3_ON_C2,
        &[
            SmParam::PlayerName(object_name(world, actor)),
            SmParam::Text(object_name(world, target)),
            SmParam::SysString(sys_string),
        ],
    )
}

fn set_target_based_on_tactical_sign_id(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    party_id: u32,
    sign_id: i32,
) {
    let Some(target) = world
        .parties
        .get(&party_id)
        .and_then(|p| p.tactical_signs.get(&sign_id).copied())
    else {
        return;
    };
    let invisible = world
        .objects
        .get_component::<data::model::components::player::AdminFlags>(&target)
        .is_some_and(|f| f.hidden || f.untargetable);
    if invisible
        || crate::game_loop::skills::abnormal::is_untargetable(world, target)
        || crate::game_loop::skills::abnormal::is_targeting_disabled(world, object_id)
    {
        return;
    }
    crate::game_loop::combat::target::set_target(world, client_id, object_id, Some(target));
}

pub(crate) fn apply_tactical_signs(world: &World, party_id: u32, member: i32, remove: bool) {
    let Some(party) = world.parties.get(&party_id) else {
        return;
    };
    if party.tactical_signs.is_empty() {
        return;
    }
    let packets: Vec<Vec<u8>> = party
        .tactical_signs
        .iter()
        .map(|(&sign_id, &target)| {
            server_packets::ex_tactical_sign(target, if remove { 0 } else { sign_id })
        })
        .collect();
    for pkt in packets {
        send_to_player(world, member, pkt);
    }
}
