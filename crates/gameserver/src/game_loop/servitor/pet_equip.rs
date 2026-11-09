//! The Essence pet window's equipment buttons: `ExPetEquipItem` moves an item
//! from the owner's bag onto the pet, `ExPetUnequipItem` moves one back.
//!
//! Java runs both as transfers between the two inventories. An item keeps its
//! instance (object id, enchant, augment) across, and leaving an inventory
//! takes it off whoever wore it (`Inventory.removeItem`). The mid-cast and
//! mid-attack deferrals Java schedules are not ported; the transfer happens
//! at once.

use super::feeding::send_pet_inventory_changes;
use super::{PetInfoKind, pet_of, recalculate_pet_stats, send_pet_info};
use crate::data::item_data::kinds::{ArmorType, ItemKind};
use crate::data::item_data::{
    SLOT_AGATHION, SLOT_ARTIFACT, SLOT_BROOCH_JEWEL, SLOT_DECO, SLOT_HAIRALL, SLOT_L_HAND,
    SLOT_LR_HAND, SLOT_R_HAND,
};
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{
    self, send_action_failed, send_sm_bare_to_client, send_sm_to_client, send_sm_to_player,
};
use crate::model::inventory::{Inventory, ItemChange, ItemInstance, OpenSlots, PetInventory};
use crate::network::server_packets::{SmParam, sm_ids};
use crate::world::World;
use commons::network::PacketReader;

/// `FortManager.ORC_FORTRESS_FLAG`.
const ORC_FORTRESS_FLAG: i32 = 93331;

/// The guards both packets run before they look the item up: the `UseItem`
/// flood protector, jail, an open trade (cancelled, not refused) and a store.
fn owner_may_act(world: &mut World, client_id: u32, player: i32) -> bool {
    if !crate::game_loop::client::flood::gate(
        world,
        client_id,
        crate::config::flood_protector::FloodAction::UseItem,
    ) {
        return false;
    }
    if crate::game_loop::moderation::punishment::in_jail_zone(world, player) {
        helpers::send_message(world, client_id, "You cannot use items while jailed.");
        return false;
    }
    crate::game_loop::commerce::trade::cancel_active_trade(world, player);
    if world
        .objects
        .get_component::<crate::model::Player>(&player)
        .is_some_and(|p| p.store_type != 0)
    {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::WHILE_OPERATING_A_PRIVATE_STORE_OR_WORKSHOP_YOU_CANNOT_DISCARD_DESTROY_OR_TRADE_AN_ITEM,
        );
        send_action_failed(world, client_id);
        return false;
    }
    true
}

/// The guards both packets run on the item: blocked or dead owner (silent),
/// a dead pet, an item that is not equipment, fishing; then
/// `onActionRequest`. A dead pet and the owner's inventory block
/// (`canManipulateWithItemId`) share the one refusal.
fn item_usable(world: &mut World, client_id: u32, player: i32, pet: i32, item_id: i32) -> bool {
    if crate::game_loop::abnormal::is_blocked_from_actions(world, player)
        || crate::game_loop::abnormal::is_control_blocked(world, player)
        || helpers::is_dead(world, player)
    {
        return false;
    }
    if helpers::is_dead(world, pet)
        || !crate::game_loop::character::inventory::can_manipulate(world, player, item_id)
    {
        send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS,
            &[SmParam::ItemName(item_id)],
        );
        return false;
    }
    if !world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.is_equipable())
    {
        return false;
    }
    if crate::game_loop::activities::fishing::is_fishing(world, player)
        && !(6535..=6540).contains(&item_id)
    {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_DO_THAT_WHILE_FISHING_3);
        return false;
    }
    crate::game_loop::combat::spawn_protection::on_action_request(world, client_id, player);
    true
}

fn refuse(world: &World, client_id: u32) {
    send_sm_bare_to_client(
        world,
        client_id,
        sm_ids::YOU_DO_NOT_MEET_THE_REQUIRED_CONDITION_TO_EQUIP_THAT_ITEM,
    );
}

