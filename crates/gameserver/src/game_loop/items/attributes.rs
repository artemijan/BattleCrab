//! Elemental attributes on items: the worn gear's part of the element stats
//! and the services that add, remove and change attributes.

use crate::model::attributes::ItemElementBase;
use crate::model::components::stats::StatModifiers;
use crate::model::inventory::Inventory;
use crate::world::World;

/// Java reads `AttributeFinalizer` live; the port keeps the gear's part on
/// `StatModifiers`. After the paperdoll or a worn item's attributes change,
/// refold the modifiers when that part moved (an `AttackAttributeAdd` buff
/// elects its element from it). Returns whether it moved.
pub(crate) fn refresh_gear_elements(world: &mut World, oid: i32) -> bool {
    let (Some(inv), Some(mods)) = (
        world.objects.get_component::<Inventory>(&oid),
        world.objects.get_component::<StatModifiers>(&oid),
    ) else {
        return false;
    };
    if ItemElementBase::of(&world.data, inv) == mods.item_elements {
        return false;
    }
    crate::game_loop::stats::context::with_stat_ctx(world, oid, |ctx| ctx.rebuild());
    true
}

// ---------------------------------------------------------------------------
// Attribute stones (`handlers/items/EnchantAttribute`,
// `RequestExEnchantItemAttribute`).
// ---------------------------------------------------------------------------

use crate::data::elemental_attribute_data::{
    ARMOR_BONUS, ARMOR_VALUES, FIRST_WEAPON_BONUS, NEXT_WEAPON_BONUS, WEAPON_VALUES,
};
use crate::data::item_data::kinds::{CrystalType, ItemHandler, ItemKind};
use crate::game_loop::character::inventory;
use crate::game_loop::character::player_info::send_user_info;
use crate::game_loop::helpers::{
    has_item_request, player_of, send_sm_bare_to_client, send_sm_to_client, send_to_client,
};
use crate::game_loop::moderation::punishment;
use crate::model::components::commerce::EnchantItemAttributeRequest;
use crate::model::inventory::{ItemChange, ItemInstance};
use crate::model::stats::Element;
use crate::network::server_packets::{self as sp, SmParam, sm_ids};
use commons::network::PacketReader;

/// The facts a stone or target needs, copied out of the world.
#[derive(Clone, Copy)]
struct Facts {
    item: ItemInstance,
    kind: ItemKind,
    grade: CrystalType,
    elementable: bool,
}

fn facts(world: &World, player: i32, object_id: i32) -> Option<Facts> {
    let item = *world
        .objects
        .get_component::<Inventory>(&player)?
        .by_object_id(object_id)?;
    let t = world.data.item_data.get(item.item_id)?;
    Some(Facts {
        item,
        kind: t.kind,
        grade: t.crystal_type,
        elementable: t.elementable,
    })
}

fn store_mode(world: &World, player: i32) -> bool {
    world
        .objects
        .get_component::<crate::model::Player>(&player)
        .is_some_and(|p| p.store_type != 0)
}

/// After a worn item's attributes moved: refold the stats, then Java's
/// `updateUserInfo()`.
fn refresh(world: &mut World, player: i32) {
    refresh_gear_elements(world, player);
    send_user_info(world, player);
}

/// `EnchantAttribute.onItemUse`: open the stone's window.
pub(crate) fn open_stone(world: &mut World, client_id: u32, player: i32, stone_oid: i32) {
    if world
        .objects
        .has_component::<crate::model::components::combat::Casting>(&player)
    {
        return;
    }
    if has_item_request(world, player) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::ANOTHER_ENCHANTMENT_IS_IN_PROGRESS_PLEASE_COMPLETE_THE_PREVIOUS_TASK_THEN_TRY_AGAIN,
        );
        return;
    }
    world.objects.add_components(
        &player,
        EnchantItemAttributeRequest {
            stone_oid,
            processing: false,
        },
    );
    let Some(stone) = facts(world, player, stone_oid) else {
        return;
    };
    // Java's packet constructor throws for a stone with no element, after the
    // request went in; the request stays, as there.
    let Some(element) = world.data.elemental_items.item_element(stone.item.item_id) else {
        return;
    };
    let level = world
        .data
        .elemental_items
        .max_element_level(stone.item.item_id);
    let items: Vec<i32> = world
        .objects
        .get_component::<Inventory>(&player)
        .map(|inv| {
            inv.items()
                .iter()
                .filter(|it| {
                    world
                        .data
                        .item_data
                        .get(it.item_id)
                        .is_some_and(|t| t.elementable)
                })
                .map(|it| it.object_id)
                .collect()
        })
        .unwrap_or_default();
    send_to_client(
        world,
        client_id,
        sp::ex_choose_inventory_attribute_item(
            stone.item.item_id,
            stone.item.count,
            element,
            level,
            &items,
        ),
    );
}

