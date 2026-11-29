//! The attribute requests: `RequestExRemoveItemAttribute` (0xD0:0x23) and the
//! `ReleaseAttribute` bypass window it answers, `RequestExEnchantItemAttribute`
//! (0xD0:0x32), and the attribute change group `SendChangeAttributeTargetItem`
//! (0xD0:0xB3), `RequestChangeAttributeItem` (0xD0:0xB4) and
//! `RequestChangeAttributeCancel` (0xD0:0xB5).
//!
//! No html in the dist emits `ReleaseAttribute`, so bypass validation drops
//! it and the window cannot open. The cancel request still arrives from any
//! client that sends it.
//!
//! As Java writes them:
//! - The cancel window and the cancel itself price the same item differently.
//!   The window prices S, S80 and S84 only and keeps its last price for
//!   every other grade, so an item listed after an S item shows the S price.
//!   The cancel prices S to R99 and charges 0 for every other grade.
//! - The cancel reads the attribute id as an int cut to a byte.
//! - The cancel's message for an unenchanted weapon names only the item, and
//!   the one for an enchanted armor names the removed element twice.
//! - The change destroys one of whatever item id the client names before it
//!   checks anything. It then throws if the item is gone or has no attack
//!   attribute. The update names the item and the consumed id's remaining
//!   instances, so a used-up last crystal is never shown leaving.
//! - A change to an id outside 0..5 is Java's `findByClientId` miss: Java
//!   stores a holder with no type, which breaks every later read of the
//!   item. Here the item is just left cleared.
//! - `RequestExEnchantItemAttribute` needs the request the `EnchantAttribute`
//!   item handler opens, and no item in the dist uses that handler, so it
//!   always returns at once.

use commons::network::PacketReader;

use crate::data::item_data::ADENA_ID;
use crate::data::item_data::kinds::{CrystalType, ItemKind};
use crate::game_loop::character::{inventory, player_info};
use crate::game_loop::helpers;
use crate::model::inventory::Inventory;
use crate::model::stats::Element;
use crate::network::server_packets::{self, SmParam, sm_ids};
use crate::world::World;

/// `AttributeType.getOpposite`: Fire/Water, Wind/Earth, Holy/Dark.
fn opposite(element: Element) -> Element {
    let i = element.index();
    Element::ALL[if i.is_multiple_of(2) { i + 1 } else { i - 1 }]
}

/// `AttributeType.findByClientId` over the six elements.
fn element_by_client_id(id: i32) -> Option<Element> {
    usize::try_from(id)
        .ok()
        .and_then(|i| Element::ALL.get(i).copied())
}

/// `RequestExRemoveItemAttribute.getPrice`.
fn cancel_price(crystal: CrystalType, weapon: bool) -> i64 {
    let (weapon_price, armor_price) = match crystal {
        CrystalType::S => (50_000, 40_000),
        CrystalType::S80 => (100_000, 80_000),
        CrystalType::S84 => (200_000, 160_000),
        CrystalType::R => (400_000, 320_000),
        CrystalType::R95 => (800_000, 640_000),
        CrystalType::R99 => (3_200_000, 2_560_000),
        _ => return 0,
    };
    if weapon { weapon_price } else { armor_price }
}

/// The `ReleaseAttribute` bypass: `ExShowBaseAttributeCancelWindow` with
/// every item that holds an attribute of its own, in inventory order.
pub(crate) fn show_cancel_window(world: &World, client_id: u32, player: i32) {
    let Some(inv) = world.objects.get_component::<Inventory>(&player) else {
        return;
    };
    let mut price = 0;
    let mut items = Vec::new();
    for item in inv.items() {
        if item.elementals.is_empty() {
            continue;
        }
        if let Some(t) = world.data.item_data.get(item.item_id)
            && matches!(
                t.crystal_type,
                CrystalType::S | CrystalType::S80 | CrystalType::S84
            )
        {
            price = cancel_price(t.crystal_type, t.kind == ItemKind::Weapon);
        }
        items.push((item.object_id, price));
    }
    helpers::send_to_client(
        world,
        client_id,
        server_packets::ex_show_base_attribute_cancel_window(&items),
    );
}

