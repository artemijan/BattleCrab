//! Augmentation (variation) flow (Java `Augment` bypass,
//! `AbstractRefinePacket` and its six packets), built on the
//! [`VariationData`](crate::data::variation_data::VariationData) roll engine.
//!
//! Make: `Augment 1` bypass → `ExShowVariationMakeWindow` → the client puts in
//! the item ([`handle_confirm_target_item`]), the life stone
//! ([`handle_confirm_refiner`], which echoes the gemstone fee) and the
//! gemstones ([`handle_confirm_gemstone`]) → [`handle_refine`] rolls the two
//! options, consumes the life stone and gemstones, and stamps the variation
//! onto the item (`ExVariationResult`).
//! Cancel: `Augment 2` → `ExShowVariationCancelWindow` →
//! [`handle_confirm_cancel_item`] → [`handle_refine_cancel`] charges the adena
//! cancel fee and strips the variation.
//!
//! Every make step re-runs Java's `isValid` chain: the player's state
//! ([`player_can_augment`]), then the item ([`item_can_be_augmented`]), then
//! the life stone and the gemstones.

use super::cursed_weapon;
use crate::data::variation_data::VariationFee;
use crate::game_loop::activities::fishing;
use crate::game_loop::character::inventory;
use crate::game_loop::character::requests::is_processing_transaction;
use crate::game_loop::character::sit_stand::is_sitting;
use crate::game_loop::helpers::{is_dead, player_of, send_sm_bare_to_client, send_to_client};
use crate::game_loop::items::{item_mana, unequip_recording};
use crate::game_loop::skills::abnormal::{has_abnormal_type, is_blocked_from_actions};
use crate::model::Player;
use crate::model::components::commerce::{EnchantItemAttributeRequest, EnchantRequest, Trade};
use crate::model::inventory::{Inventory, ItemChange, ItemInstance};
use crate::network::client_packets as cp;
use crate::network::server_packets::{self as sp, sm_ids};
use crate::world::World;
use commons::network::PacketReader;

/// `Augment` bypass: `1` opens the make window, `2` the cancel window.
pub(crate) fn open_window(world: &mut World, client_id: u32, make: bool) {
    let packet = if make {
        sp::ex_show_variation_make_window()
    } else {
        sp::ex_show_variation_cancel_window()
    };
    send_to_client(world, client_id, packet);
}

/// Java `Item.getItemLocation() == INVENTORY`: in the bag, not worn.
fn in_bag(world: &World, player: i32, object_id: i32) -> bool {
    world
        .objects
        .get_component::<Inventory>(&player)
        .is_some_and(|inv| {
            inv.by_object_id(object_id).is_some() && inv.paperdoll_slot_of(object_id).is_none()
        })
}

/// Java `AbstractRefinePacket.isValid(player)`. The first six refusals carry a
/// message; the cursed weapon, an open enchant or attribute window and a
/// pending transaction refuse silently.
fn player_can_augment(world: &mut World, client_id: u32, player: i32) -> bool {
    let refuse = |world: &World, sm: i16| {
        send_sm_bare_to_client(world, client_id, sm);
        false
    };
    if world
        .objects
        .get_component::<Player>(&player)
        .is_some_and(|p| p.store_type != 0)
    {
        return refuse(
            world,
            sm_ids::YOU_CANNOT_AUGMENT_ITEMS_WHILE_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP_IS_IN_OPERATION,
        );
    }
    if world.objects.has_component::<Trade>(&player) {
        return refuse(
            world,
            sm_ids::YOU_CANNOT_AUGMENT_ITEMS_WHILE_ENGAGED_IN_TRADE_ACTIVITIES,
        );
    }
    if is_dead(world, player) {
        return refuse(world, sm_ids::YOU_CANNOT_AUGMENT_ITEMS_WHILE_DEAD);
    }
    if is_blocked_from_actions(world, player) && has_abnormal_type(world, player, "PARALYZE") {
        return refuse(world, sm_ids::YOU_CANNOT_AUGMENT_ITEMS_WHILE_PARALYZED);
    }
    if fishing::is_fishing(world, player) {
        return refuse(world, sm_ids::YOU_CANNOT_AUGMENT_ITEMS_WHILE_FISHING);
    }
    if is_sitting(world, player) {
        return refuse(world, sm_ids::YOU_CANNOT_AUGMENT_ITEMS_WHILE_SITTING_DOWN);
    }
    if cursed_weapon::is_cursed(world, player) {
        return false;
    }
    // `hasRequest(EnchantItemRequest.class, EnchantItemAttributeRequest.class)`.
    if world.objects.has_component::<EnchantRequest>(&player)
        || world
            .objects
            .has_component::<EnchantItemAttributeRequest>(&player)
    {
        return false;
    }
    !is_processing_transaction(world, player)
}

