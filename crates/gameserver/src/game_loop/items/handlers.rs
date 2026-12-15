//! Packet handlers: item list, use-item entry, destroy, crystallize and
//! inventory-order save.

use super::finish_equip_change;
use super::unequip_if_worn;
use super::use_equipable_item;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::send_action_failed;
use crate::game_loop::helpers::send_to_client;
use crate::model::inventory::Inventory;
use crate::network::client_packets as cp;
use crate::network::server_packets;
use crate::network::server_packets::SmParam;
use crate::network::server_packets::sm_ids;
use crate::world::World;
/// Port of `clientpackets/RequestItemList.runImpl`: the client opened its
/// inventory window and wants the current contents, which Java answers with
/// `player.sendItemList()`.
pub(crate) fn handle_request_item_list(world: &mut World, client_id: u32) {
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    // `if (player.isInventoryDisabled()) return;` — the client fires spurious
    // item-list requests while a shop/warehouse/wear window is opening, and
    // answering them redraws the inventory over the window it just asked for.
    if world.inventory_blocked.contains(&object_id) {
        return;
    }
    inventory::send_inventory_item_list(world, object_id);
}

/// Java `UseItem`: the Fishing Shots and Fishing Potions a fishing player
/// may still use (6535-6540).
const FISHING_USABLE_ITEMS: std::ops::RangeInclusive<i32> = 6535..=6540;

/// Port of `clientpackets/UseItem.runImpl`, gate by gate in Java's order;
/// then [`use_equipable_item`] equips, unequips, or hands an etc item to its
/// handler. The flood protector runs in the dispatcher.
pub(crate) fn handle_use_item(world: &mut World, client_id: u32, body: &[u8]) {
    use crate::data::item_data::kinds::ActionType;
    use crate::game_loop::helpers::{send_sm_bare_to_client, send_sm_to_client};

    let Some(pkt) = cp::items::UseItem::read(body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    if crate::game_loop::space::zones::in_zone(
        world,
        object_id,
        crate::data::zone_data::ZoneKind::Jail,
    ) {
        crate::game_loop::helpers::send_message(
            world,
            client_id,
            "You cannot use items while jailed.",
        );
        return;
    }
    if world
        .objects
        .has_component::<crate::model::components::commerce::Trade>(&object_id)
    {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_PICK_UP_OR_USE_ITEMS_WHILE_TRADING,
        );
        return;
    }
    if world
        .objects
        .get_component::<crate::model::Player>(&object_id)
        .is_some_and(|p| p.store_type != 0)
    {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_MAY_NOT_USE_ITEMS_IN_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP,
        );
        send_action_failed(world, client_id);
        return;
    }
    let Some(item) = world
        .objects
        .get_component::<Inventory>(&object_id)
        .and_then(|inv| inv.by_object_id(pkt.object_id))
        .copied()
    else {
        // "GM can use other player item": a click in `GMViewItemList`.
        if world
            .objects
            .get_component::<crate::model::Player>(&object_id)
            .is_some_and(|p| p.is_gm(&world.data))
        {
            crate::game_loop::admin::use_admin_command(
                world,
                client_id,
                &format!("admin_use_item {}", pkt.object_id),
                true,
            );
        }
        return;
    };
    let Some(template) = world.data.item_data.get(item.item_id) else {
        return;
    };
    // `isQuestItem() && !isQuestUsableItem() && getDefaultAction() != NONE`.
    // No Salvation item sets `is_questusable`.
    if template.is_quest_item && template.default_action != ActionType::None {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_USE_QUEST_ITEMS);
        return;
    }
    if crate::game_loop::abnormal::is_blocked_from_actions(world, object_id)
        || crate::game_loop::abnormal::is_control_blocked(world, object_id)
        || crate::game_loop::helpers::is_alike_dead(world, object_id)
    {
        return;
    }
    // `isDead() || !canManipulateWithItemId(itemId)`.
    if crate::game_loop::helpers::is_dead(world, object_id) {
        send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS,
            &[SmParam::ItemName(item.item_id)],
        );
        return;
    }
    // `checkCondition(player, player, true)`: the item's `<cond>` blocks and
    // the Olympiad and event gates. Taking an item off is always allowed.
    if !item_is_equipped(world, object_id, pkt.object_id)
        && !condition_allows(world, object_id, pkt.object_id, true)
    {
        return;
    }
    if crate::game_loop::activities::fishing::is_fishing(world, object_id)
        && !FISHING_USABLE_ITEMS.contains(&item.item_id)
    {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_DO_THAT_WHILE_FISHING_3);
        return;
    }
    if crate::game_loop::skills::cast::karma_forbids_teleport(world, object_id)
        && template.item_skills.iter().any(|&(id, level)| {
            crate::game_loop::skills::skill_by_id(world, id, level)
                .is_some_and(|s| s.has_teleport_effect())
        })
    {
        return;
    }
    let equipable = template.is_equipable();
    if super::item_reuse::refuses_use(world, client_id, object_id, pkt.object_id, item.item_id) {
        return;
    }
    crate::game_loop::combat::spawn_protection::on_action_request(world, client_id, object_id);
    if !equipable {
        if super::use_etc_item(world, client_id, object_id, pkt.object_id) {
            super::item_reuse::on_used(world, client_id, object_id, pkt.object_id, item.item_id);
        }
        return;
    }
    if !equip_allowed(world, client_id, object_id, &item) {
        return;
    }
    use_equipable_item(world, client_id, object_id, pkt.object_id);
}

