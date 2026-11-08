//! Adena distribution: `RequestDivideAdenaStart` (0xD0:0xE9),
//! `RequestDivideAdenaCancel` (0xEA) and `RequestDivideAdena` (0xEB).
//!
//! As Java writes it:
//! - the leader checks are an `if / else if`: a command channel's leader must
//!   also lead their own party;
//! - start returns without a word when any member already has a distribution
//!   open, and every member's request remembers the member list *of the
//!   start*, which is who a cancel reaches;
//! - cancel acts only on a `0` byte;
//! - a divide from anyone but the distributor cancels it for everyone;
//! - the split goes to the *current* members and clears only their requests;
//!   a member who left keeps theirs until a cancel reaches them;
//! - only a shrunk member list cancels, a grown one splits wider;
//! - a negative count passes every check and announces a negative share that
//!   moves no adena;
//! - nothing ever times a distribution out.

use crate::data::item_data::ADENA_ID;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{send_sm_to_player, send_to_player};
use crate::model::Player;
use crate::model::components::social::AdenaDistribution;
use crate::network::server_packets::{self, sm_ids};
use crate::world::World;

use super::command_channel::{cc_id_of_party, cc_members, party_id_of};

/// The group a distribution covers, or the refusal Java sends first.
fn distribution_group(world: &World, player: i32) -> Result<(u32, Option<u32>, Vec<i32>), i16> {
    let Some(party_id) = party_id_of(world, player).filter(|p| world.parties.contains_key(p))
    else {
        return Err(
            sm_ids::YOU_CANNOT_DISTRIBUTE_ADENA_IF_YOU_ARE_NOT_A_MEMBER_OF_AN_ALLIANCE_OR_A_COMMAND_CHANNEL,
        );
    };
    let cc_id = cc_id_of_party(world, party_id);
    let cc_leader = cc_id.and_then(|id| world.command_channels.get(&id).map(|cc| cc.leader));
    if cc_leader.is_some_and(|l| l != player) {
        return Err(sm_ids::YOU_CANNOT_PROCEED_AS_YOU_ARE_NOT_AN_ALLIANCE_LEADER_OR_PARTY_LEADER);
    }
    let party = &world.parties[&party_id];
    if !party.is_leader(player) {
        return Err(sm_ids::YOU_CANNOT_PROCEED_AS_YOU_ARE_NOT_A_PARTY_LEADER);
    }
    let targets = match cc_id {
        Some(id) => cc_members(world, id),
        None => party.members.clone(),
    };
    Ok((party_id, cc_id, targets))
}

/// `RequestDivideAdenaStart`.
pub(crate) fn handle_divide_adena_start(world: &mut World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let targets = match distribution_group(world, player) {
        Ok((_, _, targets)) => targets,
        Err(sm) => {
            send_sm_to_player(world, player, sm, &[]);
            return;
        }
    };
    let adena = inventory::adena(world, player);
    if adena < targets.len() as i64 {
        send_sm_to_player(world, player, sm_ids::NOT_ENOUGH_ADENA_2, &[]);
        return;
    }
    if targets
        .iter()
        .any(|t| world.objects.has_component::<AdenaDistribution>(t))
    {
        return;
    }
    let Some(adena_object_id) = inventory::carried_item(world, player, ADENA_ID) else {
        return;
    };
    for &t in &targets {
        send_sm_to_player(world, t, sm_ids::ADENA_DISTRIBUTION_HAS_STARTED, &[]);
        world.objects.add_components(
            &t,
            AdenaDistribution {
                distributor: player,
                players: targets.clone(),
                adena_object_id,
                adena_count: adena,
            },
        );
    }
    send_to_player(world, player, server_packets::ex_divide_adena_start());
}

/// Java `cancelDistribution` (and `RequestDivideAdenaCancel`'s loop): every
/// member the request was opened for hears it and drops theirs.
fn cancel_distribution(world: &mut World, players: &[i32]) {
    for &p in players {
        send_sm_to_player(world, p, sm_ids::ADENA_DISTRIBUTION_HAS_BEEN_CANCELLED, &[]);
        send_to_player(world, p, server_packets::ex_divide_adena_cancel());
        world.objects.remove_component::<AdenaDistribution>(&p);
    }
}

/// `RequestDivideAdenaCancel`: `cancel` byte, acted on when 0.
pub(crate) fn handle_divide_adena_cancel(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(flag) = commons::network::PacketReader::new(body).read_u8() else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if flag != 0 {
        return;
    }
    let Some(players) = world
        .objects
        .get_component::<AdenaDistribution>(&player)
        .map(|r| r.players.clone())
    else {
        return;
    };
    cancel_distribution(world, &players);
}

/// `RequestDivideAdena`: adena object id, count.
pub(crate) fn handle_divide_adena(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = commons::network::PacketReader::new(body);
    let (Some(adena_obj_id), Some(adena_count)) = (r.read_i32(), r.read_i64()) else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(request) = world
        .objects
        .get_component::<AdenaDistribution>(&player)
        .cloned()
    else {
        return;
    };
    if request.distributor != player || request.adena_object_id != adena_obj_id {
        cancel_distribution(world, &request.players);
        return;
    }
    let (party_id, cc_id, targets) = match distribution_group(world, player) {
        Ok(group) => group,
        Err(sm) => {
            send_sm_to_player(world, player, sm, &[]);
            cancel_distribution(world, &request.players);
            return;
        }
    };
    let adena = inventory::adena(world, player);
    let refusal = if adena < targets.len() as i64 {
        Some(sm_ids::NOT_ENOUGH_ADENA_2)
    } else if adena < request.adena_count {
        Some(sm_ids::THE_ADENA_IN_POSSESSION_HAS_BEEN_DECREASED_ADENA_DISTRIBUTION_HAS_BEEN_CANCELLED)
    } else if targets.len() < request.players.len() {
        Some(sm_ids::THE_DISTRIBUTION_PARTICIPANTS_HAVE_CHANGED_ADENA_DISTRIBUTION_HAS_BEEN_CANCELLED)
    } else if adena < adena_count {
        Some(sm_ids::DISTRIBUTION_CANNOT_PROCEED_AS_THERE_IS_INSUFFICIENT_ADENA_FOR_DISTRIBUTION)
    } else {
        None
    };
    if let Some(sm) = refusal {
        send_sm_to_player(world, player, sm, &[]);
        cancel_distribution(world, &request.players);
        return;
    }

    let count = targets.len() as i64;
    let share = adena_count / count;
    if !inventory::destroy_item_by_item_id(world, client_id, player, ADENA_ID, share * count, false)
    {
        cancel_distribution(world, &request.players);
        return;
    }
    let distributor = world
        .objects
        .get_component::<Player>(&player)
        .map(|p| p.name.clone())
        .unwrap_or_default();
    let cc_leader = cc_id.and_then(|id| world.command_channels.get(&id).map(|cc| cc.leader));
    for &t in &targets {
        if share > 0
            && let Some(changes) = inventory::add_inventory_item_changes(world, t, ADENA_ID, share)
        {
            inventory::send_inventory_update(world, t, changes);
        }
        let party_leader = world.parties.get(&party_id).is_some_and(|p| p.is_leader(t));
        send_to_player(
            world,
            t,
            server_packets::ex_divide_adena_done(
                party_leader,
                cc_leader == Some(t),
                adena_count,
                share,
                count as i32,
                &distributor,
            ),
        );
        world.objects.remove_component::<AdenaDistribution>(&t);
    }
}