/// The item half of Java `AbstractRefinePacket.isValid(player, item)`. The
/// owner and location checks hold by construction: the item came out of the
/// player's own inventory or paperdoll.
fn item_can_be_augmented(world: &World, item: &ItemInstance) -> bool {
    use crate::data::item_data::kinds::ItemKind;
    let Some(template) = world.data.item_data.get(item.item_id) else {
        return false;
    };
    if item.is_augmented()
        || template.is_hero_item()
        || item_mana::is_shadow_item(item.mana_left)
        || template.is_common()
        || template.kind == ItemKind::Etc
        || template.is_time_limited()
    {
        return false;
    }
    if template.is_pvp_item() && !world.cfg.character.alt_allow_augment_pvp_items {
        return false;
    }
    // Neither weapon nor armor is the `Etc` refusal above.
    world
        .cfg
        .character
        .augmentation_black_list
        .binary_search(&item.item_id)
        .is_err()
}

/// Java `isValid(player, item)`.
fn is_valid(world: &mut World, client_id: u32, player: i32, target: &ItemInstance) -> bool {
    player_can_augment(world, client_id, player) && item_can_be_augmented(world, target)
}

/// Java `isValid(player, item, mineralItem)`: the life stone must be in the bag.
fn is_valid_with_mineral(
    world: &mut World,
    client_id: u32,
    player: i32,
    target: &ItemInstance,
    mineral_obj: i32,
) -> bool {
    is_valid(world, client_id, player, target) && in_bag(world, player, mineral_obj)
}

/// Java `isValid(player, item, mineralItem, feeItem, fee)`: a fee for the pair,
/// paid in its gemstone, of which the bag holds enough.
fn is_valid_with_fee(
    world: &mut World,
    client_id: u32,
    player: i32,
    target: &ItemInstance,
    mineral_obj: i32,
    fee_item: &ItemInstance,
    fee: Option<VariationFee>,
) -> bool {
    let Some(fee) = fee else {
        return false;
    };
    is_valid_with_mineral(world, client_id, player, target, mineral_obj)
        && in_bag(world, player, fee_item.object_id)
        && fee.item_id == fee_item.item_id
        && fee.item_count <= fee_item.count
}

/// `RequestConfirmTargetItem` (Ex 0x26): the item put into the make window.
pub(crate) fn handle_confirm_target_item(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let Some(target_obj) = PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(target) = crate::game_loop::character::inventory::item_copy(world, player, target_obj)
    else {
        return;
    };
    if !world.data.variations.has_fee_data(target.item_id) {
        send_sm_bare_to_client(world, client_id, sm_ids::THIS_IS_NOT_A_SUITABLE_ITEM);
        return;
    }
    if !is_valid(world, client_id, player, &target) {
        let sm = if target.is_augmented() {
            sm_ids::ONCE_AN_ITEM_IS_AUGMENTED_IT_CANNOT_BE_AUGMENTED_AGAIN
        } else {
            sm_ids::THIS_IS_NOT_A_SUITABLE_ITEM
        };
        send_sm_bare_to_client(world, client_id, sm);
        return;
    }
    send_to_client(
        world,
        client_id,
        sp::ex_put_item_result_for_variation_make(target_obj, target.item_id),
    );
}

