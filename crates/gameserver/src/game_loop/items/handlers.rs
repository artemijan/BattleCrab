//! Packet handlers: item list, use-item entry, destroy, crystallize and
//! inventory-order save.

use super::finish_equip_change;
use super::unequip_if_worn;
use super::use_equipable_item;
use super::{cursed_weapon_blocks_equip, hand_slot_blocked};
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::send_action_failed;
use crate::model::inventory::Inventory;
use crate::network::client_packets as cp;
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

/// Port of `clientpackets/UseItem.runImpl`: right-clicking a `Weapon`/`Armor`
/// toggles equip/unequip; anything else routes through the `EtcItem` handler
/// dispatch (Java: `ItemHandler.getInstance().getHandler(etcItem)`).
pub(crate) fn handle_use_item(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::items::UseItem::read(body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    // `isInsideZone(JAIL)`, then an open trade, then store mode: each a refusal
    // before the item is even looked up.
    if crate::game_loop::moderation::punishment::in_jail_zone(world, object_id) {
        crate::game_loop::helpers::send_message_to_player(
            world,
            object_id,
            "You cannot use items while jailed.",
        );
        return;
    }
    if world
        .objects
        .has_component::<crate::model::components::commerce::Trade>(&object_id)
    {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_PICK_UP_OR_USE_ITEMS_WHILE_TRADING,
        );
        return;
    }
    if crate::game_loop::helpers::is_in_store_mode(world, object_id) {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::ITEMS_IN_A_PRIVATE_STORE_OR_A_PRIVATE_WORKSHOP_CANNOT_BE_USED,
        );
        send_action_failed(world, client_id);
        return;
    }
    // A quest item that is not quest-usable and has a default action cannot
    // be used (no dist item is `is_questusable`).
    if let Some(t) = inventory::item_id_of(world, object_id, pkt.object_id)
        .and_then(|id| world.data.item_data.get(id))
        && t.is_quest_item
        && t.default_action != crate::data::item_data::kinds::ActionType::None
    {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_USE_QUEST_ITEMS,
        );
        return;
    }
    // `UseItem.runImpl`: `hasBlockActions() || isControlBlocked() ||
    // isAlikeDead()` refuses the use outright. (Death is gated further in.)
    if crate::game_loop::abnormal::is_blocked_from_actions(world, object_id)
        || crate::game_loop::abnormal::is_control_blocked(world, object_id)
    {
        send_action_failed(world, client_id);
        return;
    }
    // `isDead() || !canManipulateWithItemId(item.getId())` (death is gated
    // further in).
    if let Some(item_id) = inventory::item_id_of(world, object_id, pkt.object_id)
        && !inventory::can_manipulate(world, object_id, item_id)
    {
        crate::game_loop::helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS,
            &[crate::network::server_packets::SmParam::ItemName(item_id)],
        );
        return;
    }
    // `if (!item.isEquipped() && !item.getTemplate().checkCondition(player,
    // player, true))` — the item's `<cond>` blocks, plus the Olympiad and
    // event gates in the same function. Only an item being *put on* or used is
    // checked: taking one off is always allowed, which is what lets a player
    // out of gear they no longer meet the terms for.
    if !item_is_equipped(world, object_id, pkt.object_id)
        && !condition_allows(world, object_id, pkt.object_id, true)
    {
        return;
    }
    // While fishing only the fishing shots (6535–6540) may be used.
    if crate::game_loop::activities::fishing::is_fishing(world, object_id)
        && inventory::item_id_of(world, object_id, pkt.object_id)
            .is_some_and(|id| !(6535..=6540).contains(&id))
    {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_DO_THAT_WHILE_FISHING_3,
        );
        return;
    }
    // "If the item has reuse time and it has not passed": the item's own
    // stamp, then its shared group's, ahead of every equip guard.
    if crate::game_loop::items::item_reuse::blocks_use(world, client_id, object_id, pkt.object_id) {
        return;
    }
    // `FortSiegeManager.isCombat(_itemId)`, then `isCombatFlagEquipped()`:
    // the Combat Flag is never put on or taken off here, and its holder
    // changes no equipment. No message.
    if let Some(item_id) = inventory::item_id_of(world, object_id, pkt.object_id)
        && world
            .data
            .item_data
            .get(item_id)
            .is_some_and(|t| t.is_equipable())
        && (crate::game_loop::siege::combat_flag::is_combat(item_id)
            || crate::game_loop::siege::combat_flag::is_equipped(world, object_id))
    {
        return;
    }
    // `isItemSlotBlocked(bodyPart)` — a slot `Disarmor` holds.
    if let Some(item_id) = inventory::item_id_of(world, object_id, pkt.object_id)
        && let Some(t) = world.data.item_data.get(item_id)
        && t.is_equipable()
        && super::equip::item_slot_blocked(world, object_id, t.body_part)
    {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_DO_NOT_MEET_THE_REQUIRED_CONDITION_TO_EQUIP_THAT_ITEM,
        );
        return;
    }
    // Essence's `!player.canUseEquipment(item)` refusal, inside Java's
    // `isEquipable()` branch, so it applies to taking an item off through
    // this packet too. It runs before the cursed-weapon hand-slot guard,
    // which is silent. The formal-wear half of that guard comes first in
    // Java, but formal wear passes `canUseEquipment`, so the order is moot.
    if let Some(item_id) = inventory::item_id_of(world, object_id, pkt.object_id)
        && world
            .data
            .item_data
            .get(item_id)
            .is_some_and(|t| t.is_equipable())
        && !crate::game_loop::character::class_change::can_use_equipment(world, object_id, item_id)
    {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_DO_NOT_MEET_THE_REQUIRED_CONDITION_TO_EQUIP_THAT_ITEM,
        );
        return;
    }
    // The hand-slot block: no weapon or shield while mounted or disarmed.
    if hand_slot_blocked(world, object_id, pkt.object_id) {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_DO_NOT_MEET_THE_REQUIRED_CONDITION_TO_EQUIP_THAT_ITEM,
        );
        return;
    }
    if cursed_weapon_blocks_equip(world, object_id, pkt.object_id) {
        return; // Java returns with no packet at all.
    }
    // The open-slot gates: a talisman, agathion, brooch jewel or artifact that
    // is not already worn needs a slot for it. Java says "no equipment slot
    // available" for the first two, "cannot equip S1 without a brooch" for the
    // jewel, and "do not meet the required condition" for an artifact.
    if !item_is_equipped(world, object_id, pkt.object_id)
        && let Some(item_id) = inventory::item_id_of(world, object_id, pkt.object_id)
        && let Some(t) = world.data.item_data.get(item_id)
        && t.is_equipable()
    {
        use crate::data::item_data::{SLOT_AGATHION, SLOT_ARTIFACT, SLOT_BROOCH_JEWEL, SLOT_DECO};
        let slots = super::equip::open_slots(world, object_id);
        let entered = world
            .objects
            .get_component::<crate::model::Player>(&object_id)
            .is_some_and(|p| p.entered_world);
        let refusal = match t.body_part {
            b if b == SLOT_DECO && slots.talisman == 0 => {
                Some((sm_ids::NO_EQUIPMENT_SLOT_AVAILABLE, None))
            }
            b if b == SLOT_AGATHION && slots.agathion == 0 => {
                Some((sm_ids::NO_EQUIPMENT_SLOT_AVAILABLE, None))
            }
            b if b == SLOT_BROOCH_JEWEL && slots.brooch_jewel == 0 => Some((
                sm_ids::YOU_CANNOT_EQUIP_S1_WITHOUT_EQUIPPING_A_BROOCH,
                Some(item_id),
            )),
            b if b == SLOT_ARTIFACT
                && crate::model::inventory::OpenSlots::artifact_slots(entered) == 0 =>
            {
                Some((
                    sm_ids::YOU_DO_NOT_MEET_THE_REQUIRED_CONDITION_TO_EQUIP_THAT_ITEM,
                    None,
                ))
            }
            _ => None,
        };
        if let Some((message, item)) = refusal {
            match item {
                Some(id) => crate::game_loop::helpers::send_sm_to_client(
                    world,
                    client_id,
                    message,
                    &[crate::network::server_packets::SmParam::ItemName(id)],
                ),
                None => {
                    crate::game_loop::helpers::send_sm_bare_to_client(world, client_id, message)
                }
            }
            return;
        }
    }
    // "Over-enchant protection." — the last guard of `UseItem`'s equipable
    // branch, ahead of the casting check. Only this packet runs it: the
    // queued replay and the admin paths call `useEquippableItem` directly.
    if super::enchant::over_enchant_blocks_use(world, object_id, pkt.object_id) {
        return;
    }
    use_equipable_item(world, client_id, object_id, pkt.object_id);
}

