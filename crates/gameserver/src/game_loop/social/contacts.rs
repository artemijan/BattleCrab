//! The mail window's favourite contacts (`ContactList`) and its requests:
//! `RequestExAddContactToContactList` (0xD0:0x84),
//! `RequestExDeleteContactFromContactList` (0x85) and
//! `RequestExShowContactList` (0x86), all gated on `AllowMail`.
//!
//! As Java writes it:
//! - the name is kept as typed; the exact-match "already listed" check runs
//!   first, the case-blind one only after the name is found;
//! - removal needs the exact name;
//! - the list is a `ConcurrentHashMap` key set, so the window shows it in
//!   `String.hashCode` bucket order ([`shown_order`]);
//! - `ExConfirmAddingContact` goes out under `EX_AGITAUCTION_CMD`'s id.

use crate::db::DbCommand;
use crate::game_loop::helpers::{self, send_to_client};
use crate::model::Player;
use crate::model::components::social::Contacts;
use crate::network::server_packets::{self, SmParam, sm_ids};
use crate::world::World;

/// Java `String.hashCode`: over the UTF-16 units.
pub(crate) fn java_string_hash(s: &str) -> i32 {
    s.encode_utf16()
        .fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(c as i32))
}

/// A `ConcurrentHashMap` key set's iteration order for names added in the
/// order given: by bucket (`spread(hashCode)` masked to the table, which
/// doubles once the count reaches three quarters of it), then insertion.
fn shown_order(names: &[String]) -> Vec<String> {
    let mut n = 16usize;
    while names.len() * 4 >= n * 3 {
        n *= 2;
    }
    let mask = n as i32 - 1;
    let mut out = names.to_vec();
    out.sort_by_key(|s| {
        let h = java_string_hash(s);
        ((h ^ ((h as u32) >> 16) as i32) & 0x7fff_ffff) & mask
    });
    out
}

fn read_name(body: &[u8]) -> Option<String> {
    commons::network::PacketReader::new(body).read_string()
}

fn contacts(world: &World, oid: i32) -> Vec<String> {
    world
        .objects
        .get_component::<Contacts>(&oid)
        .map(|c| c.0.clone())
        .unwrap_or_default()
}

/// `ContactList.add`: whether the name went in.
fn add(world: &mut World, client_id: u32, oid: i32, name: &str) -> bool {
    let list = contacts(world, oid);
    if list.iter().any(|c| c == name) {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THE_CHARACTER_IS_ALREADY_IN_YOUR_FAVORITE_CONTACTS_LIST,
        );
        return false;
    }
    let own = world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.name == name);
    if own {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_ADD_YOURSELF);
        return false;
    }
    if list.len() >= 100 {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_ADD_MORE_THAN_100_CHARACTERS_TO_THE_LIST,
        );
        return false;
    }
    let Some(contact_id) =
        crate::game_loop::mail::char_id_by_name(world, name).filter(|&id| id >= 1)
    else {
        helpers::send_sm_to_player(
            world,
            oid,
            sm_ids::S1_NOT_FOUND_PLEASE_TRY_ANOTHER_NAME,
            &[SmParam::Text(name.to_string())],
        );
        return false;
    };
    // `equalsIgnoreCase`, char by char.
    if list.iter().any(|c| c.to_lowercase() == name.to_lowercase()) {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THE_CHARACTER_IS_ALREADY_IN_YOUR_FAVORITE_CONTACTS_LIST,
        );
        return false;
    }
    let _ = world.db.send(DbCommand::AddContact {
        char_id: oid,
        contact_id,
    });
    if let Some(c) = world.objects.get_component_mut::<Contacts>(&oid) {
        c.0.push(name.to_string());
    }
    helpers::send_sm_to_player(
        world,
        oid,
        sm_ids::S1_IS_ADDED_TO_YOUR_FAVORITE_CONTACTS_LIST,
        &[SmParam::Text(name.to_string())],
    );
    true
}

/// `RequestExAddContactToContactList`: `name`.
pub(crate) fn handle_add_contact(world: &mut World, client_id: u32, body: &[u8]) {
    if !world.cfg.general.allow_mail {
        return;
    }
    let Some(name) = read_name(body) else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let added = add(world, client_id, oid, &name);
    send_to_client(
        world,
        client_id,
        server_packets::ex_confirm_adding_contact(&name, added),
    );
}

/// `RequestExDeleteContactFromContactList`: `name`.
pub(crate) fn handle_delete_contact(world: &mut World, client_id: u32, body: &[u8]) {
    if !world.cfg.general.allow_mail {
        return;
    }
    let Some(name) = read_name(body) else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if !contacts(world, oid).contains(&name) {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THE_NAME_IS_NOT_CURRENTLY_REGISTERED,
        );
        return;
    }
    let Some(contact_id) =
        crate::game_loop::mail::char_id_by_name(world, &name).filter(|&id| id >= 1)
    else {
        return;
    };
    if let Some(c) = world.objects.get_component_mut::<Contacts>(&oid) {
        c.0.retain(|n| n != &name);
    }
    let _ = world.db.send(DbCommand::RemoveContact {
        char_id: oid,
        contact_id,
    });
    helpers::send_sm_to_player(
        world,
        oid,
        sm_ids::S1_IS_REMOVED_FROM_YOUR_FAVORITE_CONTACTS_LIST,
        &[SmParam::Text(name)],
    );
}

/// `RequestExShowContactList`.
pub(crate) fn handle_show_contact_list(world: &mut World, client_id: u32) {
    if !world.cfg.general.allow_mail {
        return;
    }
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let names = shown_order(&contacts(world, oid));
    send_to_client(
        world,
        client_id,
        server_packets::ex_show_contact_list(&names),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn string_hash_matches_java() {
        assert_eq!(java_string_hash("Abc"), 65_602);
        assert_eq!(java_string_hash(""), 0);
        // "polygenelubricants".hashCode() == Integer.MIN_VALUE.
        assert_eq!(java_string_hash("polygenelubricants"), i32::MIN);
    }
}
