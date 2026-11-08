//! The upgrade windows: `RequestUpgradeSystemResult` (0xD0:0x138) and
//! `ExUpgradeSystemNormalRequest` (0x163). The recipes are
//! `data::equipment_upgrade_data` and `data::equipment_upgrade_normal_data`.
//! Ferris's `UpgradeEquipment` bypass opens the first window
//! (`client::bypass`).
//!
//! The upgrade takes the item at its enchant, the materials and the adena,
//! and gives the result item with the old item's augmentation, attributes,
//! soul crystal options and look. The answer comes half a second later,
//! after a full item list.
//!
//! The normal upgrade takes the item, the materials and the commission,
//! then rolls the recipe's chance for the success items (and the bonus
//! roll for the bonus items) or gives the failure items.
//!
//! Java quirks kept:
//! - The upgrade's attribute carry: a weapon with no attributes of its own
//!   takes the old attack attribute, any other item with none the old
//!   defences. A weapon or armor with its own takes nothing. The old values
//!   are those the old item shows, its template's when it has any.
//! - The soul crystal options move up to fill an empty first slot.
//! - The announce shows the result before its enchant is set.
//! - The normal upgrade destroys the item it was sent, whatever it is: the
//!   check is only that the recipe's item is in the bag, at any enchant.
//! - The normal upgrade always answers success with the window's type as
//!   the upgrade id, even after a failure. A failure with no failure items
//!   gives nothing; every recipe has a failure list, so `FAIL` is never
//!   sent there.
//! - A normal material in the discount list is taken less its discount; a
//!   material not in a non-empty list throws. The dist has no discounts.
//! - A result item that cannot be made throws after everything was taken.
//!
//! SKIP(census):
//! - The upgrade's announce: no dist recipe announces. It is ported.
//! - The look's lifetime (`scheduleVisualLifeTime`): no dist stone has one.
//! - `ExShowUpgradeSystemNormal`: only GameAssistant would send it, and
//!   the call is commented out. The normal request still runs when sent.

use commons::network::PacketReader;

use crate::data::item_data::ADENA_ID;
use crate::data::item_data::kinds::ItemKind;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{player_of, send_to_client};
use crate::model::inventory::{Inventory, ItemInstance};
use crate::model::stats::Element;
use crate::network::server_packets::{self as sp, UpgradeResultItem};
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;

/// `ExItemAnnounce.UPGRADE`.
const ITEM_ANNOUNCE_UPGRADE: u8 = 10;

/// The answer's delay.
const RESULT_DELAY_MS: u64 = 500;

fn item(world: &World, player: i32, object_id: i32) -> Option<ItemInstance> {
    world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.by_object_id(object_id))
        .copied()
}

