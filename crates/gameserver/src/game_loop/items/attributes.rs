use crate::game_loop::commerce::private_store::in_store_mode;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::attributes::ItemElementBase;
use data::model::components::stats::StatModifiers;
use data::model::inventory::Inventory;

/// Call after the paperdoll or a worn item's attributes change. Returns whether
/// the gear's part moved.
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
    crate::game_loop::stats::context::with_stat_ctx(world, oid, |ctx| {
        ctx.rebuild();
    });
    true
}

use crate::game_loop::character::inventory;
use crate::game_loop::character::player_info::send_user_info;
use crate::game_loop::helpers::{
    player_and_fields, player_and_ints, player_of, send_sm_bare_to_client, send_sm_to_client,
    send_to_client,
};
use crate::game_loop::moderation::punishment;
use crate::game_loop::quests::{self, ItemEvent};
use data::elemental_attribute_data::{
    ARMOR_BONUS, ARMOR_VALUES, FIRST_WEAPON_BONUS, NEXT_WEAPON_BONUS, WEAPON_VALUES,
};
use data::item_data::kinds::{CrystalType, ItemHandler, ItemKind};
use data::model::components::commerce::EnchantItemAttributeRequest;
use data::model::inventory::{ItemChange, ItemInstance};
use data::model::stats::Element;
use network::server_packets::{self as sp, SmParam, sm_ids};

#[derive(Clone, Copy)]
struct Facts {
    item: ItemInstance,
    kind: ItemKind,
    grade: CrystalType,
    elementable: bool,
}

fn facts(world: &World, player: i32, object_id: i32) -> Option<Facts> {
    let item = inventory::item_copy(world, player, object_id)?;
    let t = world.data.item_data.get(item.item_id)?;
    Some(Facts {
        item,
        kind: t.kind,
        grade: t.crystal_type,
        elementable: t.elementable,
    })
}

fn refresh(world: &mut World, player: i32) {
    refresh_gear_elements(world, player);
    send_user_info(world, player);
}

pub(crate) fn open_stone(world: &mut World, client_id: u32, player: i32, stone_oid: i32) {
    if super::enchant::is_busy(world, client_id, player) {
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
    // A stone with no element fails here but leaves the request in place.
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
        .map_or_default(|inv| {
            inv.items()
                .iter()
                .filter(|it| world.item_is(it.item_id, |t| t.elementable))
                .map(|it| it.object_id)
                .collect()
        });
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

fn limit(world: &World, kind: ItemKind, stone_id: i32) -> i32 {
    let Some(stone) = world.data.elemental_items.get(stone_id) else {
        return 0;
    };
    let level = stone.kind.max_level().to_usize();
    if kind == ItemKind::Weapon {
        WEAPON_VALUES[level]
    } else {
        ARMOR_VALUES[level]
    }
}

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

fn push_item_and_elements(params: &mut Vec<SmParam>, item_id: i32, element: Element, armor: bool) {
    params.push(SmParam::ItemName(item_id));
    params.push(SmParam::ElementName(element.index().to_i32()));
    if armor {
        params.push(SmParam::ElementName(element.opposite().index().to_i32()));
    }
}

/// `-1` cancels. A weapon with another element is refused: the second one would
/// sit unused behind the first.
pub(crate) fn handle_enchant_item_attribute(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, (object_id, requested))) =
        player_and_fields::<(i32, i64)>(world, client_id, body)
    else {
        return;
    };
    let Some(stone_object) = world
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
    if in_store_mode(world, player) {
        return refuse(
            world,
            sm_ids::YOU_CANNOT_ADD_ELEMENTAL_POWER_WHILE_OPERATING_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP,
        );
    }
    if crate::game_loop::character::requests::active_requester(world, player).is_some() {
        crate::game_loop::commerce::trade::cancel_active_trade(world, player);
        return refuse(world, sm_ids::YOU_CANNOT_DO_THAT_WHILE_TRADING);
    }
    let (Some(target), Some(stone)) = (
        facts(world, player, object_id),
        facts(world, player, stone_object),
    ) else {
        return refuse(world, sm_ids::ATTRIBUTE_ITEM_USAGE_HAS_BEEN_CANCELLED);
    };
    // Q10579's practice item takes only its own stone.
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
    crate::game_loop::items::destroy_with_message(world, client_id, player, stone_object, used);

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
        push_item_and_elements(&mut params, target.item.item_id, real, armor);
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
    match facts(world, player, stone_object) {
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
    inventory::send_inventory_update(world, player, &changes);
    if successes > 0 {
        quests::notify_item_event(
            world,
            client_id,
            player,
            target.item.item_id,
            ItemEvent::Improved,
        );
    }
}

/// Free below S grade.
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

pub(crate) fn handle_remove_item_attribute(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, [object_id, element_id])) = player_and_ints(world, client_id, body) else {
        return;
    };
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
    inventory::send_inventory_update(world, player, &changes);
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
    push_item_and_elements(&mut params, target.item.item_id, real, armor);
    send_sm_to_client(world, client_id, id, &params);
    send_to_client(
        world,
        client_id,
        sp::ex_base_attribute_cancel_result(object_id, element_id),
    );
}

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

pub(crate) fn open_change_crystal(
    world: &mut World,
    client_id: u32,
    player: i32,
    crystal_oid: i32,
) {
    if in_store_mode(world, player) {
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
    let unavailable = crate::game_loop::items::conditions::owner_rows(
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

pub(crate) fn handle_send_change_attribute_target_item(
    world: &mut World,
    client_id: u32,
    body: &[u8],
) {
    let Some((player, [crystal_id, object_id])) = player_and_ints(world, client_id, body) else {
        return;
    };
    let current = facts(world, player, object_id)
        .filter(|f| f.kind == ItemKind::Weapon)
        .and_then(|f| {
            let t = world.data.item_data.get(f.item.item_id)?;
            Some(data::model::attributes::attack_attribute(&f.item, t).map(|(el, _)| el))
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

/// Check everything before destroying the crystal: the item id is client-named
/// and a later failure must not spend it.
pub(crate) fn handle_change_attribute_item(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, [crystal_id, object_id, new_id])) = player_and_ints(world, client_id, body)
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
        .and_then(|t| data::model::attributes::attack_attribute(&target.item, t));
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
        .map_or_default(|inv| inv.remove_item(crystal_id, 1));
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
            SmParam::ElementName(old.index().to_i32()),
            SmParam::ElementName(new.index().to_i32()),
        ],
    );
    let mut changes = inventory::modified_changes(world, player, &[object_id]);
    changes.extend(taken);
    inventory::send_inventory_update(world, player, &changes);
    refresh_gear_elements(world, player);
    crate::game_loop::character::player_info::broadcast_user_info(world, player);
    send_to_client(world, client_id, sp::ex_change_attribute_ok());
}

pub(crate) fn handle_change_attribute_cancel(world: &mut World, client_id: u32) {
    if player_of(world, client_id).is_some() {
        send_to_client(world, client_id, sp::ex_change_attribute_fail());
    }
}
