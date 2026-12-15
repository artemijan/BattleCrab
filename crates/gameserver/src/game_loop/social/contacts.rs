//! The mail contact list (Java `ContactList` and the three
//! `RequestEx*ContactList` packets): up to 100 character names a player can
//! address mail to, stored in `character_contacts`.

use crate::game_loop::helpers::{send_sm_to_player, send_to_player};
use crate::game_loop::mail;
use crate::model::Player;
use crate::model::components::social::Contacts;
use crate::network::server_packets::{self, SmParam, sm_ids};
use crate::world::World;

const MAX_CONTACTS: usize = 100;

fn read_name(body: &[u8]) -> Option<String> {
    commons::network::PacketReader::new(body).read_string()
}

fn contacts(world: &World, player: i32) -> Vec<String> {
    world
        .objects
        .get_component::<Contacts>(&player)
        .map(|c| c.0.clone())
        .unwrap_or_default()
}

/// `RequestExShowContactList`.
pub(crate) fn handle_request_ex_show_contact_list(world: &mut World, client_id: u32) {
    if !world.cfg.general.allow_mail {
        return;
    }
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let names = contacts(world, player);
    send_to_player(world, player, server_packets::ex_show_contact_list(&names));
}

/// `RequestExAddContactToContactList`: [`add`], then `ExConfirmAddingContact`.
pub(crate) fn handle_request_ex_add_contact(world: &mut World, client_id: u32, body: &[u8]) {
    if !world.cfg.general.allow_mail {
        return;
    }
    let (Some(name), Some(player)) = (read_name(body), world.player_oid(client_id)) else {
        return;
    };
    let added = add(world, player, &name);
    send_to_player(
        world,
        player,
        server_packets::ex_confirm_adding_contact(&name, added),
    );
}

/// `RequestExDeleteContactFromContactList`.
pub(crate) fn handle_request_ex_delete_contact(world: &mut World, client_id: u32, body: &[u8]) {
    if !world.cfg.general.allow_mail {
        return;
    }
    let (Some(name), Some(player)) = (read_name(body), world.player_oid(client_id)) else {
        return;
    };
    remove(world, player, &name);
}

/// Java `ContactList.add`, its checks in its order.
fn add(world: &mut World, player: i32, name: &str) -> bool {
    let list = contacts(world, player);
    let own_name = world
        .objects
        .get_component::<Player>(&player)
        .map(|p| p.name.clone())
        .unwrap_or_default();
    let contact_id = mail::char_id_by_name(world, name);
    if list.iter().any(|c| c == name) {
        send_sm_to_player(
            world,
            player,
            sm_ids::THE_NAME_ALREADY_EXISTS_ON_THE_ADDED_LIST,
            &[],
        );
        return false;
    }
    if own_name == name {
        send_sm_to_player(world, player, sm_ids::YOU_CANNOT_ADD_YOUR_OWN_NAME, &[]);
        return false;
    }
    if list.len() >= MAX_CONTACTS {
        send_sm_to_player(
            world,
            player,
            sm_ids::THE_MAXIMUM_NUMBER_OF_NAMES_100_HAS_BEEN_REACHED_YOU_CANNOT_REGISTER_ANY_MORE,
            &[],
        );
        return false;
    }
    let Some(contact_id) = contact_id else {
        send_sm_to_player(
            world,
            player,
            sm_ids::THE_NAME_S1_DOESN_T_EXIST_PLEASE_TRY_ANOTHER_NAME,
            &[SmParam::Text(name.to_string())],
        );
        return false;
    };
    if list.iter().any(|c| c.eq_ignore_ascii_case(name)) {
        send_sm_to_player(
            world,
            player,
            sm_ids::THE_NAME_ALREADY_EXISTS_ON_THE_ADDED_LIST,
            &[],
        );
        return false;
    }
    let _ = world.db.send(crate::db::DbCommand::StoreContact {
        char_id: player,
        contact_id,
    });
    if let Some(c) = world.objects.get_component_mut::<Contacts>(&player) {
        c.0.push(name.to_string());
    }
    send_sm_to_player(
        world,
        player,
        sm_ids::S1_WAS_SUCCESSFULLY_ADDED_TO_YOUR_CONTACT_LIST,
        &[SmParam::Text(name.to_string())],
    );
    true
}

/// Java `ContactList.remove`.
fn remove(world: &mut World, player: i32, name: &str) {
    if !contacts(world, player).iter().any(|c| c == name) {
        send_sm_to_player(
            world,
            player,
            sm_ids::THE_NAME_IS_NOT_CURRENTLY_REGISTERED,
            &[],
        );
        return;
    }
    let Some(contact_id) = mail::char_id_by_name(world, name) else {
        return;
    };
    if let Some(c) = world.objects.get_component_mut::<Contacts>(&player) {
        c.0.retain(|c| c != name);
    }
    let _ = world.db.send(crate::db::DbCommand::DeleteContact {
        char_id: player,
        contact_id,
    });
    send_sm_to_player(
        world,
        player,
        sm_ids::S1_WAS_SUCCESSFULLY_DELETED_FROM_YOUR_CONTACT_LIST,
        &[SmParam::Text(name.to_string())],
    );
}