/// `RequestUpgradeSystemResult` (0x138): `d objectId, d upgradeId`.
pub(crate) fn handle_upgrade(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(object_id), Some(upgrade_id)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let fail = |world: &World| send_to_client(world, client_id, sp::ex_upgrade_system_result(0, 0));
    let Some(old) = item(world, player, object_id) else {
        return fail(world);
    };
    let Some(upgrade) = world.data.equipment_upgrade.get(upgrade_id).cloned() else {
        return fail(world);
    };
    if upgrade
        .materials
        .iter()
        .any(|&(id, count)| inventory::count_of(world, player, id) < count)
    {
        return fail(world);
    }
    if upgrade.adena > 0 && inventory::adena(world, player) < upgrade.adena {
        return fail(world);
    }
    if old.item_id != upgrade.required_item_id || old.enchant_level != upgrade.required_item_enchant
    {
        return fail(world);
    }
    let Some(old_template) = world.data.item_data.get(old.item_id).cloned() else {
        return fail(world);
    };

    inventory::destroy_item_with_message(world, client_id, player, object_id, 1);
    for &(id, count) in &upgrade.materials {
        inventory::destroy_item_by_item_id(world, client_id, player, id, count, true);
    }
    if upgrade.adena > 0 {
        inventory::destroy_item_by_item_id(world, client_id, player, ADENA_ID, upgrade.adena, true);
    }

    let Some(&new_oid) =
        inventory::give_reward(world, client_id, player, upgrade.result_item_id, 1).first()
    else {
        return;
    };
    if upgrade.announce
        && let Some(created) = item(world, player, new_oid)
    {
        let name = crate::game_loop::character::client_settings::announce_name(world, player);
        world.broadcast_to_all_online(&sp::ex_item_announce(
            ITEM_ANNOUNCE_UPGRADE,
            &name,
            created.item_id,
            created.enchant_level,
        ));
    }
    if let Some(template) = world.data.item_data.get(upgrade.result_item_id).cloned()
        && template.is_equipable()
    {
        carry_over(world, player, new_oid, &old, &old_template, &template);
    }
    if upgrade.result_item_enchant > 0
        && let Some(inv) = world.objects.get_component_mut::<Inventory>(&player)
    {
        inv.set_enchant_level(new_oid, upgrade.result_item_enchant);
    }
    world.scheduler.schedule(
        world.tick + ms_to_ticks(RESULT_DELAY_MS),
        ScheduledTask::UpgradeSystemResult {
            player_oid: player,
            object_id: new_oid,
        },
    );
    inventory::send_inventory_item_list(world, player);
}

/// The old item's augmentation, attributes, soul crystal options and look
/// onto the new one.
fn carry_over(
    world: &mut World,
    player: i32,
    new_oid: i32,
    old: &ItemInstance,
    old_template: &crate::data::item_data::template::ItemTemplate,
    template: &crate::data::item_data::template::ItemTemplate,
) {
    let attack = old.attack_attribute(old_template);
    let defences: Vec<(Element, i32)> = Element::ALL
        .into_iter()
        .map(|e| (e, old.defence_attribute(old_template, e)))
        .collect();
    let mut regular = [0; 2];
    for (slot, option) in old
        .ensoul_options
        .iter()
        .copied()
        .filter(|&o| o != 0)
        .enumerate()
    {
        regular[slot] = option;
    }
    let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) else {
        return;
    };
    inv.set_augmentation(
        new_oid,
        old.augment_mineral,
        [
            old.augment_option1,
            old.augment_option2,
            old.augment_option3,
        ],
    );
    if template.attributes.is_empty()
        && let Some(elementals) = inv.elementals_mut(new_oid)
    {
        if template.kind == ItemKind::Weapon {
            if let Some((element, power)) = attack
                && power > 0
            {
                elementals.set(element, power);
            }
        } else {
            for (element, value) in defences {
                if value > 0 {
                    elementals.set(element, value);
                }
            }
        }
    }
    inv.set_ensoul_options(new_oid, regular, old.ensoul_special_option);
    if old.visual_id > 0 {
        inv.set_visual(new_oid, old.visual_id, old.visual_stone_id);
        let _ = world.db.send(crate::db::DbCommand::SetItemVisual {
            object_id: new_oid,
            visual_id: old.visual_id,
            stone_id: old.visual_stone_id,
        });
    }
}

/// The delayed `ExUpgradeSystemResult(objectId, 1)` of [`handle_upgrade`].
pub(crate) fn send_upgrade_result(world: &mut World, player: i32, object_id: i32) {
    if let Some(client_id) = crate::game_loop::helpers::client_for_player(world, player) {
        send_to_client(world, client_id, sp::ex_upgrade_system_result(object_id, 1));
    }
}

