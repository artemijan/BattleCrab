use super::ITEM_LINK_MARKER;
use crate::game_loop::client::dispatch::report_refused;
use crate::game_loop::helpers;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::inventory::{Inventory, ItemInstance};

/// Publishes every linked item so that others may query it. False (drop the
/// whole line) for an item the speaker does not own, an unparseable id or a
/// missing closing marker.
pub(super) fn parse_and_publish_item(world: &mut World, sender_oid: i32, text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let Some(owned) = world
        .objects
        .get_component::<Inventory>(&sender_oid)
        .map(|inv| inv.items().iter().map(|i| i.object_id).collect::<Vec<_>>())
    else {
        return false;
    };

    let mut publish = Vec::new();
    let mut cursor = 0;
    while let Some(open) = find_char(&chars, ITEM_LINK_MARKER, cursor) {
        let Some(id_at) = find_str(&chars, "ID=", open) else {
            return false;
        };
        let digits_at = id_at + 3;
        let mut pos = digits_at;
        while pos < chars.len() && chars[pos].is_ascii_digit() {
            pos += 1;
        }
        let Ok(object_id) = chars[digits_at..pos]
            .iter()
            .collect::<String>()
            .parse::<i32>()
        else {
            return false;
        };
        if !owned.contains(&object_id) {
            report_bad_link(
                world,
                sender_oid,
                &format!("tried to publish item {object_id} it does not own"),
            );
            return false;
        }
        publish.push(object_id);

        let Some(close) = find_char(&chars, ITEM_LINK_MARKER, pos) else {
            report_bad_link(
                world,
                sender_oid,
                "sent an item link with no closing marker",
            );
            return false;
        };
        cursor = close + 1;
    }

    for object_id in publish {
        world.published_items.insert(object_id, sender_oid);
    }
    true
}

fn report_bad_link(world: &mut World, sender_oid: i32, what: &str) {
    if let Some(client_id) = helpers::client_for_player(world, sender_oid) {
        let detail = format!("object {sender_oid} {what}");
        report_refused(world, client_id, "item-link", &detail);
    }
}

fn find_char(chars: &[char], needle: char, from: usize) -> Option<usize> {
    chars[from.min(chars.len())..]
        .iter()
        .position(|&c| c == needle)
        .map(|i| i + from)
}

fn find_str(chars: &[char], needle: &str, from: usize) -> Option<usize> {
    let needle: Vec<char> = needle.chars().collect();
    if needle.is_empty() || chars.len() < needle.len() {
        return None;
    }
    (from..=chars.len() - needle.len()).find(|&i| chars[i..i + needle.len()] == needle[..])
}

pub(crate) fn handle_request_item_link(world: &World, client_id: u32, body: &[u8]) {
    let Some((_, object_id)) = helpers::player_and_fields::<i32>(world, client_id, body) else {
        return;
    };
    // Only published items are answered, so a client cannot read inventories by
    // guessing ids.
    if !world.published_items.contains_key(&object_id) {
        return;
    }
    let Some((item, equipped, owner)) = find_published_item(world, object_id) else {
        return;
    };
    let Some(template) = world.data.item_data.get(item.item_id) else {
        return;
    };
    let rows = crate::game_loop::items::conditions::owner_rows(world, owner, [&item]);
    helpers::send_to_client(
        world,
        client_id,
        network::enter_world::ex_rp_item_link(&item, template, equipped, &rows),
    );
}

fn find_published_item(world: &World, object_id: i32) -> Option<(ItemInstance, bool, i32)> {
    let owners = world
        .in_game_player_oids()
        .chain(world.offline_traders.keys().copied());
    for owner in owners {
        let Some(inv) = world.objects.get_component::<Inventory>(&owner) else {
            continue;
        };
        if let Some(item) = inv.by_object_id(object_id) {
            let equipped = inv.paperdoll_slot_of(object_id).is_some();
            return Some((*item, equipped, owner));
        }
    }
    None
}

pub(crate) fn on_player_leave_world(world: &mut World, player_object_id: i32) {
    world
        .published_items
        .retain(|_, publisher| *publisher != player_object_id);
    let (snooped, listeners) = world
        .objects
        .get_component::<Player>(&player_object_id)
        .map_or_default(|p| (p.snooped.clone(), p.snoop_listeners.clone()));
    for target in snooped {
        if let Some(t) = world.objects.get_component_mut::<Player>(&target) {
            t.snoop_listeners.retain(|&oid| oid != player_object_id);
        }
    }
    for gm in listeners {
        if let Some(g) = world.objects.get_component_mut::<Player>(&gm) {
            g.snooped.retain(|&oid| oid != player_object_id);
        }
    }
}
