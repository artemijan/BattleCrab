//! Adena distribution: a party (or command channel) leader splits adena
//! evenly across every member. `RequestDivideAdenaStart` opens it for all,
//! `RequestDivideAdena` pays out, `RequestDivideAdenaCancel` from anyone in
//! it closes it for all.

use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{client_for_player, send_sm_bare_to_client, send_to_client};
use crate::game_loop::party::command_channel::{cc_id_of_party, cc_members, party_id_of};
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::item_data::ADENA_ID;
use data::model::Player;
use data::model::components::social::AdenaDistribution;
use data::model::inventory::Inventory;
use network::server_packets::{self, sm_ids};

fn send_sm(world: &World, player: i32, sm: i16) {
    if let Some(client) = client_for_player(world, player) {
        send_sm_bare_to_client(world, client, sm);
    }
}

/// The party, its channel, and the members a split covers — after Java's
/// leader checks, each refusal sent to `player`.
struct Split {
    party: u32,
    cc: Option<u32>,
    targets: Vec<i32>,
}

fn split_of(world: &World, player: i32) -> Option<Split> {
    let Some(party) = party_id_of(world, player) else {
        send_sm(
            world,
            player,
            sm_ids::YOU_CANNOT_PROCEED_AS_YOU_ARE_NOT_IN_AN_ALLIANCE_OR_PARTY,
        );
        return None;
    };
    let cc = cc_id_of_party(world, party);
    if let Some(cc) = cc {
        if !world
            .command_channels
            .get(&cc)
            .is_some_and(|c| c.is_leader(player))
        {
            send_sm(
                world,
                player,
                sm_ids::YOU_CANNOT_PROCEED_AS_YOU_ARE_NOT_AN_ALLIANCE_LEADER_OR_PARTY_LEADER,
            );
            return None;
        }
    } else if world
        .parties
        .get(&party)
        .is_none_or(|p| p.leader() != player)
    {
        send_sm(
            world,
            player,
            sm_ids::YOU_CANNOT_PROCEED_AS_YOU_ARE_NOT_A_PARTY_LEADER,
        );
        return None;
    }
    let targets = match cc {
        Some(cc) => cc_members(world, cc),
        None => world
            .parties
            .get(&party)
            .map_or_default(|p| p.members.clone()),
    };
    Some(Split { party, cc, targets })
}

/// `RequestDivideAdenaStart`.
pub(crate) fn handle_request_divide_adena_start(world: &mut World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(split) = split_of(world, player) else {
        return;
    };
    let adena_count = inventory::adena(world, player);
    if adena_count < split.targets.len().to_i64() {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_PROCEED_AS_THERE_IS_INSUFFICIENT_ADENA,
        );
        return;
    }
    if split
        .targets
        .iter()
        .any(|t| world.objects.has_component::<AdenaDistribution>(t))
    {
        return;
    }
    let adena_oid = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.first_of_item(ADENA_ID))
        .map_or(0, |i| i.object_id);
    for &t in &split.targets {
        send_sm(world, t, sm_ids::ADENA_DISTRIBUTION_HAS_STARTED);
        world.objects.add_components(
            &t,
            AdenaDistribution {
                distributor: player,
                players: split.targets.clone(),
                adena_oid,
                adena_count,
            },
        );
    }
    send_to_client(world, client_id, server_packets::ex_divide_adena_start());
}

/// The player behind `client_id` and the distribution they take part in.
fn open_distribution(world: &World, client_id: u32) -> Option<(i32, AdenaDistribution)> {
    let player = world.player_oid(client_id)?;
    let distribution = world.comp_opt::<AdenaDistribution>(player)?;
    Some((player, distribution.clone()))
}

/// `RequestDivideAdenaCancel`: byte 0 cancels; anything else does nothing.
pub(crate) fn handle_request_divide_adena_cancel(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(&flag) = body.first() else {
        return;
    };
    if flag != 0 {
        return;
    }
    let Some((_, request)) = open_distribution(world, client_id) else {
        return;
    };
    cancel(world, &request);
}

/// Java `cancelDistribution`: tell every member and drop their requests.
fn cancel(world: &mut World, request: &AdenaDistribution) {
    for &p in &request.players {
        if !world.objects.has_component::<Player>(&p) {
            continue;
        }
        send_sm(world, p, sm_ids::ADENA_DISTRIBUTION_HAS_BEEN_CANCELLED);
        if let Some(client) = client_for_player(world, p) {
            send_to_client(world, client, server_packets::ex_divide_adena_cancel());
        }
        world.objects.remove_component::<AdenaDistribution>(&p);
    }
}

/// `RequestDivideAdena`: the distributor confirms `adena_count` from stack
/// `adena_oid`.
pub(crate) fn handle_request_divide_adena(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = commons::network::PacketReader::new(body);
    let (Some(adena_oid), Some(adena_count)) = (r.read_i32(), r.read_i64()) else {
        return;
    };
    let Some((player, request)) = open_distribution(world, client_id) else {
        return;
    };
    if request.distributor != player || request.adena_oid != adena_oid {
        cancel(world, &request);
        return;
    }
    let Some(split) = split_of(world, player) else {
        cancel(world, &request);
        return;
    };
    let have = inventory::adena(world, player);
    let refusal = if have < split.targets.len().to_i64() {
        Some(sm_ids::YOU_CANNOT_PROCEED_AS_THERE_IS_INSUFFICIENT_ADENA)
    } else if have < request.adena_count {
        Some(sm_ids::THE_ADENA_IN_POSSESSION_HAS_BEEN_DECREASED_ADENA_DISTRIBUTION_HAS_BEEN_CANCELLED)
    } else if split.targets.len() < request.players.len() {
        Some(sm_ids::THE_DISTRIBUTION_PARTICIPANTS_HAVE_CHANGED_ADENA_DISTRIBUTION_HAS_BEEN_CANCELLED)
    } else if have < adena_count {
        Some(sm_ids::DISTRIBUTION_CANNOT_PROCEED_AS_THERE_IS_INSUFFICIENT_ADENA_FOR_DISTRIBUTION)
    } else {
        None
    };
    if let Some(sm) = refusal {
        send_sm_bare_to_client(world, client_id, sm);
        cancel(world, &request);
        return;
    }
    let members = split.targets.len().to_i64();
    let share = adena_count / members;
    // `reduceAdena(…, sendMessage = false)`: nothing to take (a share of 0,
    // or a negative count from the client) succeeds without a change.
    let total = share * members;
    if total > 0 && !inventory::take_items(world, client_id, player, ADENA_ID, total) {
        cancel(world, &request);
        return;
    }
    let name = world
        .objects
        .get_component::<Player>(&player)
        .map_or_default(|p| p.name.clone());
    let party_leader = world
        .parties
        .get(&split.party)
        .map(data::model::party::Party::leader);
    let cc_leader = split
        .cc
        .and_then(|cc| world.command_channels.get(&cc))
        .map(|c| c.leader);
    for &t in &split.targets {
        if share > 0
            && let Some(added) = inventory::add_inventory_item_tracked(world, t, ADENA_ID, share)
        {
            world.unsaved_moves.link(player, t);
            let changes = inventory::added_changes(world, t, &added);
            inventory::send_inventory_update(world, t, &changes);
        }
        if let Some(client) = client_for_player(world, t) {
            send_to_client(
                world,
                client,
                server_packets::ex_divide_adena_done(
                    party_leader == Some(t),
                    cc_leader == Some(t),
                    adena_count,
                    share,
                    members.to_i32(),
                    &name,
                ),
            );
        }
        world.objects.remove_component::<AdenaDistribution>(&t);
    }
}