/// `UseItem`'s equipable-branch gates, in Java's order. The fortress ones
/// (`FortSiegeManager.isCombat`, `isCombatFlagEquipped`, the combat flag 9819
/// in hand) come with fortresses (R20).
fn equip_allowed(
    world: &World,
    client_id: u32,
    object_id: i32,
    item: &crate::model::inventory::ItemInstance,
) -> bool {
    use crate::data::item_data::{
        SLOT_AGATHION, SLOT_BROOCH_JEWEL, SLOT_DECO, SLOT_L_HAND, SLOT_LR_HAND, SLOT_R_HAND,
    };
    use crate::game_loop::helpers::{send_sm_bare_to_client, send_sm_to_client};

    let Some(template) = world.data.item_data.get(item.item_id) else {
        return false;
    };
    let cursed = super::cursed_weapon::is_cursed(world, object_id);
    // "Don't allow to put formal wear while a cursed weapon is equipped."
    if cursed && item.item_id == FORMAL_WEAR_ITEM_ID {
        return false;
    }
    let refuse = |sm: i16| {
        send_sm_bare_to_client(world, client_id, sm);
        false
    };
    if super::equip::item_slot_blocked(world, object_id, template.body_part) {
        return refuse(sm_ids::YOU_DO_NOT_MEET_THE_REQUIRED_CONDITION_TO_EQUIP_THAT_ITEM);
    }
    let equipped = item_is_equipped(world, object_id, item.object_id);
    let open = super::equip::open_slots(world, object_id);
    match template.body_part {
        SLOT_LR_HAND | SLOT_L_HAND | SLOT_R_HAND => {
            let mounted = world
                .objects
                .get_component::<crate::model::Player>(&object_id)
                .is_some_and(|p| p.is_mounted());
            let disarmed = crate::game_loop::abnormal::flags_of(world, object_id)
                & crate::model::skill::effect_flag::DISARMED
                != 0;
            if mounted || disarmed {
                return refuse(sm_ids::YOU_DO_NOT_MEET_THE_REQUIRED_CONDITION_TO_EQUIP_THAT_ITEM);
            }
            // "Don't allow weapon/shield equipment if a cursed weapon is
            // equipped": no message.
            !cursed
        }
        SLOT_DECO if !equipped && open.talisman == 0 => refuse(sm_ids::NO_EQUIPMENT_SLOT_AVAILABLE),
        SLOT_BROOCH_JEWEL if !equipped && open.brooch_jewel == 0 => {
            send_sm_to_client(
                world,
                client_id,
                sm_ids::YOU_CANNOT_EQUIP_S1_WITHOUT_EQUIPPING_A_BROOCH,
                &[SmParam::ItemName(item.item_id)],
            );
            false
        }
        SLOT_AGATHION if !equipped && open.agathion == 0 => {
            refuse(sm_ids::NO_EQUIPMENT_SLOT_AVAILABLE)
        }
        _ => true,
    }
}

/// Formal Wear — Java `UseItem` names the id inline in the cursed-weapon guard.
const FORMAL_WEAR_ITEM_ID: i32 = 6408;