/// `ExPetEquipItem` (0xD0:0x1A8): `objectId` in the owner's bag.
pub(crate) fn handle_pet_equip_item(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(object_id) = PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(pet) = pet_of(world, player) else {
        return;
    };
    if !owner_may_act(world, client_id, player) {
        return;
    }
    let Some(item) = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.by_object_id(object_id).copied())
    else {
        return;
    };
    if !item_usable(world, client_id, player, pet, item.item_id) {
        return;
    }
    let Some(t) = world.data.item_data.get(item.item_id).cloned() else {
        return;
    };
    // `isItemSlotBlocked`: only a player's mask is ever set.
    let shield_or_sigil = t.kind == ItemKind::Armor
        && matches!(
            world.data.item_data.armor_type(item.item_id),
            ArmorType::Shield | ArmorType::Sigil
        );
    if t.body_part > SLOT_HAIRALL
        || (t.kind == ItemKind::Weapon && item.enchant_level > 0)
        || shield_or_sigil
        || item.time > 0
        || crate::game_loop::items::item_mana::is_shadow_item(item.mana_left)
        || t.additional_name.to_lowercase().contains("event")
    {
        refuse(world, client_id);
        return;
    }
    // The pet's piece in that body part goes back to the owner first.
    let old = world
        .objects
        .get_component::<PetInventory>(&player)
        .and_then(|pi| {
            Inventory::body_part_index(t.body_part)
                .and_then(|slot| pi.0.paperdoll_item(slot).map(|i| i.object_id))
        });
    if let Some(old) = old {
        move_to_owner(world, player, old);
    }
    let Some(moved) = move_to_pet(world, client_id, player, object_id) else {
        return;
    };
    equip_on_pet(world, player, moved);
    send_infos(world, player, pet);
}

/// `ExPetUnequipItem` (0xD0:0x1A9): `objectId` in the pet's bag. Java checks
/// neither that it is worn nor, for the slot-run parts, the pet's slots: the
/// talisman, brooch, agathion and artifact guards read the **owner's** open
/// slots.
pub(crate) fn handle_pet_unequip_item(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(object_id) = PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(pet) = pet_of(world, player) else {
        return;
    };
    if !owner_may_act(world, client_id, player) {
        return;
    }
    // Java looks the item up after the blocked-actions guard and reads it
    // unchecked; a missing one is its NPE, the same nothing.
    let Some((item, worn)) = world
        .objects
        .get_component::<PetInventory>(&player)
        .and_then(|pi| {
            pi.0.by_object_id(object_id)
                .map(|i| (*i, pi.0.paperdoll_slot_of(object_id).is_some()))
        })
    else {
        return;
    };
    if !item_usable(world, client_id, player, pet, item.item_id) {
        return;
    }
    let body_part = world
        .data
        .item_data
        .get(item.item_id)
        .map_or(0, |t| t.body_part);
    let open = crate::game_loop::items::open_slots(world, player);
    let entered = world
        .objects
        .get_component::<crate::model::Player>(&player)
        .is_some_and(|p| p.entered_world);
    match body_part {
        SLOT_LR_HAND | SLOT_L_HAND | SLOT_R_HAND => {
            let flag = world
                .objects
                .get_component::<Inventory>(&player)
                .and_then(|inv| inv.paperdoll_item(crate::model::inventory::PaperdollSlot::RHand))
                .is_some_and(|w| w.item_id == ORC_FORTRESS_FLAG);
            if flag {
                refuse(world, client_id);
                return;
            }
        }
        SLOT_DECO if !worn && open.talisman == 0 => {
            refuse(world, client_id);
            return;
        }
        SLOT_BROOCH_JEWEL if !worn && open.brooch_jewel == 0 => {
            send_sm_to_client(
                world,
                client_id,
                sm_ids::YOU_CANNOT_EQUIP_S1_WITHOUT_EQUIPPING_A_BROOCH,
                &[SmParam::ItemName(item.item_id)],
            );
            return;
        }
        SLOT_AGATHION if !worn && open.agathion == 0 => {
            refuse(world, client_id);
            return;
        }
        SLOT_ARTIFACT if !worn && OpenSlots::artifact_slots(entered) == 0 => {
            send_sm_to_client(
                world,
                client_id,
                sm_ids::YOU_DO_NOT_MEET_THE_REQUIRED_CONDITION_TO_EQUIP_THAT_ITEM,
                &[SmParam::ItemName(item.item_id)],
            );
            return;
        }
        _ => {}
    }
    move_to_owner(world, player, object_id);
    send_infos(world, player, pet);
}

/// `player.transferItem(…, pet.getInventory())`: off the owner (taken off
/// first if worn) and into the pet's bag. Returns the object id in the pet's
/// bag.
fn move_to_pet(world: &mut World, client_id: u32, player: i32, object_id: i32) -> Option<i32> {
    crate::game_loop::items::unequip_if_worn(world, client_id, player, object_id);
    let removed = world
        .objects
        .get_component_mut::<Inventory>(&player)?
        .remove_by_object_id(object_id, i64::MAX)?;
    inventory::send_inventory_update(world, player, vec![removed]);
    let inst = *removed_instance(&removed)?;
    let World { data, objects, .. } = world;
    let landed = objects
        .get_component_mut::<PetInventory>(&player)?
        .0
        .restore_instance(&data.item_data, inst);
    Some(landed.object_id)
}