/// `RequestExEnchantItemAttribute.getLimit`.
fn limit(world: &World, kind: ItemKind, stone_id: i32) -> i32 {
    let Some(stone) = world.data.elemental_items.get(stone_id) else {
        return 0;
    };
    let level = stone.kind.max_level() as usize;
    if kind == ItemKind::Weapon {
        WEAPON_VALUES[level]
    } else {
        ARMOR_VALUES[level]
    }
}

/// `RequestExEnchantItemAttribute.getPowerToAdd`.
fn power_to_add(world: &World, stone_id: i32, old_value: i32, kind: ItemKind) -> i32 {
    let Some(stone) = world.data.elemental_items.get(stone_id) else {
        return 0;
    };
    if stone.power > 0 {
        return stone.power;
    }
    match kind {
        ItemKind::Weapon if old_value == 0 => FIRST_WEAPON_BONUS,
        ItemKind::Weapon => NEXT_WEAPON_BONUS,
        ItemKind::Armor => ARMOR_BONUS,
        ItemKind::Etc => 0,
    }
}

/// The value one more stone would bring the element to, and by how much:
/// Java's clamp to the stone's limit.
fn next_power(world: &World, target: &Facts, stone_id: i32, element: Element) -> (i32, i32, i32) {
    let old = target.item.attributes.get(element).unwrap_or(0);
    let limit = limit(world, target.kind, stone_id);
    let mut add = power_to_add(world, stone_id, old, target.kind);
    let mut new = old + add;
    if new > limit {
        new = limit;
        add = limit - old;
    }
    (old, new, add)
}

