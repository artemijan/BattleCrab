//! The shift-click item link pair `RequestExRqItemLink`/`ExRpItemLink`:
//! parsing links out of chat and publishing the linked items.

use super::ITEM_LINK_MARKER;
use crate::game_loop::helpers;
use crate::game_loop::session::ClientSession;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::inventory::{Inventory, ItemInstance};

/// Java `Say2.parseAndPublishItem`. Walk every `\x08 … ID=<objectId> … \x08`
/// span in the line, check the speaker really owns that inventory item, and
/// *publish* it — Java sets `Item._published`, the one flag
/// `RequestExRqItemLink` consults before answering a reader's click. Returns
/// false exactly where Java does (an id the speaker does not own, an
/// unparseable id, a link with no closing marker); the caller then drops the
/// whole line, as Java does.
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
        // Java `_text.indexOf("ID=", pos1)`: the object id is the only field
        // the server reads out of the markup — everything else (Type, Color,
        // Underline, Title) is client-side decoration.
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
            if let Some(client_id) = crate::game_loop::helpers::client_for_player(world, sender_oid)
            {
                crate::game_loop::client::dispatch::report_refused(
                    world,
                    client_id,
                    "item-link",
                    &format!(
                        "object {sender_oid} tried to publish item {object_id} it does not own"
                    ),
                );
            }
            return false;
        }
        publish.push(object_id);

        // Java `pos1 = _text.indexOf(8, pos) + 1` with `pos1 == 0` — i.e. no
        // closing marker — logged as an invalid publish message and dropped.
        let Some(close) = find_char(&chars, ITEM_LINK_MARKER, pos) else {
            if let Some(client_id) = crate::game_loop::helpers::client_for_player(world, sender_oid)
            {
                crate::game_loop::client::dispatch::report_refused(
                    world,
                    client_id,
                    "item-link",
                    &format!("object {sender_oid} sent an item link with no closing marker"),
                );
            }
            return false;
        };
        cursor = close + 1;
    }

    for object_id in publish {
        world.published_items.insert(object_id, sender_oid);
    }
    true
}

/// `chars[from..].position(needle)`, in `char` units — the port of Java's
/// `String.indexOf(int, int)` on a UTF-16 string. Working in chars rather than
/// bytes keeps the offsets valid for non-ASCII item names in the link title.
fn find_char(chars: &[char], needle: char, from: usize) -> Option<usize> {
    chars[from.min(chars.len())..]
        .iter()
        .position(|&c| c == needle)
        .map(|i| i + from)
}

/// Java's `String.indexOf(String, int)`, in `char` units.
fn find_str(chars: &[char], needle: &str, from: usize) -> Option<usize> {
    let needle: Vec<char> = needle.chars().collect();
    if needle.is_empty() || chars.len() < needle.len() {
        return None;
    }
    (from..=chars.len() - needle.len()).find(|&i| chars[i..i + needle.len()] == needle[..])
}

/// Java `RequestExRqItemLink` (ex `0x1E`): a reader clicked the link in the
/// chat line, so the client asks for the item behind that object id. Java
/// answers `ExRpItemLink` — the same item row `ItemList` writes — for any
/// *published* item; with no answer the client has nothing to show and the
/// link stays a bare "?".
pub(crate) fn handle_request_item_link(world: &World, client_id: u32, body: &[u8]) {
    if !matches!(
        world.clients.get(&client_id),
        Some(ClientSession::InGame(_))
    ) {
        return;
    }
    let Some(object_id) = commons::network::PacketReader::new(body).read_i32() else {
        return;
    };
    // Java's `item.isPublished()` gate: an object id that was never shift-
    // clicked into a chat line is not answered, so a client cannot fish for
    // the contents of someone's inventory by guessing ids.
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

/// Java `World.findObject(objectId)` narrowed to items: the published item is
/// looked up live, so the reader sees its *current* state (enchant, count) and
/// the link keeps working after a trade. Only inventories of loaded players
/// are searched — an item whose owner logged off is gone from the world in
/// Java too, and its `_published` flag died with the `Item` instance.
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

/// The publish flags of a leaving player's items die with them, as Java's
/// per-`Item` `_published` does when the instance is dropped at logout.
pub(crate) fn on_player_leave_world(world: &mut World, player_object_id: i32) {
    world
        .published_items
        .retain(|_, publisher| *publisher != player_object_id);
    // `Player.deleteMe`: `removeSnooper(this)` on everyone this GM snoops and
    // `removeSnooped(this)` on every GM snooping this player, so a GM who
    // comes back is not still listening, and nobody keeps listening to a
    // character who left.
    let (snooped, listeners) = world
        .objects
        .get_component::<Player>(&player_object_id)
        .map(|p| (p.snooped.clone(), p.snoop_listeners.clone()))
        .unwrap_or_default();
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

// ---------------------------------------------------------------------------
// `Custom/*.ini` voiced commands (G33 audit)
// ---------------------------------------------------------------------------
