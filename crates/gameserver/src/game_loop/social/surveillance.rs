//! The surveillance list (`Player._surveillanceList`,
//! `ExRequestUserWatcherTargetList` 0x1EC, `ExRequestUserWatcherAdd` 0x1ED,
//! `ExRequestUserWatcherDelete` 0x1EE): up to 10 characters a player
//! watches, with their level, class and whether they are online.
//!
//! Java quirks kept:
//! - The list is a hash set, so the window shows it in `Integer` hash order
//!   (by bucket, then insertion), not in the order names were added.
//! - Adding and removing send an empty `RelationChanged` (no entries) when
//!   the target is online and visible, not the target's relation.
//! - A name that is not watched gets `C1_IS_NOT_ON_YOUR_FRIEND_LIST`.
//! - The watcher sees the target with `RELATION_SURVEILLANCE` (bit 31).
//! - Only the logout tells watchers ("offline" and the status packet); the
//!   login says nothing.
//! - The add answers with the name as typed, not as stored.
//!
//! Differences:
//! - `CharInfoTable`'s offline level and class are the table loaded at boot
//!   and refreshed at logout and at character select, rather than a lazy
//!   database read.

use crate::db::DbCommand;
use crate::game_loop::helpers;
use crate::model::Player;
use crate::model::components::social::Surveillance;
use crate::network::server_packets::{self as sp, SmParam, sm_ids};
use crate::world::World;

/// `getSurveillanceList().size() >= 10`.
const LIST_LIMIT: usize = 10;

/// `RelationChanged.RELATION_SURVEILLANCE` (2147483648L), as the bit-31
/// `i32` the relation mask is built in.
pub(crate) const RELATION_SURVEILLANCE: i32 = i32::MIN;

fn list_of(world: &World, oid: i32) -> Vec<i32> {
    world
        .objects
        .get_component::<Surveillance>(&oid)
        .map(|s| s.0.clone())
        .unwrap_or_default()
}

/// `target.getSurveillanceList().contains(getObjectId())`.
pub(crate) fn watches(world: &World, watcher: i32, target: i32) -> bool {
    world
        .objects
        .get_component::<Surveillance>(&watcher)
        .is_some_and(|s| s.0.contains(&target))
}

/// `new ExUserWatcherTargetList(player)`.
fn target_list(world: &World, oid: i32) -> Vec<u8> {
    let ids = crate::data::pet_data::java_hash_insertion_order(list_of(world, oid));
    let rows: Vec<sp::WatcherTarget> = ids
        .into_iter()
        .map(|id| {
            let name = crate::game_loop::mail::char_name_by_id(world, id);
            match world.objects.get_component::<Player>(&id) {
                Some(p) => sp::WatcherTarget {
                    name,
                    level: p.level,
                    class_id: p.class_id,
                    online: true,
                },
                None => {
                    let info = world.char_infos.get(&id);
                    sp::WatcherTarget {
                        name,
                        level: info.map_or(0, |c| c.level),
                        class_id: info.map_or(0, |c| c.class_id),
                        online: false,
                    }
                }
            }
        })
        .collect();
    sp::ex_user_watcher_target_list(&rows)
}

/// `ExRequestUserWatcherTargetList`.
pub(crate) fn handle_target_list(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let pkt = target_list(world, oid);
    helpers::send_to_client(world, client_id, pkt);
}

fn read_name(body: &[u8]) -> Option<String> {
    let mut r = commons::network::PacketReader::new(body);
    let name = r.read_sized_string()?;
    r.read_i32()?; // world id
    Some(name)
}

fn send_named(world: &World, client_id: u32, id: i16, name: &str) {
    helpers::send_to_client(
        world,
        client_id,
        sp::system_message_with(id, &[SmParam::Text(name.to_string())]),
    );
}

/// `target.isVisibleFor(player)`: online and not hidden, or a GM looking.
fn visible_online(world: &World, target: i32, viewer: i32) -> bool {
    world.objects.has_component::<Player>(&target)
        && (!crate::game_loop::space::visibility::is_hidden(world, target)
            || world
                .objects
                .get_component::<Player>(&viewer)
                .is_some_and(|p| p.is_gm(&world.data)))
}

/// `ExRequestUserWatcherAdd`: sized name, world id.
pub(crate) fn handle_add(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(name) = read_name(body) else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(target) = crate::game_loop::mail::char_id_by_name(world, &name) else {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::THAT_CHARACTER_DOES_NOT_EXIST);
        return;
    };
    if target == oid {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_ADD_YOURSELF_TO_YOUR_SURVEILLANCE_LIST,
        );
        return;
    }
    let list = list_of(world, oid);
    if list.contains(&target) {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THE_CHARACTER_IS_ALREADY_IN_YOUR_SURVEILLANCE_LIST,
        );
        return;
    }
    if list.len() >= LIST_LIMIT {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::MAXIMUM_NUMBER_OF_PEOPLE_ADDED_YOU_CANNOT_ADD_MORE,
        );
        return;
    }
    let _ = world.db.send(DbCommand::InsertSurveillance {
        char_id: oid,
        target_id: target,
    });
    send_named(
        world,
        client_id,
        sm_ids::YOU_VE_ADDED_C1_TO_YOUR_SURVEILLANCE_LIST,
        &name,
    );
    if let Some(s) = world.objects.get_component_mut::<Surveillance>(&oid) {
        s.0.push(target);
    }
    let pkt = target_list(world, oid);
    helpers::send_to_client(world, client_id, pkt);
    if visible_online(world, target, oid) {
        helpers::send_to_client(world, client_id, sp::relation_changed_empty());
    }
}

/// `ExRequestUserWatcherDelete`: sized name, world id.
pub(crate) fn handle_delete(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(name) = read_name(body) else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(target) = crate::game_loop::mail::char_id_by_name(world, &name) else {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::THAT_CHARACTER_DOES_NOT_EXIST);
        return;
    };
    if !watches(world, oid, target) {
        send_named(
            world,
            client_id,
            sm_ids::C1_IS_NOT_ON_YOUR_FRIEND_LIST,
            &name,
        );
        return;
    }
    let _ = world.db.send(DbCommand::DeleteSurveillance {
        char_id: oid,
        target_id: target,
    });
    send_named(
        world,
        client_id,
        sm_ids::YOU_VE_REMOVED_C1_FROM_YOUR_SURVEILLANCE_LIST,
        &name,
    );
    if let Some(s) = world.objects.get_component_mut::<Surveillance>(&oid) {
        s.0.retain(|&id| id != target);
    }
    let pkt = target_list(world, oid);
    helpers::send_to_client(world, client_id, pkt);
    if visible_online(world, target, oid) {
        helpers::send_to_client(world, client_id, sp::relation_changed_empty());
    }
}

/// `Player.deleteMe`'s surveillance block: every online watcher hears the
/// player went offline.
pub(crate) fn on_logout(world: &mut World, oid: i32) {
    let Some(name) = world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| p.name.clone())
    else {
        return;
    };
    let watchers: Vec<i32> = world
        .in_game_player_oids()
        .filter(|&w| w != oid && watches(world, w, oid))
        .collect();
    for w in watchers {
        helpers::send_to_player(
            world,
            w,
            sp::system_message_with(
                sm_ids::C1_FROM_YOUR_SURVEILLANCE_LIST_IS_OFFLINE,
                &[SmParam::Text(name.clone())],
            ),
        );
        helpers::send_to_player(world, w, sp::ex_user_watcher_target_status(&name, false));
    }
}
