use crate::game_loop::helpers::instance_of;
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position::region_cell_of;
use crate::game_loop::world::World;

const NPC_GENERAL: i32 = 22;

/// `NPC_GENERAL` lines reach players within this range only; other chat types
/// reach all known players.
const NPC_GENERAL_SAY_RADIUS: f64 = 1250.0;

/// The template's display id, which the client names the speaker by.
pub(crate) fn display_id(world: &World, npc_oid: i32) -> Option<i32> {
    crate::game_loop::npc::npc_template(world, npc_oid).map(|t| t.display_id)
}

pub(crate) fn npc_say(world: &World, npc_oid: i32, npc_string_id: i32) {
    npc_say_param(world, npc_oid, npc_string_id, None);
}

pub(crate) fn npc_say_typed(world: &World, npc_oid: i32, chat_type: i32, npc_string_id: i32) {
    let Some(template_id) = display_id(world, npc_oid) else {
        return;
    };
    let pkt =
        network::server_packets::npc_say_typed(npc_oid, template_id, chat_type, npc_string_id);
    broadcast_say(world, npc_oid, chat_type, &pkt);
}

/// `None` differs from `Some("")`: an empty parameter makes the client draw the
/// placeholder.
pub(crate) fn npc_say_param(world: &World, npc_oid: i32, npc_string_id: i32, param: Option<&str>) {
    let Some(pkt) = say_packet(world, npc_oid, npc_string_id, param) else {
        return;
    };
    broadcast_say(world, npc_oid, NPC_GENERAL, &pkt);
}

fn say_packet(
    world: &World,
    npc_oid: i32,
    npc_string_id: i32,
    param: Option<&str>,
) -> Option<Vec<u8>> {
    let template_id = display_id(world, npc_oid)?;
    Some(match param {
        Some(p) => network::server_packets::npc_say_param(npc_oid, template_id, npc_string_id, p),
        None => network::server_packets::npc_say(npc_oid, template_id, npc_string_id),
    })
}

/// Reaches every known player with no 1250 radius, and a snooped receiver
/// mirrors it.
pub(crate) fn npc_creature_say(
    world: &World,
    npc_oid: i32,
    chat_type: data::enums::ChatType,
    npc_string_id: i32,
    params: &[&str],
) {
    let Some(region) = region_cell_of(world, npc_oid) else {
        return;
    };
    let name = crate::game_loop::npc::npc_name_or_empty(world, npc_oid);
    let pkt = network::server_packets::creature_say_npc_string(
        npc_oid,
        chat_type,
        &name,
        npc_string_id,
        params,
    );
    let instance = instance_of(world, npc_oid);
    let shared = bytes::Bytes::copy_from_slice(&pkt);
    for player in world.players_visible_from(region) {
        if instance_of(world, player) != instance {
            continue;
        }
        if let Some(cs) = world.clients.session_of_player(player) {
            cs.send(shared.clone());
            crate::game_loop::social::chat::snoop::mirror_say(world, player, &pkt);
        }
    }
}

/// No 1250 radius.
pub(crate) fn npc_say_text(world: &World, npc_oid: i32, text: &str) {
    let Some(template_id) = display_id(world, npc_oid) else {
        return;
    };
    let pkt = network::server_packets::npc_say_text(npc_oid, template_id, text);
    broadcast::broadcast_from(world, npc_oid, &pkt);
}

pub(crate) fn broadcast_say(world: &World, npc_oid: i32, chat_type: i32, packet: &[u8]) {
    if chat_type != NPC_GENERAL {
        broadcast::broadcast_from(world, npc_oid, packet);
        return;
    }
    send_within(world, npc_oid, packet, NPC_GENERAL_SAY_RADIUS);
}

/// Reaches every known player, with no 1250 radius.
pub(crate) fn npc_say_known(world: &World, npc_oid: i32, npc_string_id: i32) {
    npc_say_known_param(world, npc_oid, npc_string_id, None);
}

pub(crate) fn npc_say_known_param(
    world: &World,
    npc_oid: i32,
    npc_string_id: i32,
    param: Option<&str>,
) {
    let Some(pkt) = say_packet(world, npc_oid, npc_string_id, param) else {
        return;
    };
    broadcast::broadcast_from(world, npc_oid, &pkt);
}

pub(crate) fn npc_say_within(world: &World, npc_oid: i32, npc_string_id: i32, radius: f64) {
    if let Some(npc_id) = display_id(world, npc_oid) {
        let pkt = network::server_packets::npc_say(npc_oid, npc_id, npc_string_id);
        send_within(world, npc_oid, &pkt, radius);
    }
}

pub(crate) fn send_within(world: &World, npc_oid: i32, packet: &[u8], radius: f64) {
    let Some(region) = region_cell_of(world, npc_oid) else {
        return;
    };
    let instance = instance_of(world, npc_oid);
    let shared = bytes::Bytes::copy_from_slice(packet);
    for player in world.players_visible_from(region) {
        if instance_of(world, player) != instance
            || !crate::game_loop::space::distance::within_3d(world, npc_oid, player, radius)
        {
            continue;
        }
        if let Some(cs) = world.clients.session_of_player(player) {
            cs.send(shared.clone());
        }
    }
}
