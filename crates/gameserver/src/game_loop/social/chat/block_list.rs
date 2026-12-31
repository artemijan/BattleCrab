//! [`is_blocked`] is message-refusal mode OR the block list, so never read
//! either alone. `owner` is always the listener (Shout also checks the
//! reverse), and blocking works one way only.

use crate::game_loop::helpers::{
    is_friend, is_gm, player_fields_and_rest, send_message, send_sm_bare_to_client as send_sm,
    send_to_client,
};
use crate::game_loop::mail;
use crate::game_loop::world::World;
use data::model::components::player::AdminFlags;
use network::server_packets::{self, sm_ids};

const BLOCK: i32 = 0;
const UNBLOCK: i32 = 1;
const BLOCKLIST: i32 = 2;
const ALLBLOCK: i32 = 3;
const ALLUNBLOCK: i32 = 4;

pub(crate) fn is_blocked(world: &World, owner_oid: i32, target_oid: i32) -> bool {
    let block_all = world
        .objects
        .get_component::<AdminFlags>(&owner_oid)
        .is_some_and(|f| f.message_refusal);
    block_all || is_in_block_list(world, owner_oid, target_oid)
}

/// For an offline owner only the stored list applies.
pub(crate) fn is_in_block_list_by_id(world: &World, owner_oid: i32, target_oid: i32) -> bool {
    if world
        .objects
        .has_component::<data::model::Player>(&owner_oid)
    {
        return is_blocked(world, owner_oid, target_oid);
    }
    is_in_block_list(world, owner_oid, target_oid)
}

/// The stored list only, without block-all; works for an offline owner.
pub(crate) fn is_in_block_list(world: &World, owner_oid: i32, target_oid: i32) -> bool {
    world
        .block_lists
        .get(&owner_oid)
        .is_some_and(|set| set.contains(&target_oid))
}

pub(crate) fn is_not_blocked(world: &World, owner_oid: i32, target_oid: i32) -> bool {
    !is_blocked(world, owner_oid, target_oid)
}

pub(crate) fn handle_request_block(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player_oid, kind, mut r)) = player_fields_and_rest::<i32>(world, client_id, body)
    else {
        return;
    };

    match kind {
        BLOCK | UNBLOCK => {
            let Some(name) = r.read_string() else {
                return;
            };
            // `FakePlayerData.isTalkable(_name)`: a talkable fake player is
            // "added" or "removed" with the message alone (Java keeps no
            // list for them: "TODO: Save in database?").
            if let Some(proper) = crate::game_loop::npc::fake_player::talkable_name(world, &name) {
                let id = if kind == BLOCK {
                    sm_ids::S1_HAS_BEEN_ADDED_TO_YOUR_IGNORE_LIST
                } else {
                    sm_ids::S1_HAS_BEEN_REMOVED_FROM_YOUR_IGNORE_LIST
                };
                send_sm_str(world, client_id, id, &proper);
                return;
            }
            let Some(target_oid) = resolve(world, &name) else {
                // An unknown name and a hidden character answer identically on
                // purpose, so blocking cannot locate invisible players.
                send_sm(
                    world,
                    client_id,
                    sm_ids::YOU_HAVE_FAILED_TO_REGISTER_THE_USER_TO_YOUR_IGNORE_LIST,
                );
                return;
            };
            if is_gm(world, target_oid) {
                send_sm(world, client_id, sm_ids::YOU_MAY_NOT_IMPOSE_A_BLOCK_ON_A_GM);
                return;
            }
            if target_oid == player_oid {
                return;
            }
            if kind == BLOCK {
                add_to_block_list(world, client_id, player_oid, target_oid);
            } else {
                remove_from_block_list(world, client_id, player_oid, target_oid);
            }
        }
        BLOCKLIST => send_list_to_owner(world, client_id, player_oid),
        ALLBLOCK => set_block_all(world, client_id, player_oid, true),
        ALLUNBLOCK => set_block_all(world, client_id, player_oid, false),
        other => {
            tracing::info!("Unknown 0xA9 block type: {other}");
        }
    }
}