/// `ExUpgradeSystemNormalRequest` (0x163): `d objectId, d type, d
/// upgradeId`.
pub(crate) fn handle_normal_upgrade(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(object_id), Some(kind), Some(upgrade_id)) =
        (r.read_i32(), r.read_i32(), r.read_i32())
    else {
        return;
    };
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let fail = |world: &World| {
        send_to_client(world, client_id, sp::ex_upgrade_system_normal_result_fail())
    };
    if item(world, player, object_id).is_none() {
        return fail(world);
    }
    let Some(upgrade) = world
        .data
        .equipment_upgrade_normal
        .get(upgrade_id)
        .filter(|u| u.kind == kind)
        .cloned()
    else {
        return fail(world);
    };
    // `getInitialItem().getId()` throws on a recipe with no item.
    let Some(initial) = upgrade.initial_item else {
        return;
    };
    let held = inventory::count_of(world, player, initial.id);
    if inventory::carried_item(world, player, initial.id).is_none() || held < initial.count {
        return fail(world);
    }
    let mut discounts = Vec::new();
    for material in &upgrade.materials {
        if material.count < 0 {
            fail(world);
            tracing::warn!(
                "ExUpgradeSystemNormalRequest: material -> item -> count in file EquipmentUpgradeNormalData.xml for upgrade id {} cannot be less than 0! Aborting current request!",
                upgrade.id
            );
            return;
        }
        if count_at_enchant(world, player, material.id, material.enchant) < material.count {
            return fail(world);
        }
        if let Some(&(_, off)) = world
            .data
            .equipment_upgrade_normal
            .discount
            .iter()
            .find(|d| d.0 == material.id)
        {
            discounts.push((material.id, off));
        }
    }
    if upgrade.commission > 0 && inventory::adena(world, player) < upgrade.commission {
        return fail(world);
    }

    inventory::destroy_item_with_message(world, client_id, player, object_id, 1);
    for material in &upgrade.materials {
        let off = if discounts.is_empty() {
            0
        } else {
            // `_discount.get(id)` unboxes null for a material not listed.
            let Some(&(_, off)) = discounts.iter().find(|d| d.0 == material.id) else {
                return;
            };
            off
        };
        inventory::destroy_item_by_item_id(
            world,
            client_id,
            player,
            material.id,
            material.count - off,
            true,
        );
    }
    if upgrade.commission > 0 {
        inventory::destroy_item_by_item_id(
            world,
            client_id,
            player,
            ADENA_ID,
            upgrade.commission,
            true,
        );
    }

    let mut send_list = false;
    let mut give =
        |world: &mut World, lines: &[crate::data::equipment_upgrade_normal_data::UpgradeItem]| {
            let mut out = Vec::new();
            for line in lines {
                let Some(&oid) =
                    inventory::give_reward(world, client_id, player, line.id, line.count).last()
                else {
                    // `addItem` returned null: the next call throws.
                    return None;
                };
                if line.enchant != 0 {
                    send_list = true;
                    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
                        inv.set_enchant_level(oid, line.enchant);
                    }
                }
                out.push(UpgradeResultItem {
                    object_id: oid,
                    item_id: line.id,
                    enchant: line.enchant,
                    count: line.count,
                });
            }
            Some(out)
        };
    let (items, bonus) = if world.roll_f64() * 100.0 < upgrade.chance {
        let Some(items) = give(world, &upgrade.on_success) else {
            return;
        };
        let bonus = if world.roll_f64() * 100.0 < upgrade.bonus_chance {
            let Some(bonus) = give(world, &upgrade.bonus) else {
                return;
            };
            bonus
        } else {
            Vec::new()
        };
        (items, bonus)
    } else {
        let Some(items) = give(world, &upgrade.on_failure) else {
            return;
        };
        (items, Vec::new())
    };
    if send_list {
        inventory::send_inventory_item_list(world, player);
    }
    send_to_client(
        world,
        client_id,
        sp::ex_upgrade_system_normal_result(1, kind, true, &items, &bonus),
    );
}

/// `getInventoryItemCount(id, enchant)`: the count of the items with that id
/// at that enchant, worn ones included.
fn count_at_enchant(world: &World, player: i32, item_id: i32, enchant: i32) -> i64 {
    world
        .objects
        .get_component::<Inventory>(&player)
        .map_or(0, |inv| {
            inv.items()
                .iter()
                .filter(|i| i.item_id == item_id && i.enchant_level == enchant)
                .map(|i| i.count)
                .sum()
        })
}