/// `pet.transferItem(…, player.getInventory())`: off the pet and into the
/// owner's bag.
pub(super) fn move_to_owner(world: &mut World, player: i32, object_id: i32) {
    let Some((was_worn, removed)) = world
        .objects
        .get_component_mut::<PetInventory>(&player)
        .and_then(|pi| {
            let was_worn = !pi.0.unequip_item(object_id).is_empty();
            pi.0.remove_by_object_id(object_id, i64::MAX)
                .map(|r| (was_worn, r))
        })
    else {
        return;
    };
    let Some(inst) = removed_instance(&removed).copied() else {
        return;
    };
    // `ItemSkillsListener.notifyUnequiped`: a weapon off the pet drops its
    // charged shots.
    if was_worn
        && world
            .data
            .item_data
            .get(inst.item_id)
            .is_some_and(|t| t.kind == ItemKind::Weapon)
        && let Some(pet) = pet_of(world, player)
    {
        crate::game_loop::combat::charged::uncharge_all(world, pet);
    }
    let World { data, objects, .. } = world;
    let landed = objects
        .get_component_mut::<Inventory>(&player)
        .map(|inv| inv.restore_instance(&data.item_data, inst));
    // `PlayerInventory.addItem`'s own update for the line it gains, then
    // `Pet.transferItem`'s: the pet's line removed, through
    // `sendInventoryUpdate`.
    if let Some(landed) = landed {
        inventory::send_inventory_update(world, player, vec![ItemChange::Added(landed)]);
    }
    if let Some(pet) = pet_of(world, player) {
        send_pet_inventory_changes(world, player, pet, &[removed]);
    }
}

fn removed_instance(change: &ItemChange) -> Option<&ItemInstance> {
    matches!(change, ItemChange::Removed(_)).then(|| change.instance())
}

/// `Pet.useEquippableItem(item, false)` on an item just moved in: equip it
/// and say so, or say it could not be.
fn equip_on_pet(world: &mut World, player: i32, object_id: i32) {
    let World { data, objects, .. } = world;
    let Some(pi) = objects.get_component_mut::<PetInventory>(&player) else {
        return;
    };
    let changed = pi.0.equip_item(&data.item_data, object_id, OpenSlots::NONE);
    // `equipItemAndRecord`'s lines, for the `PetInventoryUpdate`.
    let changes: Vec<ItemChange> = changed
        .iter()
        .filter_map(|&oid| pi.0.by_object_id(oid).copied().map(ItemChange::Modified))
        .collect();
    let worn =
        pi.0.paperdoll_slot_of(object_id)
            .and_then(|_| pi.0.by_object_id(object_id).copied());
    match worn {
        Some(i) if i.enchant_level > 0 => send_sm_to_player(
            world,
            player,
            sm_ids::EQUIPPED_S1_S2,
            &[SmParam::Int(i.enchant_level), SmParam::ItemName(i.item_id)],
        ),
        Some(i) => send_sm_to_player(
            world,
            player,
            sm_ids::YOU_HAVE_EQUIPPED_YOUR_S1,
            &[SmParam::ItemName(i.item_id)],
        ),
        None => helpers::send_sm_bare_to_player(
            world,
            player,
            sm_ids::YOU_DO_NOT_MEET_THE_REQUIRED_CONDITION_TO_EQUIP_THAT_ITEM,
        ),
    }
    // `Pet.useEquippableItem`: a weapon in the right hand or both recharges
    // the pet's shots.
    if let Some(i) = worn
        && matches!(
            world.data.item_data.get(i.item_id).map(|t| t.body_part),
            Some(SLOT_R_HAND) | Some(SLOT_LR_HAND)
        )
        && let Some(pet) = pet_of(world, player)
    {
        crate::game_loop::combat::charged::recharge_shots(world, pet, true, true, false);
    }
    if let Some(pet) = pet_of(world, player) {
        send_pet_inventory_changes(world, player, pet, &changes);
    }
}

/// `sendInfos`: recompute the pet, then `PetSummonInfo(pet, 1)` and
/// `ExPetSkillList(false)`.
fn send_infos(world: &mut World, player: i32, pet: i32) {
    recalculate_pet_stats(world, pet);
    send_pet_info(world, player, pet, PetInfoKind::Default);
    super::essence::send_pet_skill_list(world, player, pet, false);
}