/// `RequestExEnchantItemAttribute` (Ex 0x32): the client picked the item
/// (or `-1` to cancel) and how many stones to use.
///
/// Fixed (F102): Java's weapon check for "another element is already on it"
/// compares the element it looked up *by* `elementToAdd` with
/// `elementToAdd`, so it never fires, and a fire weapon took water stones:
/// the stones were spent and the second element sat behind the first, which
/// is the only one a weapon attacks with. A weapon carrying any other element
/// is refused here, as the message says.
pub(crate) fn handle_enchant_item_attribute(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let mut r = PacketReader::new(body);
    let (Some(object_id), Some(requested)) = (r.read_i32(), r.read_i64()) else {
        return;
    };
    let Some(stone_oid) = world
        .objects
        .get_component_mut::<EnchantItemAttributeRequest>(&player)
        .map(|q| {
            q.processing = true;
            q.stone_oid
        })
    else {
        return;
    };
    let close = |world: &mut World| {
        world
            .objects
            .remove_component::<EnchantItemAttributeRequest>(&player);
    };
    let refuse = |world: &mut World, message: i16| {
        world
            .objects
            .remove_component::<EnchantItemAttributeRequest>(&player);
        send_sm_bare_to_client(world, client_id, message);
    };
    if object_id == -1 {
        return refuse(world, sm_ids::ATTRIBUTE_ITEM_USAGE_HAS_BEEN_CANCELLED);
    }
    if store_mode(world, player) {
        return refuse(
            world,
            sm_ids::YOU_CANNOT_ADD_ELEMENTAL_POWER_WHILE_OPERATING_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP,
        );
    }
    // `getActiveRequester() != null`: cancel the trade, drop the request.
    if crate::game_loop::character::requests::active_requester(world, player).is_some() {
        crate::game_loop::commerce::trade::cancel_active_trade(world, player);
        return refuse(world, sm_ids::YOU_CANNOT_DO_THAT_WHILE_TRADING);
    }
    let (Some(target), Some(stone)) = (
        facts(world, player, object_id),
        facts(world, player, stone_oid),
    ) else {
        return refuse(world, sm_ids::ATTRIBUTE_ITEM_USAGE_HAS_BEEN_CANCELLED);
    };
    // Q10579_ContainingTheAttributePower's practice item takes only its own
    // stone.
    if target.item.item_id == 48168 && stone.item.item_id != 48169 {
        return refuse(world, sm_ids::ATTRIBUTE_ITEM_USAGE_HAS_BEEN_CANCELLED);
    }
    if !target.elementable {
        return refuse(
            world,
            sm_ids::ELEMENTAL_POWER_ENHANCER_USAGE_REQUIREMENT_IS_NOT_SUFFICIENT,
        );
    }
    if requested < 1 {
        return close(world);
    }
    // Java's `getItemLocation()` check passes here by construction: the item
    // was found in this player's own inventory or paperdoll.
    let stone_id = stone.item.item_id;
    let count = stone.item.count.min(requested);
    let Some(stone_element) = world.data.elemental_items.item_element(stone_id) else {
        return refuse(world, sm_ids::ATTRIBUTE_ITEM_USAGE_HAS_BEEN_CANCELLED);
    };
    let armor = target.kind == ItemKind::Armor;
    let weapon = target.kind == ItemKind::Weapon;
    // Armor takes the opposite element.
    let element = if armor {
        stone_element.opposite()
    } else {
        stone_element
    };
    let opposite = element.opposite();
    let attrs = target.item.attributes;
    let other_on_weapon = weapon && attrs.iter().any(|(el, _)| el != element);
    let armor_full = armor && attrs.get(element).is_none() && attrs.len() >= 3;
    if other_on_weapon || armor_full {
        return refuse(
            world,
            sm_ids::ANOTHER_ELEMENTAL_POWER_HAS_ALREADY_BEEN_ADDED_THIS_ELEMENTAL_POWER_CANNOT_BE_ADDED,
        );
    }
    if armor && attrs.get(opposite).is_some() {
        close(world);
        punishment::illegal_action(
            world,
            player,
            &format!("Player {player} tried to add oposite attribute to item!"),
        );
        return;
    }
    let (before, _, add) = next_power(world, &target, stone_id, element);
    if add <= 0 {
        return refuse(world, sm_ids::ATTRIBUTE_ITEM_USAGE_HAS_BEEN_CANCELLED);
    }

    let (mut used, mut successes, mut failures) = (0i64, 0, 0);
    for _ in 0..count {
        // `addElement`: re-read the item each stone.
        let Some(now) = facts(world, player, object_id) else {
            break;
        };
        let (_, new, add) = next_power(world, &now, stone_id, element);
        if add <= 0 {
            send_sm_bare_to_client(
                world,
                client_id,
                sm_ids::ATTRIBUTE_ITEM_USAGE_HAS_BEEN_CANCELLED,
            );
            close(world);
            break;
        }
        let chance = world.data.elemental_items.chance(
            &world.cfg.attribute_system,
            target.grade,
            weapon,
            stone_id,
        );
        let success = chance.is_none_or(|c| world.roll(100) < c);
        used += 1;
        if success {
            successes += 1;
            if let Some(a) = world
                .objects
                .get_component_mut::<Inventory>(&player)
                .and_then(|inv| inv.attributes_mut(object_id))
            {
                a.set(element, new);
            }
        } else {
            failures += 1;
        }
    }
    crate::game_loop::items::destroy_with_message(world, client_id, player, stone_oid, used);

    let after = facts(world, player, object_id)
        .and_then(|f| f.item.attributes.get(element))
        .unwrap_or(0);
    let real = if armor { opposite } else { element };
    let mut changes = Vec::new();
    if successes > 0 {
        let enchant = target.item.enchant_level;
        let mut params = Vec::new();
        let id = match (enchant == 0, armor) {
            (true, true) => {
                sm_ids::THE_S2_S_ATTRIBUTE_WAS_SUCCESSFULLY_BESTOWED_ON_S1_AND_RESISTANCE_TO_S3_WAS_INCREASED
            }
            (true, false) => sm_ids::S2_ELEMENTAL_POWER_HAS_BEEN_ADDED_SUCCESSFULLY_TO_S1,
            (false, true) => {
                sm_ids::THE_S3_S_ATTRIBUTE_WAS_SUCCESSFULLY_BESTOWED_ON_S1_S2_AND_RESISTANCE_TO_S4_WAS_INCREASED
            }
            (false, false) => sm_ids::S3_ELEMENTAL_POWER_HAS_BEEN_ADDED_SUCCESSFULLY_TO_S1_S2,
        };
        if enchant != 0 {
            params.push(SmParam::Int(enchant));
        }
        params.push(SmParam::ItemName(target.item.item_id));
        params.push(SmParam::ElementName(real.index() as i32));
        if armor {
            params.push(SmParam::ElementName(real.opposite().index() as i32));
        }
        send_sm_to_client(world, client_id, id, &params);
        changes.extend(inventory::modified_changes(world, player, &[object_id]));
    } else {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_HAVE_FAILED_TO_ADD_ELEMENTAL_POWER,
        );
    }
    let result = if successes == 0 { 2 } else { 0 };
    match facts(world, player, stone_oid) {
        Some(left) => changes.push(ItemChange::Modified(left.item)),
        None => changes.push(ItemChange::Removed(ItemInstance {
            count: 0,
            ..stone.item
        })),
    }
    close(world);
    send_to_client(
        world,
        client_id,
        sp::ex_attribute_enchant_result(
            result, weapon, element, before, after, successes, failures,
        ),
    );
    refresh(world, player);
    inventory::send_inventory_update(world, player, changes);
    if successes > 0 {
        crate::game_loop::quests::notify_item_improved(
            world,
            client_id,
            player,
            target.item.item_id,
        );
    }
}