/// `RequestConfirmRefinerItem` (Ex 0x27): the life stone, answered with the
/// gemstone fee it calls for.
pub(crate) fn handle_confirm_refiner(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let mut r = PacketReader::new(body);
    let (Some(target_obj), Some(refiner_obj)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let (Some(target), Some(refiner)) = (
        crate::game_loop::character::inventory::item_copy(world, player, target_obj),
        crate::game_loop::character::inventory::item_copy(world, player, refiner_obj),
    ) else {
        return;
    };
    let fee = world
        .data
        .variations
        .fee(target.item_id, refiner.item_id)
        .copied();
    let Some(fee) =
        fee.filter(|_| is_valid_with_mineral(world, client_id, player, &target, refiner_obj))
    else {
        send_sm_bare_to_client(world, client_id, sm_ids::THIS_IS_NOT_A_SUITABLE_ITEM);
        return;
    };
    let packet = sp::ex_put_intensive_result_for_variation_make(
        refiner_obj,
        refiner.item_id,
        fee.item_id,
        fee.item_count,
    );
    send_to_client(world, client_id, packet);
}

/// `RequestConfirmGemStone` (Ex 0x28): the gemstones, which must be the
/// fee's in exactly its count.
pub(crate) fn handle_confirm_gemstone(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let Some(cp::items::RefineRequest {
        target_obj,
        mineral_obj,
        fee_obj,
        fee_count,
    }) = cp::items::RefineRequest::read(body)
    else {
        return;
    };
    let (Some(target), Some(mineral), Some(gemstone)) = (
        crate::game_loop::character::inventory::item_copy(world, player, target_obj),
        crate::game_loop::character::inventory::item_copy(world, player, mineral_obj),
        crate::game_loop::character::inventory::item_copy(world, player, fee_obj),
    ) else {
        return;
    };
    let fee = world
        .data
        .variations
        .fee(target.item_id, mineral.item_id)
        .copied();
    if !is_valid_with_fee(
        world,
        client_id,
        player,
        &target,
        mineral_obj,
        &gemstone,
        fee,
    ) {
        send_sm_bare_to_client(world, client_id, sm_ids::THIS_IS_NOT_A_SUITABLE_ITEM);
        return;
    }
    if fee.is_none_or(|f| f.item_count != fee_count) {
        send_sm_bare_to_client(world, client_id, sm_ids::GEMSTONE_QUANTITY_IS_INCORRECT);
        return;
    }
    send_to_client(
        world,
        client_id,
        sp::ex_put_commission_result_for_variation_make(fee_obj, gemstone.item_id, fee_count),
    );
}

/// `RequestRefine` (Ex 0x3E): roll the augment, take the life stone and
/// gemstones, and stamp the variation onto the item. A worn item comes off
/// first, as in Java.
pub(crate) fn handle_refine(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let Some(cp::items::RefineRequest {
        target_obj,
        mineral_obj,
        fee_obj,
        fee_count,
    }) = cp::items::RefineRequest::read(body)
    else {
        return;
    };
    let (Some(target), Some(mineral), Some(fee_item)) = (
        crate::game_loop::character::inventory::item_copy(world, player, target_obj),
        crate::game_loop::character::inventory::item_copy(world, player, mineral_obj),
        crate::game_loop::character::inventory::item_copy(world, player, fee_obj),
    ) else {
        return;
    };
    let fail =
        |world: &World| send_to_client(world, client_id, sp::ex_variation_result(0, 0, false));
    let fee = world
        .data
        .variations
        .fee(target.item_id, mineral.item_id)
        .copied();
    if !is_valid_with_fee(
        world,
        client_id,
        player,
        &target,
        mineral_obj,
        &fee_item,
        fee,
    ) || fee.is_none_or(|f| f.item_count != fee_count)
    {
        fail(world);
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::AUGMENTATION_FAILED_DUE_TO_INAPPROPRIATE_CONDITIONS,
        );
        return;
    }
    // `getVariation(mineralId)` then `generateRandomVariation`: a stone with no
    // variation, or a roll with an empty option group, fails without a message.
    let is_magic = world
        .data
        .item_data
        .get(target.item_id)
        .is_some_and(|t| t.is_magic_weapon);
    let Some((option1, option2)) = world.roll_augment(mineral.item_id, is_magic) else {
        fail(world);
        return;
    };

    // The unequipped items join the closing `InventoryUpdate`, after the
    // result packet.
    let mut updated = unequip_recording(world, client_id, player, target_obj);
    let Some(mineral_change) =
        inventory::remove_inventory_item_change(world, player, mineral_obj, 1)
    else {
        return;
    };
    inventory::send_inventory_update(world, player, vec![mineral_change]);
    let Some(fee_change) =
        inventory::remove_inventory_item_change(world, player, fee_obj, fee_count)
    else {
        return;
    };
    inventory::send_inventory_update(world, player, vec![fee_change]);

    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
        inv.set_augmentation(target_obj, mineral.item_id, option1, option2);
    }
    send_to_client(
        world,
        client_id,
        sp::ex_variation_result(option1, option2, true),
    );
    if !updated.contains(&target_obj) {
        updated.push(target_obj);
    }
    let changes = inventory::modified_changes(world, player, &updated);
    inventory::send_inventory_update(world, player, changes);
    crate::game_loop::quests::notify_item_improved(world, client_id, player, target.item_id);
}

