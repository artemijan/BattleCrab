//! The Transmog collection (`custom/Transmog/Transmog.java`'s listeners):
//! every weapon or armor a player gets is remembered, by body part, as a look
//! the Transmog NPC ([`crate::scripts::transmog`]) can put on the item worn
//! in that slot.
//!
//! The listeners are registered only with `Transmog.ini`'s `TransmogEnabled`
//! (False on this dist); the collection lives in [`World::transmogs`] while
//! the player is online and in `character_transmogs` otherwise, under the
//! character id or, with `TransmogShareAccount`, the account.
//!
//! # Java quirks kept
//!
//! - A collection is written back at logout only, and only added to: an
//!   unclean shutdown loses the session's new looks.
//! - With `TransmogShareAccount` flipped, the rows saved under the other
//!   owner are not read.
//! - The look kept is the template's `displayId`, which this dist sets on no
//!   equipable item, so it is the item id.

use std::collections::BTreeMap;

use crate::data::item_data::kinds::ItemKind;
use crate::data::item_data::{SLOT_HAIRALL, SLOT_R_HAND};
use crate::world::World;

/// `onPlayerLogin`: the collection built from the loaded rows of the owner
/// the config names, each look under its template's body part; templates
/// gone from the data are skipped, and an empty collection is not kept.
pub(crate) fn on_enter_world(world: &mut World, object_id: i32, rows: &[(bool, i32)]) {
    if !world.cfg.transmog.enabled {
        return;
    }
    let by_account = world.cfg.transmog.share_account;
    let mut collection: BTreeMap<i64, std::collections::BTreeSet<i32>> = BTreeMap::new();
    for &(_, item_id) in rows.iter().filter(|(account, _)| *account == by_account) {
        if let Some(t) = world.data.item_data.get(item_id) {
            collection.entry(t.body_part).or_default().insert(item_id);
        }
    }
    if !collection.is_empty() {
        world.transmogs.insert(object_id, collection);
    }
}

/// `onPlayerLogout`: every look written under the owner (`REPLACE INTO`, so
/// the rows already there stay), and the collection dropped.
pub(crate) fn on_leave_world(world: &mut World, object_id: i32) {
    if !world.cfg.transmog.enabled {
        return;
    }
    let collection = world.transmogs.remove(&object_id).unwrap_or_default();
    let Some(owner) = owner(world, object_id) else {
        return;
    };
    let item_ids: Vec<i32> = collection.into_values().flatten().collect();
    if !item_ids.is_empty() {
        let _ = world
            .db
            .send(crate::db::DbCommand::StoreTransmogs { owner, item_ids });
    }
}

/// `TRANSMOG_SHARE_ACCOUNT ? player.getAccountName() : objectId`.
fn owner(world: &World, object_id: i32) -> Option<String> {
    let player = world
        .objects
        .get_component::<crate::model::Player>(&object_id)?;
    Some(if world.cfg.transmog.share_account {
        player.account.clone()
    } else {
        object_id.to_string()
    })
}

/// `onPlayerItemAdd`: a weapon or armor whose body part lies between
/// `R_HAND` and `HAIRALL`, not for NPCs and not banned, joins the collection
/// under that body part; a new look is whispered by "[Transmog]".
pub(crate) fn item_added(world: &mut World, object_id: i32, item_id: i32) {
    if !world.cfg.transmog.enabled {
        return;
    }
    let Some(t) = world.data.item_data.get(item_id) else {
        return;
    };
    if t.kind == ItemKind::Etc || t.for_npc {
        return;
    }
    if t.body_part < SLOT_R_HAND || t.body_part > SLOT_HAIRALL {
        return;
    }
    if world.cfg.transmog.banned_item_ids.contains(&item_id) {
        return;
    }
    let (body_part, name) = (t.body_part, t.name.clone());
    let added = world
        .transmogs
        .entry(object_id)
        .or_default()
        .entry(body_part)
        .or_default()
        .insert(item_id);
    if added {
        crate::game_loop::helpers::send_to_player(
            world,
            object_id,
            crate::network::server_packets::creature_say(
                0,
                crate::enums::ChatType::Whisper,
                "[Transmog]",
                &format!("{name} has been added to your appearance collection."),
                None,
                None,
            ),
        );
    }
}

/// The looks collected for `body_part`, in item-id order.
pub(crate) fn collection(world: &World, object_id: i32, body_part: i64) -> Vec<i32> {
    world
        .transmogs
        .get(&object_id)
        .and_then(|c| c.get(&body_part))
        .map(|ids| ids.iter().copied().collect())
        .unwrap_or_default()
}