// ---------------------------------------------------------------------------
// Removal (`ReleaseAttribute`, `RequestExRemoveItemAttribute`).
// ---------------------------------------------------------------------------

/// `RequestExRemoveItemAttribute.getPrice`: by grade, a weapon dearer than
/// anything else; below S it is free (Java's field stays 0).
fn removal_price(grade: CrystalType, weapon: bool) -> i64 {
    let (w, a) = match grade {
        CrystalType::S => (50_000, 40_000),
        CrystalType::S80 => (100_000, 80_000),
        CrystalType::S84 => (200_000, 160_000),
        CrystalType::R => (400_000, 320_000),
        CrystalType::R95 => (800_000, 640_000),
        CrystalType::R99 => (3_200_000, 2_560_000),
        _ => (0, 0),
    };
    if weapon { w } else { a }
}

/// The `ReleaseAttribute` NPC bypass: `ExShowBaseAttributeCancelWindow`,
/// every item with an attribute and what removing one costs.
///
/// Fixed (F97): Java's window has its own price table covering only S, S80
/// and S84, kept in a field, so an R-grade row showed the price of the row
/// before it (or 0). The window now quotes what the removal charges.
pub(crate) fn show_cancel_window(world: &World, client_id: u32, player: i32) {
    let Some(inv) = world.objects.get_component::<Inventory>(&player) else {
        return;
    };
    let rows: Vec<(i32, i64)> = inv
        .items()
        .iter()
        .filter(|it| !it.attributes.is_empty())
        .map(|it| {
            let (grade, weapon) = world
                .data
                .item_data
                .get(it.item_id)
                .map_or((CrystalType::None, false), |t| {
                    (t.crystal_type, t.kind == ItemKind::Weapon)
                });
            (it.object_id, removal_price(grade, weapon))
        })
        .collect();
    send_to_client(
        world,
        client_id,
        sp::ex_show_base_attribute_cancel_window(&rows),
    );
}