/// `RequestConfirmCancelItem` (Ex 0x3F): the augmented item put into the
/// cancel window, answered with its options and the adena price.
pub(crate) fn handle_confirm_cancel_item(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let Some(target_obj) = PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(target) = crate::game_loop::character::inventory::item_copy(world, player, target_obj)
    else {
        return;
    };
    if !target.is_augmented() {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::AUGMENTATION_REMOVAL_CAN_ONLY_BE_DONE_ON_AN_AUGMENTED_ITEM,
        );
        return;
    }
    let pvp_refused = !world.cfg.character.alt_allow_augment_pvp_items
        && world
            .data
            .item_data
            .get(target.item_id)
            .is_some_and(|t| t.is_pvp_item());
    let price = world
        .data
        .variations
        .cancel_fee(target.item_id, target.augment_mineral);
    let Some(price) = price.filter(|p| *p >= 0 && !pvp_refused) else {
        send_sm_bare_to_client(world, client_id, sm_ids::THIS_IS_NOT_A_SUITABLE_ITEM);
        return;
    };
    send_to_client(
        world,
        client_id,
        sp::ex_put_item_result_for_variation_cancel(
            target_obj,
            target.item_id,
            target.augment_option1,
            target.augment_option2,
            price,
        ),
    );
}

/// `RequestRefineCancel` (Ex 0x40): strip the augment for the adena cancel
/// fee. A worn item comes off first, which drops its option bonuses.
///
/// Fixed (F133): Java's `reduceAdena(…, true)` already says the adena is
/// short, and the handler says it again; the message is sent once.
pub(crate) fn handle_refine_cancel(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let Some(target_obj) = PacketReader::new(body).read_i32() else {
        return;
    };
    let fail =
        |world: &World| send_to_client(world, client_id, sp::ex_variation_cancel_result(false));
    let Some(target) = crate::game_loop::character::inventory::item_copy(world, player, target_obj)
    else {
        fail(world);
        return;
    };
    if !target.is_augmented() {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::AUGMENTATION_REMOVAL_CAN_ONLY_BE_DONE_ON_AN_AUGMENTED_ITEM,
        );
        fail(world);
        return;
    }
    let price = world
        .data
        .variations
        .cancel_fee(target.item_id, target.augment_mineral);
    let Some(price) = price.filter(|p| *p >= 0) else {
        fail(world);
        return;
    };
    if !inventory::reduce_adena(world, client_id, player, price) {
        fail(world);
        return;
    }
    // As in `RequestRefine`: the unequipped items go in the closing update.
    let mut updated = unequip_recording(world, client_id, player, target_obj);
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
        inv.remove_augmentation(target_obj);
    }
    send_to_client(world, client_id, sp::ex_variation_cancel_result(true));
    if !updated.contains(&target_obj) {
        updated.push(target_obj);
    }
    let changes: Vec<ItemChange> = inventory::modified_changes(world, player, &updated);
    inventory::send_inventory_update(world, player, changes);
}