/// Port of `clientpackets/RequestUnEquipItem.runImpl`. (`isForceEquip` is on no
/// weapon of this dist.)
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
    // "The English system message say weapon, but it's applied to any equipped
    // item."
    let swinging = world
        .objects
        .get_component::<crate::model::components::combat::AttackState>(&object_id)
        .is_some_and(|st| st.attack_end_tick > world.tick);
    if swinging
        || world
            .objects
            .has_component::<crate::model::components::combat::Casting>(&object_id)
    {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_EQUIP_ITEMS_WHEN_USING_SKILLS,
        );
        return;
    }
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
    // "Prevent of unequipping a cursed weapon" (or a Combat Flag). Java tests the body part
    // (`_slot == BodyPart.LR_HAND`), and `fromPaperdollSlot` answers `R_HAND`
    // for the right hand, never `LR_HAND`, so this guard cannot fire on
    // Salvation. Kept because Java keeps it.
    if body_part == crate::data::item_data::SLOT_LR_HAND
        && world
            .objects
            .get_component::<crate::model::Player>(&object_id)
            .is_some_and(|p| p.cursed_weapon_equipped_id != 0 || p.combat_flag_equipped)
    {
        return;
    }
    // "Prevent player from unequipping items in special conditions."
    if crate::game_loop::abnormal::is_blocked_from_actions(world, object_id)
        || crate::game_loop::helpers::is_alike_dead(world, object_id)
    {
        return;
    }
    if !inventory::can_manipulate(world, object_id, worn_item_id) {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THE_ITEM_CANNOT_BE_DROPPED_2,
        );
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
    // Java: `_count < 1` says the number is wrong, and `< 0` punishes too.
    if pkt.count < 1 {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_DESTROY_IT_BECAUSE_THE_NUMBER_IS_INCORRECT,
        );
    }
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
    // `isProcessingTransaction() || isInStoreMode()`, then an open item window.
    if crate::game_loop::helpers::is_processing_transaction(world, object_id)
        || crate::game_loop::helpers::is_in_store_mode(world, object_id)
    {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::WHILE_OPERATING_A_PRIVATE_STORE_OR_WORKSHOP_YOU_CANNOT_DISCARD_DESTROY_OR_TRADE_AN_ITEM,
        );
        return;
    }
    if crate::game_loop::helpers::has_item_request(world, object_id) {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_DESTROY_OR_CRYSTALLIZE_ITEMS_WHILE_ENCHANTING_ATTRIBUTES,
        );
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
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THE_ITEM_CANNOT_BE_DROPPED,
        );
        return;
    };
    // "Cannot discard item that the skill is consuming."
    if super::ground_items::casting_consumes_item(world, object_id, item_id, false) {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THE_ITEM_CANNOT_BE_DROPPED,
        );
        return;
    }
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
            let hero = world
                .data
                .item_data
                .get(item_id)
                .is_some_and(|t| t.is_hero_item());
            crate::game_loop::helpers::send_sm_bare_to_client(
                world,
                client_id,
                if hero {
                    sm_ids::HERO_S_WEAPONS_CANNOT_BE_DESTROYED
                } else {
                    sm_ids::THE_ITEM_CANNOT_BE_DROPPED
                },
            );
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
    if !inventory::can_manipulate(world, object_id, item_id) {
        crate::game_loop::helpers::send_message(world, client_id, "You cannot use this item.");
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
        // A collar whose pet is out (or a mounted strider's) cannot be destroyed.
        let summoned =
            crate::game_loop::servitor::pet_of(world, object_id).is_some_and(|pet_oid| {
                world
                    .objects
                    .get_component::<crate::model::components::summons::PetOf>(&pet_oid)
                    .is_some_and(|p| p.collar_object_id == pkt.object_id)
            });
        if summoned {
            crate::game_loop::helpers::send_sm_bare_to_client(
                world,
                client_id,
                sm_ids::THE_GUARDIAN_CANNOT_BE_DESTROYED_AS_IT_IS_CURRENTLY_SUMMONED,
            );
            return;
        }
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
                crate::game_loop::servitor::unsummon_servitor(world, object_id);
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
    // `S1_X_S2_DISAPPEARED` for a stack, `S1_HAS_DISAPPEARED` for one.
    if count > 1 {
        crate::game_loop::helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_X_S2_DISAPPEARED,
            &[
                crate::network::server_packets::SmParam::ItemName(item_id),
                crate::network::server_packets::SmParam::Long(count),
            ],
        );
    } else {
        crate::game_loop::helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_HAS_DISAPPEARED,
            &[crate::network::server_packets::SmParam::ItemName(item_id)],
        );
    }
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