/// `RequestExRemoveItemAttribute` (Ex 0x23): pay and strip one element.
///
/// Fixed (F98): Java's weapon messages carry no element, though both read
/// one; the removed element is added.
pub(crate) fn handle_remove_item_attribute(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let mut r = PacketReader::new(body);
    let (Some(object_id), Some(element_id)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    // Java narrows the int to a byte first.
    let element_id = i32::from(element_id as i8);
    let Some(target) = facts(world, player, object_id) else {
        return;
    };
    let Some(element) = Element::from_index(element_id) else {
        return;
    };
    if target.item.attributes.get(element).is_none() {
        return;
    }
    let weapon = target.kind == ItemKind::Weapon;
    if !inventory::reduce_adena(
        world,
        client_id,
        player,
        removal_price(target.grade, weapon),
    ) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_DO_NOT_HAVE_ENOUGH_FUNDS_TO_CANCEL_THIS_ATTRIBUTE,
        );
        return;
    }
    if let Some(a) = world
        .objects
        .get_component_mut::<Inventory>(&player)
        .and_then(|inv| inv.attributes_mut(object_id))
    {
        a.remove(element);
    }
    refresh(world, player);
    let changes = inventory::modified_changes(world, player, &[object_id]);
    inventory::send_inventory_update(world, player, changes);
    let armor = target.kind == ItemKind::Armor;
    let real = if armor { element.opposite() } else { element };
    let enchant = target.item.enchant_level;
    let id = match (enchant > 0, armor) {
        (true, true) => sm_ids::S1_S2_S_S3_ATTRIBUTE_WAS_REMOVED_SO_RESISTANCE_TO_S4_WAS_DECREASED,
        (true, false) => sm_ids::S1_S2_S_S3_ATTRIBUTE_HAS_BEEN_REMOVED,
        (false, true) => sm_ids::S1_S_S2_ATTRIBUTE_WAS_REMOVED_AND_RESISTANCE_TO_S3_WAS_DECREASED,
        (false, false) => sm_ids::S1_S_S2_ATTRIBUTE_HAS_BEEN_REMOVED,
    };
    let mut params = Vec::new();
    if enchant > 0 {
        params.push(SmParam::Int(enchant));
    }
    params.push(SmParam::ItemName(target.item.item_id));
    params.push(SmParam::ElementName(real.index() as i32));
    if armor {
        params.push(SmParam::ElementName(real.opposite().index() as i32));
    }
    send_sm_to_client(world, client_id, id, &params);
    send_to_client(
        world,
        client_id,
        sp::ex_base_attribute_cancel_result(object_id, element_id),
    );
}

// ---------------------------------------------------------------------------
// The attribute-change crystal (`handlers/items/ChangeAttributeCrystal`, the
// `attributechange` packets).
// ---------------------------------------------------------------------------

/// The weapons a change crystal of this grade may work on: weapons carrying
/// their own attribute, of the crystal's `getCrystalTypePlus`.
fn changeable(world: &World, player: i32, plus: CrystalType) -> Vec<(ItemInstance, bool)> {
    let Some(inv) = world.objects.get_component::<Inventory>(&player) else {
        return Vec::new();
    };
    inv.items()
        .iter()
        .filter(|it| !it.attributes.is_empty())
        .filter(|it| {
            world
                .data
                .item_data
                .get(it.item_id)
                .is_some_and(|t| t.kind == ItemKind::Weapon && t.crystal_type.plus() == plus)
        })
        .map(|it| (*it, inv.paperdoll_slot_of(it.object_id).is_some()))
        .collect()
}

/// `ChangeAttributeCrystal.onItemUse`: list the weapons, as type 1 then 0.
pub(crate) fn open_change_crystal(
    world: &mut World,
    client_id: u32,
    player: i32,
    crystal_oid: i32,
) {
    if store_mode(world, player) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_CHANGE_AN_ATTRIBUTE_WHILE_USING_A_PRIVATE_STORE_OR_WORKSHOP,
        );
        return;
    }
    let Some(crystal) = facts(world, player, crystal_oid) else {
        return;
    };
    let list = changeable(world, player, crystal.grade.plus());
    if list.is_empty() {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THE_ITEM_FOR_CHANGING_AN_ATTRIBUTE_DOES_NOT_EXIST,
        );
        return;
    }
    let rows: Vec<_> = list
        .iter()
        .filter_map(|(it, equipped)| {
            world
                .data
                .item_data
                .get(it.item_id)
                .map(|t| (*it, t, *equipped))
        })
        .collect();
    let unavailable = crate::game_loop::items::conditions::unavailable_items(
        world,
        player,
        rows.iter().map(|(it, ..)| it),
    );
    for kind in [1, 0] {
        send_to_client(
            world,
            client_id,
            sp::ex_change_attribute_item_list(kind, crystal.item.item_id, &rows, &unavailable),
        );
    }
}