fn add_to_block_list(world: &mut World, client_id: u32, owner_oid: i32, target_oid: i32) {
    if is_friend(world, owner_oid, target_oid) {
        send_sm(
            world,
            client_id,
            sm_ids::THIS_PLAYER_IS_ALREADY_REGISTERED_ON_YOUR_FRIENDS_LIST,
        );
        return;
    }
    let already = is_in_block_list(world, owner_oid, target_oid);
    if already {
        send_message(world, client_id, "Already in ignore list.");
        return;
    }

    world
        .block_lists
        .entry(owner_oid)
        .or_default()
        .insert(target_oid);
    let _ = world.db.send(db::DbCommand::InsertBlock {
        owner: owner_oid,
        target: target_oid,
    });

    let display = mail::char_name_by_id(world, target_oid);
    send_sm_str(
        world,
        client_id,
        sm_ids::S1_HAS_BEEN_ADDED_TO_YOUR_IGNORE_LIST,
        &display,
    );

    let owner_name = mail::char_name_by_id(world, owner_oid);
    if let Some(cid) = client_of(world, target_oid) {
        send_sm_str(
            world,
            cid,
            sm_ids::C1_HAS_PLACED_YOU_ON_HIS_HER_IGNORE_LIST,
            &owner_name,
        );
    }
}

fn remove_from_block_list(world: &mut World, client_id: u32, owner_oid: i32, target_oid: i32) {
    if !is_in_block_list(world, owner_oid, target_oid) {
        send_sm(world, client_id, sm_ids::THAT_IS_AN_INCORRECT_TARGET);
        return;
    }

    if let Some(set) = world.block_lists.get_mut(&owner_oid) {
        set.remove(&target_oid);
    }
    let _ = world.db.send(db::DbCommand::DeleteBlock {
        owner: owner_oid,
        target: target_oid,
    });

    let display = mail::char_name_by_id(world, target_oid);
    send_sm_str(
        world,
        client_id,
        sm_ids::S1_HAS_BEEN_REMOVED_FROM_YOUR_IGNORE_LIST,
        &display,
    );
}

fn send_list_to_owner(world: &World, client_id: u32, owner_oid: i32) {
    let ids: Vec<i32> = world.block_lists.get(&owner_oid).map_or_default(|set| {
        let mut v: Vec<i32> = set.iter().copied().collect();
        v.sort_unstable();
        v
    });
    let names: Vec<String> = ids
        .into_iter()
        .map(|id| mail::char_name_by_id(world, id))
        .collect();
    send_to_client(world, client_id, server_packets::block_list(&names));
}

fn set_block_all(world: &mut World, client_id: u32, owner_oid: i32, on: bool) {
    send_sm(
        world,
        client_id,
        if on {
            sm_ids::MESSAGE_REFUSAL_MODE
        } else {
            sm_ids::MESSAGE_ACCEPTANCE_MODE
        },
    );
    let mut flags = world
        .objects
        .get_component::<AdminFlags>(&owner_oid)
        .copied()
        .unwrap_or_default();
    flags.message_refusal = on;
    world.objects.add_components(&owner_oid, flags);
    crate::game_loop::helpers::send_etc_status_update(world, owner_oid);
}

fn resolve(world: &World, name: &str) -> Option<i32> {
    mail::char_id_by_name(world, name)
}

fn client_of(world: &World, object_id: i32) -> Option<u32> {
    world.clients.iter().find_map(|(&cid, cs)| match cs {
        crate::game_loop::session::ClientSession::InGame(s)
            if s.player_object_id() == object_id =>
        {
            Some(cid)
        }
        _ => None,
    })
}

fn send_sm_str(world: &World, client_id: u32, message_id: i16, text: &str) {
    send_to_client(
        world,
        client_id,
        server_packets::system_message_with(
            message_id,
            &[commons::system_messages::SmParam::Text(text.to_string())],
        ),
    );
}