/// `RequestExRemoveItemAttribute`: the item's object id and the attribute,
/// for the cancel price in adena.
pub(crate) fn handle_remove_item_attribute(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(object_id), Some(raw)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let attribute = raw as i8;
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(item) = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.by_object_id(object_id).copied())
    else {
        return;
    };
    let Some(element) = element_by_client_id(i32::from(attribute)) else {
        return;
    };
    if item.elementals.get(element).is_none() {
        return;
    }
    let Some(template) = world.data.item_data.get(item.item_id) else {
        return;
    };
    let armor = template.kind == ItemKind::Armor;
    let price = cancel_price(template.crystal_type, template.kind == ItemKind::Weapon);
    if !inventory::destroy_item_by_item_id(world, client_id, player, ADENA_ID, price, true) {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_DO_NOT_HAVE_ENOUGH_FUNDS_TO_CANCEL_THIS_ATTRIBUTE,
        );
        return;
    }
    if let Some(elementals) = world
        .objects
        .get_component_mut::<Inventory>(&player)
        .and_then(|inv| inv.elementals_mut(object_id))
    {
        elementals.remove(element);
    }
    player_info::update_user_info(world, player);
    let changes = inventory::modified_changes(world, player, &[object_id]);
    inventory::send_inventory_update(world, player, changes);
    let real = if armor { opposite(element) } else { element };
    let real_id = real.index() as i32;
    let name = SmParam::ItemName(item.item_id);
    let (message, params) = match (item.enchant_level > 0, armor) {
        (true, true) => (
            sm_ids::S3_POWER_HAS_BEEN_REMOVED_FROM_S1_S2_S4_RESISTANCE_IS_DECREASED,
            vec![
                SmParam::Int(item.enchant_level),
                name,
                SmParam::ElementName(real_id),
                SmParam::ElementName(real_id),
            ],
        ),
        (true, false) => (
            sm_ids::S1_S2_S_S3_ATTRIBUTE_HAS_BEEN_REMOVED,
            vec![
                SmParam::Int(item.enchant_level),
                name,
                SmParam::ElementName(real_id),
            ],
        ),
        (false, true) => (
            sm_ids::S2_POWER_HAS_BEEN_REMOVED_FROM_S1_S3_RESISTANCE_IS_DECREASED,
            vec![
                name,
                SmParam::ElementName(real_id),
                SmParam::ElementName(opposite(real).index() as i32),
            ],
        ),
        (false, false) => (sm_ids::S1_S_S2_ATTRIBUTE_HAS_BEEN_REMOVED, vec![name]),
    };
    helpers::send_sm_to_client(world, client_id, message, &params);
    helpers::send_to_client(
        world,
        client_id,
        server_packets::ex_base_attribute_cancel_result(object_id, attribute),
    );
}

/// `RequestExEnchantItemAttribute`: an object id and a count, for the
/// request the `EnchantAttribute` handler opens. Nothing opens one.
pub(crate) fn handle_enchant_item_attribute(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    if r.read_i32().is_none() || r.read_i64().is_none() {
        return;
    }
    // `getRequest(EnchantItemAttributeRequest.class) == null`.
    let _ = world.player_oid(client_id);
}

/// `SendChangeAttributeTargetItem`: the crystal and the weapon. The answer
/// marks every element but the weapon's current one.
pub(crate) fn handle_change_attribute_target(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(crystal_item_id), Some(object_id)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let current = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.by_object_id(object_id))
        .and_then(|item| {
            let t = world.data.item_data.get(item.item_id)?;
            (t.kind == ItemKind::Weapon).then(|| item.attack_attribute(t).map(|(e, _)| e))
        });
    let Some(current) = current else {
        helpers::send_action_failed(world, client_id);
        return;
    };
    let mask = Element::ALL
        .into_iter()
        .filter(|&e| Some(e) != current)
        .fold(0, |m, e| m | (1 << e.index()));
    helpers::send_to_client(
        world,
        client_id,
        server_packets::ex_change_attribute_info(crystal_item_id, mask),
    );
}

/// `RequestChangeAttributeItem`: the crystal, the weapon and the element its
/// attack attribute moves to, at the same value.
pub(crate) fn handle_change_attribute(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(consume_id), Some(object_id), Some(new_element)) =
        (r.read_i32(), r.read_i32(), r.read_i32())
    else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    // `getInventory().destroyItemByItemId(FEE, id, 1, …)`: no messages, no
    // update of its own.
    let destroyed = world
        .objects
        .get_component_mut::<Inventory>(&player)
        .is_some_and(|inv| {
            inv.count_of(consume_id) > 0 && !inv.remove_item(consume_id, 1).is_empty()
        });
    if !destroyed {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::INCORRECT_ITEM_COUNT_2);
        helpers::send_to_client(world, client_id, server_packets::ex_change_attribute_fail());
        let name = helpers::player_name_or_empty(world, player);
        crate::game_loop::moderation::punishment::illegal_action(
            world,
            player,
            &format!(
                "Player:{name}[{player}] tried to change attribute without an attribute change crystal."
            ),
        );
        return;
    }
    let Some((item_id, (old, value))) = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.by_object_id(object_id))
        .and_then(|item| {
            let t = world.data.item_data.get(item.item_id)?;
            Some((item.item_id, item.attack_attribute(t)?))
        })
    else {
        return;
    };
    if let Some(elementals) = world
        .objects
        .get_component_mut::<Inventory>(&player)
        .and_then(|inv| inv.elementals_mut(object_id))
    {
        elementals.clear();
        if let Some(element) = element_by_client_id(new_element) {
            elementals.set(element, value);
        }
    }
    helpers::send_sm_to_client(
        world,
        client_id,
        sm_ids::S1_S_S2_ATTRIBUTE_HAS_SUCCESSFULLY_CHANGED_TO_S3_ATTRIBUTE,
        &[
            SmParam::ItemName(item_id),
            SmParam::ElementName(old.index() as i32),
            SmParam::ElementName(new_element),
        ],
    );
    let mut oids = vec![object_id];
    if let Some(inv) = world.objects.get_component::<Inventory>(&player) {
        oids.extend(
            inv.items()
                .iter()
                .filter(|i| i.item_id == consume_id)
                .map(|i| i.object_id),
        );
    }
    let changes = inventory::modified_changes(world, player, &oids);
    inventory::send_inventory_update(world, player, changes);
    player_info::broadcast_user_info(world, player);
    helpers::send_to_client(world, client_id, server_packets::ex_change_attribute_ok());
}

/// `RequestChangeAttributeCancel`.
pub(crate) fn handle_change_attribute_cancel(world: &mut World, client_id: u32) {
    if world.player_oid(client_id).is_none() {
        return;
    }
    helpers::send_to_client(world, client_id, server_packets::ex_change_attribute_fail());
}