/// Port of `clientpackets/RequestUnEquipItem.runImpl` (the mid-attack /
/// mid-cast guards are still skipped).
///
/// The client sends a paperdoll index, which Java turns into a body part
/// (`BodyPart.fromPaperdollSlot`) and then back into that part's own slot. A
/// multi-slot run therefore always answers its first slot: dragging the third
/// talisman off clears the first one, and does nothing if the first is empty.
pub(crate) fn handle_request_un_equip_item(world: &mut World, client_id: u32, body: &[u8]) {
    use crate::model::inventory::PaperdollSlot;

    let Some(index) = cp::session::read_char_slot(body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    // An index outside the paperdoll is Java's `null` body part, and
    // `getPaperdollItemByBodyPart(null)` finds nothing.
    let Some(slot) = usize::try_from(index)
        .ok()
        .and_then(PaperdollSlot::from_index)
    else {
        return;
    };
    let body_part = Inventory::body_part_of_slot(slot);
    let worn = world
        .objects
        .get_component::<Inventory>(&object_id)
        .and_then(|inv| {
            Inventory::body_part_index(body_part)
                .and_then(|s| inv.paperdoll_item(s).map(|i| i.item_id))
        });
    // "Wear-items are not to be unequipped" — nothing there, nothing to do.
    let Some(worn_item_id) = worn else {
        return;
    };
    // "Arrows and bolts." stay in the left hand.
    if body_part == crate::data::item_data::SLOT_L_HAND
        && world
            .data
            .item_data
            .get(worn_item_id)
            .is_some_and(|t| t.kind == crate::data::item_data::kinds::ItemKind::Etc)
    {
        return;
    }
    // "Prevent of unequipping a cursed weapon." Java tests the body part
    // (`_slot == BodyPart.LR_HAND`), and `fromPaperdollSlot` answers `R_HAND`
    // for the right hand, never `LR_HAND`, so this guard cannot fire on
    // Salvation. Kept because Java keeps it.
    if body_part == crate::data::item_data::SLOT_LR_HAND
        && world
            .objects
            .get_component::<crate::model::Player>(&object_id)
            .is_some_and(|p| p.cursed_weapon_equipped_id != 0)
    {
        return;
    }
    let Some(inventory) = world.objects.get_component_mut::<Inventory>(&object_id) else {
        return;
    };
    let changed = inventory.unequip_body_part(body_part);
    finish_equip_change(world, client_id, object_id, &changed);
}

/// Port of `clientpackets/RequestDestroyItem.runImpl`: destroy `count` of an
/// inventory item. Quest items are protected (Java's non-`isDestroyable` +
/// `DESTROY_ALL_ITEMS=false` guard, narrowed to the flag the port models); an
/// equipped item is unequipped first. The cursed-weapon / hero-item / pet /
/// enchant-transaction guards are skipped (those subsystems aren't ported).
pub(crate) fn handle_request_destroy_item(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::items::RequestDestroyItem::read(body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    // Java: `_count < 0` punishes; `_count == 0` is a plain refusal.
    if pkt.count < 0 {
        crate::game_loop::moderation::punishment::illegal_action(
            world,
            object_id,
            &format!(
                "[RequestDestroyItem] Player {object_id} tried to destroy item with oid {} but has count < 0!",
                pkt.object_id
            ),
        );
        return;
    }
    if pkt.count == 0 {
        return;
    }
    // Locate the item + its template facts.
    let Some((item_id, held, is_stackable, undestroyable)) = world
        .objects
        .get_component::<Inventory>(&object_id)
        .and_then(|inv| {
            inv.by_object_id(pkt.object_id)
                .map(|it| (it.item_id, it.count))
        })
        .map(|(id, cnt)| {
            let t = world.data.item_data.get(id);
            (
                id,
                cnt,
                t.map(|t| t.is_stackable).unwrap_or(false),
                // Java's guard is `!isDestroyable()` — quest items are one case
                // of it, `is_destroyable="false"` in the datapack is the other.
                t.map(|t| t.is_quest_item || !t.is_destroyable())
                    .unwrap_or(false),
            )
        })
    else {
        send_item_message(world, client_id, "This item cannot be destroyed.");
        return;
    };
    // Java's whole refusal is one expression:
    //
    // ```java
    // if (!Config.DESTROY_ALL_ITEMS
    //     && ((!player.isGM() && !itemToRemove.isDestroyable())
    //         || CursedWeaponsManager.getInstance().isCursed(itemId)))
    // ```
    //
    // Two things fall out of that shape. `DestroyAllItems` (**False** here)
    // switches off the gate *entirely*, cursed weapons included. And a GM is
    // exempt from the undestroyable half only — `isCursed` sits outside its
    // parenthesis, so a GM still cannot delete their way out of a curse and
    // strand the manager's row.
    if !world.cfg.general.destroy_all_items {
        let is_gm = world
            .objects
            .get_component::<crate::model::Player>(&object_id)
            .is_some_and(|p| p.is_gm(&world.data));
        if (undestroyable && !is_gm) || super::cursed_weapon::is_cursed_item(world, item_id) {
            send_item_message(world, client_id, "This item cannot be destroyed.");
            return;
        }
    }
    // A non-stackable item can only be destroyed one at a time; asking for
    // more punishes (Java `handleIllegalPlayerAction`).
    if !is_stackable && pkt.count > 1 {
        crate::game_loop::moderation::punishment::illegal_action(
            world,
            object_id,
            &format!(
                "[RequestDestroyItem] Player {object_id} tried to destroy a non-stackable item with oid {} but has count > 1!",
                pkt.object_id
            ),
        );
        return;
    }
    let count = pkt.count.min(held);

    // Unequip first if it's worn (Java unequips, sending its own InventoryUpdate).
    unequip_if_worn(world, client_id, object_id, pkt.object_id);

    // `if (itemToRemove.getTemplate().isPetItem())` — destroying a collar
    // destroys the pet bound to it: unsummon it if it's out, then drop the
    // saved row. Object ids are recycled, so an orphan row would eventually
    // bind a stale pet to an unrelated item.
    if world.data.pet_data.is_pet_collar(item_id) {
        if let Some(pet_oid) = crate::game_loop::servitor::pet_of(world, object_id) {
            let bound = world
                .objects
                .get_component::<crate::model::components::summons::PetOf>(&pet_oid)
                .map(|p| p.collar_object_id);
            if bound == Some(pkt.object_id) {
                // Capture the pet's state first (Java `unSummon` → `storeMe`);
                // without this a voluntary recall dropped every delta since
                // the summon.
                crate::game_loop::servitor::sync_pet_row(world, object_id);
                crate::game_loop::servitor::unsummon(world, pet_oid);
            }
        }
        world
            .objects
            .get_component_mut::<crate::model::components::summons::PlayerPets>(&object_id)
            .map(|p| p.0.remove(&pkt.object_id));
        let _ = world.db.send(crate::db::DbCommand::DeletePetRow {
            collar_object_id: pkt.object_id,
        });
    }

    let Some(change) =
        inventory::remove_inventory_item_change(world, object_id, pkt.object_id, count)
    else {
        return;
    };
    // No explicit audit call here: `remove_by_object_id` noted the loss, and
    // `drain_item_audit` turns it into a record on the next tick. Recording it
    // here as well would double-count exactly the destroys people look at most.
    inventory::send_inventory_update(world, object_id, vec![change]);
}

/// Send a bare `$s1` system-message line to one client.
pub(crate) fn send_item_message(world: &World, client_id: u32, text: &str) {
    send_to_client(
        world,
        client_id,
        server_packets::system_message_with(sm_ids::S1_TEXT, &[SmParam::Text(text.to_string())]),
    );
}

/// Port of `clientpackets/RequestSaveInventoryOrder.runImpl`: persist the
/// client's custom inventory arrangement. For each `(object_id, order)` pair,
/// Java sets `item.setItemLocation(INVENTORY, order)` — but only for items
/// *currently* in `INVENTORY` (equipped/paperdoll items are skipped). We mirror
/// that guard via `paperdoll_slot_of`, then fire-and-forget the new `loc_data`
/// to the DB; `load_items` restores `ORDER BY loc_data`, so the arrangement
/// survives relog. No response packet — Java sends none either.
pub(crate) fn handle_request_save_inventory_order(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::items::RequestSaveInventoryOrder::read(body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    let Some(inventory) = world.objects.get_component_mut::<Inventory>(&object_id) else {
        return;
    };
    // Keep only the pairs naming an item actually in the inventory grid — an
    // equipped item occupies a paperdoll slot and keeps its slot index. Applied
    // to the in-memory order (memory-first); it persists to `loc_data` on the
    // next flush, not here.
    let order: Vec<(i32, i32)> = pkt
        .order
        .into_iter()
        .filter(|&(oid, _)| {
            inventory.items().iter().any(|i| i.object_id == oid)
                && inventory.paperdoll_slot_of(oid).is_none()
        })
        .collect();
    inventory.apply_inventory_order(&order);
}

/// `Item.isEquipped()` for an inventory item of `object_id`.
fn item_is_equipped(world: &World, object_id: i32, item_object_id: i32) -> bool {
    world
        .objects
        .get_component::<Inventory>(&object_id)
        .is_some_and(|inv| inv.paperdoll_slot_of(item_object_id).is_some())
}

/// `ItemTemplate.checkCondition` for an item held by `object_id`, looked up by
/// object id. An item whose template is missing is not gated — the catalogue
/// is the same one the inventory was built from, so this cannot happen for a
/// real item, and refusing would be a worse failure than allowing.
fn condition_allows(
    world: &World,
    object_id: i32,
    item_object_id: i32,
    send_message: bool,
) -> bool {
    let Some(item_id) = world
        .objects
        .get_component::<Inventory>(&object_id)
        .and_then(|inv| inv.by_object_id(item_object_id).map(|it| it.item_id))
    else {
        return true;
    };
    let Some(template) = world.data.item_data.get(item_id) else {
        return true;
    };
    super::check_condition(world, object_id, template, send_message)
}