/// `SendChangeAttributeTargetItem` (Ex 0xB0): the elements the weapon may
/// change to.
///
/// Fixed (F100): Java never set the packet's item object id and always sent
/// 0; the weapon's id is sent.
pub(crate) fn handle_send_change_attribute_target_item(
    world: &mut World,
    client_id: u32,
    body: &[u8],
) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let mut r = PacketReader::new(body);
    let (Some(crystal_id), Some(object_id)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let current = facts(world, player, object_id)
        .filter(|f| f.kind == ItemKind::Weapon)
        .and_then(|f| {
            let t = world.data.item_data.get(f.item.item_id)?;
            Some(crate::model::attributes::attack_attribute(&f.item, t).map(|(el, _)| el))
        });
    let Some(current) = current else {
        send_to_client(world, client_id, sp::action_failed());
        return;
    };
    let mask = Element::ALL
        .iter()
        .filter(|el| Some(**el) != current)
        .fold(0, |m, el| m | (1 << el.index()));
    send_to_client(
        world,
        client_id,
        sp::ex_change_attribute_info(crystal_id, mask, object_id),
    );
}

/// `RequestChangeAttributeItem` (Ex 0xB1): spend the crystal, move the
/// weapon's attack attribute to the new element at the same power.
///
/// Fixed (F99): Java destroyed one of *any* item id the client named and
/// only then looked at the weapon, so a forged packet spent an unrelated item
/// and then threw on a weapon without an attribute. Everything is checked
/// first: the crystal is a change crystal of the weapon's grade, the weapon
/// carries an attribute of its own, and the new element is real and new.
pub(crate) fn handle_change_attribute_item(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let mut r = PacketReader::new(body);
    let (Some(crystal_id), Some(object_id), Some(new_id)) =
        (r.read_i32(), r.read_i32(), r.read_i32())
    else {
        return;
    };
    let fail = |world: &World| send_to_client(world, client_id, sp::ex_change_attribute_fail());
    if inventory::count_of(world, player, crystal_id) < 1 {
        send_sm_bare_to_client(world, client_id, sm_ids::INCORRECT_ITEM_COUNT_2);
        fail(world);
        punishment::illegal_action(
            world,
            player,
            &format!(
                "Player {player} tried to change attribute without an attribute change crystal."
            ),
        );
        return;
    }
    let crystal_plus = world
        .data
        .item_data
        .get(crystal_id)
        .filter(|t| t.handler == ItemHandler::ChangeAttributeCrystal)
        .map(|t| t.crystal_type.plus());
    let Some(target) = facts(world, player, object_id) else {
        return fail(world);
    };
    let current = world
        .data
        .item_data
        .get(target.item.item_id)
        .and_then(|t| crate::model::attributes::attack_attribute(&target.item, t));
    let new = Element::from_index(new_id);
    let valid = crystal_plus == Some(target.grade.plus())
        && target.kind == ItemKind::Weapon
        && !target.item.attributes.is_empty();
    let (Some((old, value)), Some(new), true) = (current, new, valid) else {
        return fail(world);
    };
    if new == old {
        return fail(world);
    }
    let taken = world
        .objects
        .get_component_mut::<Inventory>(&player)
        .map(|inv| inv.remove_item(crystal_id, 1))
        .unwrap_or_default();
    if let Some(a) = world
        .objects
        .get_component_mut::<Inventory>(&player)
        .and_then(|inv| inv.attributes_mut(object_id))
    {
        a.clear();
        a.set(new, value);
    }
    send_sm_to_client(
        world,
        client_id,
        sm_ids::S1_S_S2_ATTRIBUTE_HAS_SUCCESSFULLY_CHANGED_TO_S3_ATTRIBUTE,
        &[
            SmParam::ItemName(target.item.item_id),
            SmParam::ElementName(old.index() as i32),
            SmParam::ElementName(new.index() as i32),
        ],
    );
    let mut changes = inventory::modified_changes(world, player, &[object_id]);
    changes.extend(taken);
    inventory::send_inventory_update(world, player, changes);
    refresh_gear_elements(world, player);
    crate::game_loop::character::player_info::broadcast_user_info(world, player);
    send_to_client(world, client_id, sp::ex_change_attribute_ok());
}

/// `RequestChangeAttributeCancel` (Ex 0xB2).
pub(crate) fn handle_change_attribute_cancel(world: &mut World, client_id: u32) {
    if player_of(world, client_id).is_some() {
        send_to_client(world, client_id, sp::ex_change_attribute_fail());
    }
}
