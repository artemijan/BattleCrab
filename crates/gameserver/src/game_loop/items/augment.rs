//! Augmentation (variation) flow (Java `Augment` bypass +
//! `RequestConfirmRefinerItem` / `RequestRefine` / `RequestRefineCancel`), built
//! on the [`VariationData`](crate::data::variation_data::VariationData) roll
//! engine.
//!
//! Make: `Augment 1` bypass → `ExShowVariationMakeWindow` → the client picks the
//! item + life stone ([`handle_confirm_refiner`], which echoes the stone) →
//! [`handle_refine`] rolls up to three options over any old augment, stamps
//! the variation onto the item (`ExVariationResult`), and consumes the life
//! stone, the fee item and the adena fee.
//! Cancel: `Augment 2` → `ExShowVariationCancelWindow` → [`handle_refine_cancel`]
//! charges the adena cancel fee and strips the variation.
//!
//! Every request first passes Java's layered `AbstractRefinePacket.isValid`
//! (player state, then the item, the life stone and the fee item).

use super::cursed_weapon;
use crate::data::item_data::kinds::ItemKind;
use crate::data::item_data::{ADENA_ID, SLOT_BACK};
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{player_of, send_sm_bare_to_client, send_to_client};
use crate::game_loop::items;
use crate::game_loop::items::item_mana;
use crate::game_loop::stats::options;
use crate::model::inventory::Inventory;
use crate::network::client_packets as cp;
use crate::network::server_packets as sp;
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

/// `AbstractRefinePacket.isValid(player)`: the player-state refusals, the
/// first six with their own message, the cursed weapon and an open enchant
/// request or transaction silently. Java's attribute-enchant request cannot
/// open on this dist.
fn is_valid_player(world: &World, client_id: u32, player: i32) -> bool {
    use crate::game_loop::helpers;
    let refuse = |sm: Option<i16>| {
        if let Some(sm) = sm {
            send_sm_bare_to_client(world, client_id, sm);
        }
        false
    };
    if helpers::is_in_store_mode(world, player) {
        return refuse(Some(
            sp::sm_ids::YOU_CANNOT_AUGMENT_ITEMS_WHILE_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP_IS_IN_OPERATION,
        ));
    }
    if world
        .objects
        .has_component::<crate::model::components::commerce::Trade>(&player)
    {
        return refuse(Some(
            sp::sm_ids::YOU_CANNOT_AUGMENT_ITEMS_WHILE_ENGAGED_IN_TRADE_ACTIVITIES,
        ));
    }
    if helpers::is_dead(world, player) {
        return refuse(Some(sp::sm_ids::YOU_CANNOT_AUGMENT_ITEMS_WHILE_DEAD));
    }
    if crate::game_loop::skills::abnormal::is_blocked_from_actions(world, player)
        && crate::game_loop::skills::abnormal::has_abnormal_type(world, player, "PARALYZE")
    {
        return refuse(Some(sp::sm_ids::YOU_CANNOT_AUGMENT_ITEMS_WHILE_PARALYZED));
    }
    if crate::game_loop::activities::fishing::is_fishing(world, player) {
        return refuse(Some(sp::sm_ids::YOU_CANNOT_AUGMENT_ITEMS_WHILE_FISHING));
    }
    if crate::game_loop::character::sit_stand::is_sitting(world, player) {
        return refuse(Some(sp::sm_ids::YOU_CANNOT_AUGMENT_ITEMS_WHILE_SITTING));
    }
    if cursed_weapon::is_cursed(world, player)
        || world
            .objects
            .has_component::<crate::model::components::commerce::EnchantRequest>(&player)
        || helpers::is_processing_transaction(world, player)
    {
        return false;
    }
    true
}

/// `isValid(player, item)`: the player, then the item's own refusals (all
/// silent). Ownership and location hold for anything in the inventory. No
/// Essence item is `isPvp`, so `AltAllowAugmentPvPItems` refuses nothing.
fn is_valid_item(world: &World, client_id: u32, player: i32, target_obj: i32) -> bool {
    if !is_valid_player(world, client_id, player) {
        return false;
    }
    let Some(target) = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.by_object_id(target_obj))
    else {
        return false;
    };
    if item_mana::is_shadow_item(target.mana_left) || target.is_time_limited() {
        return false;
    }
    let Some(template) = world.data.item_data.get(target.item_id) else {
        return false;
    };
    if template.is_hero_item() || template.is_common() {
        return false;
    }
    if !matches!(template.kind, ItemKind::Weapon | ItemKind::Armor) {
        return false;
    }
    // The blacklist, after every type test has passed.
    world
        .cfg
        .character
        .augmentation_black_list
        .binary_search(&target.item_id)
        .is_err()
}

/// Whether `obj` sits in the bag rather than on the paperdoll
/// (`getItemLocation() == INVENTORY`).
fn in_bag(world: &World, player: i32, obj: i32) -> bool {
    world
        .objects
        .get_component::<Inventory>(&player)
        .is_some_and(|inv| inv.by_object_id(obj).is_some() && inv.paperdoll_slot_of(obj).is_none())
}

/// `isValid(player, item, mineral)`: the life stone must be in the bag.
fn is_valid_mineral(
    world: &World,
    client_id: u32,
    player: i32,
    target_obj: i32,
    mineral_obj: i32,
) -> bool {
    is_valid_item(world, client_id, player, target_obj) && in_bag(world, player, mineral_obj)
}

/// `isValid(player, item, mineral, feeItem, fee)`: a fee row must exist
/// (checked first, so a missing one sends no player message), and a fee
/// item, when there is one, must be in the bag.
fn is_valid_fee(
    world: &World,
    client_id: u32,
    player: i32,
    target_obj: i32,
    mineral_obj: i32,
    fee_obj: Option<i32>,
    has_fee: bool,
) -> bool {
    has_fee
        && is_valid_mineral(world, client_id, player, target_obj, mineral_obj)
        && fee_obj.is_none_or(|obj| in_bag(world, player, obj))
}

/// `RequestConfirmRefinerItem` (Ex 0x27): validate the item + life stone and
/// echo the stone to the make window.
pub(crate) fn handle_confirm_refiner(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let mut r = PacketReader::new(body);
    let (Some(target_obj), Some(refiner_obj)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let Some(mineral_id) = inventory::item_id_of(world, player, refiner_obj) else {
        return;
    };
    let Some(target_item_id) = inventory::item_id_of(world, player, target_obj) else {
        return;
    };
    // `fee == null || !isValid(player, target, refiner)`.
    if world
        .data
        .variations
        .fee(target_item_id, mineral_id)
        .is_none()
        || !is_valid_mineral(world, client_id, player, target_obj, refiner_obj)
    {
        send_sm_bare_to_client(world, client_id, sp::sm_ids::THIS_IS_NOT_A_SUITABLE_ITEM);
        return;
    }
    let packet = sp::ex_put_intensive_result_for_variation_make(refiner_obj, mineral_id);
    send_to_client(world, client_id, packet);
}

/// `RequestRefine` (Ex 0x3E), Essence: roll the augment over whatever the item
/// already carries, then consume the life stone, the fee item and the adena.
pub(crate) fn handle_refine(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let mut r = PacketReader::new(body);
    let (Some(target_obj), Some(mineral_obj), Some(_is_event)) =
        (r.read_i32(), r.read_i32(), r.read_u8())
    else {
        return;
    };
    let (Some(target_item_id), Some(mineral_id)) = (
        inventory::item_id_of(world, player, target_obj),
        inventory::item_id_of(world, player, mineral_obj),
    ) else {
        return;
    };
    let Some(fee) = world
        .data
        .variations
        .fee(target_item_id, mineral_id)
        .copied()
    else {
        return;
    };

    let fail = |world: &mut World| {
        send_to_client(world, client_id, sp::ex_variation_result(0, 0, 0, false));
    };
    let refuse = |world: &mut World| {
        fail(world);
        send_sm_bare_to_client(
            world,
            client_id,
            sp::sm_ids::AUGMENTATION_FAILED_DUE_TO_INAPPROPRIATE_CONDITIONS,
        );
    };

    // The fee item is whatever stack of it the bag holds; Java checks neither
    // its count nor, past this, its id.
    let fee_obj = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.items().iter().find(|i| i.item_id == fee.item_id))
        .map(|i| i.object_id);
    if fee_obj.is_none() && fee.item_id != 0 {
        refuse(world);
        return;
    }
    if !is_valid_fee(
        world,
        client_id,
        player,
        target_obj,
        mineral_obj,
        fee_obj,
        true,
    ) {
        refuse(world);
        return;
    }
    // Essence refuses every fee without adena, the gemstone-only ones included.
    if fee.adena_fee <= 0
        || world
            .objects
            .get_component::<Inventory>(&player)
            .is_none_or(|inv| inv.count_of(ADENA_ID) < fee.adena_fee)
    {
        refuse(world);
        return;
    }

    // Roll the options (the engine reads `data.variations` while drawing
    // from the RNG — `World::roll_augment` keeps that split borrow disjoint).
    // An empty roll is option id 0 (`VariationInstance.getOption1Id`).
    let Some(rolled) = world.roll_augment(mineral_id, target_item_id) else {
        fail(world);
        return;
    };
    let mut options = rolled.map(|o| o.unwrap_or(0));

    let old = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.augmentation_of(target_obj));
    let is_cloak = world
        .data
        .item_data
        .get(target_item_id)
        .is_some_and(|t| t.body_part == SLOT_BACK);
    if let Some(old) = old
        && is_cloak
    {
        // A cloak keeps an old option the new stone left empty, and never
        // carries a third.
        for (new, old) in options.iter_mut().zip(old).take(2) {
            if *new <= 0 {
                *new = old;
            }
        }
        options[2] = 0;
    }

    // Java `Item.setAugmentation` drops a worn item's old bonuses; the new
    // ones are not applied here.
    if old.is_some()
        && world
            .objects
            .get_component::<Inventory>(&player)
            .is_some_and(|inv| inv.paperdoll_slot_of(target_obj).is_some())
    {
        options::remove_item_options(world, player, target_obj);
    }
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
        inv.set_augmentation(target_obj, mineral_id, options);
    }
    let changes = inventory::modified_changes(world, player, &[target_obj]);
    inventory::send_inventory_update(world, player, changes);
    let [option1, option2, option3] = options;
    send_to_client(
        world,
        client_id,
        sp::ex_variation_result(option1, option2, option3, true),
    );

    // Consume the life stone, the fee item and the adena.
    let mut changes = Vec::new();
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
        changes.extend(inv.remove_by_object_id(mineral_obj, 1));
        if let Some(fee_obj) = fee_obj {
            changes.extend(inv.remove_by_object_id(fee_obj, fee.item_count));
        }
        changes.extend(inv.remove_item(ADENA_ID, fee.adena_fee));
    }
    inventory::send_inventory_update(world, player, changes);
}

/// `RequestRefineCancel` (Ex 0x40): strip a weapon's augment for the adena
/// cancel fee.
pub(crate) fn handle_refine_cancel(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let Some(target_obj) = PacketReader::new(body).read_i32() else {
        return;
    };

    let fail =
        |world: &mut World| send_to_client(world, client_id, sp::ex_variation_cancel_result(false));

    let Some(target_item_id) = inventory::item_id_of(world, player, target_obj) else {
        fail(world);
        return;
    };
    // "Cannot remove augmentation from a not augmented item."
    let Some(mineral_id) = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.augment_mineral(target_obj))
    else {
        send_sm_bare_to_client(
            world,
            client_id,
            sp::sm_ids::AUGMENTATION_REMOVAL_ONLY_ON_AN_AUGMENTED_ITEM,
        );
        fail(world);
        return;
    };
    let Some(price) = world.data.variations.cancel_fee(target_item_id, mineral_id) else {
        fail(world);
        return;
    };
    if price < 0 {
        fail(world);
        return;
    }
    // `reduceAdena(FEE, price, item, true)`: the fee is charged (and reported)
    // before anything else is touched.
    let held = world
        .objects
        .get_component::<Inventory>(&player)
        .map_or(0, |inv| inv.count_of(ADENA_ID));
    if held < price
        || (price > 0 && !inventory::take_items(world, client_id, player, ADENA_ID, price))
    {
        fail(world);
        send_sm_bare_to_client(world, client_id, sp::sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA);
        return;
    }
    // "unequip item": an augmented item that is worn comes off first.
    let worn_part = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.paperdoll_slot_of(target_obj))
        .and_then(crate::model::inventory::PaperdollSlot::from_index)
        .map(Inventory::body_part_of_slot);
    if let Some(part) = worn_part {
        let changed = world
            .objects
            .get_component_mut::<Inventory>(&player)
            .map(|inv| inv.unequip_body_part(part))
            .unwrap_or_default();
        items::finish_equip_change(world, client_id, player, &changed);
    }
    // Java `Item.setAugmentation(null)` removes the bonuses first — read the
    // option ids off the item *before* they are wiped, or nothing is removed
    // and the modifiers linger on an item that is no longer augmented.
    options::remove_item_options(world, player, target_obj);
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
        inv.remove_augmentation(target_obj);
    }
    send_to_client(world, client_id, sp::ex_variation_cancel_result(true));
    inventory::send_inventory_item_list(world, player);
}

/// `RequestConfirmTargetItem` (ex 0x26): the player dropped a weapon into the
/// augment window's first slot. Java validates that the item *has* fee data
/// (i.e. is augmentable) and echoes it back; an unsuitable item gets
/// `THIS_IS_NOT_A_SUITABLE_ITEM` and no echo.
pub(crate) fn handle_confirm_target_item(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let Some(target_obj) = PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(item_id) = inventory::item_id_of(world, player, target_obj) else {
        return;
    };
    // Java `VariationData.hasFeeData(itemId)` — any mineral will do.
    if !world.data.variations.has_fee_data(item_id) {
        send_sm_bare_to_client(world, client_id, sp::sm_ids::THIS_IS_NOT_A_SUITABLE_ITEM);
        return;
    }
    // `isValid(player, item)`; an augmented item gets its own message (after
    // whatever player-state message `isValid` already sent).
    if !is_valid_item(world, client_id, player, target_obj) {
        let augmented = world
            .objects
            .get_component::<Inventory>(&player)
            .is_some_and(|inv| inv.augmentation_of(target_obj).is_some());
        let sm = if augmented {
            sp::sm_ids::ONCE_AN_ITEM_IS_AUGMENTED_IT_CANNOT_BE_AUGMENTED_AGAIN
        } else {
            sp::sm_ids::THIS_IS_NOT_A_SUITABLE_ITEM
        };
        send_sm_bare_to_client(world, client_id, sm);
        return;
    }
    send_to_client(
        world,
        client_id,
        sp::ex_put_item_result_for_variation_make(target_obj, item_id),
    );
}

/// `RequestConfirmGemStone` (ex 0x28): the player dropped the gemstone fee in.
/// Java re-validates the whole triple (weapon, life stone, gemstone) and echoes
/// the fee back; the port re-uses the same fee resolution the refiner step does.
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
    let (Some(mineral_id), Some(gemstone_id)) = (
        inventory::item_id_of(world, player, mineral_obj),
        inventory::item_id_of(world, player, fee_obj),
    ) else {
        return;
    };
    let Some(target_item_id) = inventory::item_id_of(world, player, target_obj) else {
        return;
    };
    let fee = world
        .data
        .variations
        .fee(target_item_id, mineral_id)
        .copied();
    let Some(fee) = fee.filter(|_| {
        is_valid_fee(
            world,
            client_id,
            player,
            target_obj,
            mineral_obj,
            Some(fee_obj),
            true,
        )
    }) else {
        send_sm_bare_to_client(world, client_id, sp::sm_ids::THIS_IS_NOT_A_SUITABLE_ITEM);
        return;
    };
    // Essence checks only the count the client claims, not the gemstone's id.
    if fee_count != fee.item_count {
        send_sm_bare_to_client(world, client_id, sp::sm_ids::GEMSTONE_QUANTITY_IS_INCORRECT);
        return;
    }
    send_to_client(
        world,
        client_id,
        sp::ex_put_commission_result_for_variation_make(fee_obj, gemstone_id, fee_count),
    );
}

/// `RequestConfirmCancelItem` (ex 0x3F): the player dropped an augmented item
/// into the *cancel* window. Java refuses a non-augmented item with
/// `AUGMENTATION_REMOVAL_CAN_ONLY_BE_DONE_ON_AN_AUGMENTED_ITEM`, else echoes it
/// back with its two option ids and the adena price.
pub(crate) fn handle_confirm_cancel_item(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let Some(target_obj) = PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(item_id) = inventory::item_id_of(world, player, target_obj) else {
        return;
    };
    let Some([option1, option2, option3]) = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.augmentation_of(target_obj))
    else {
        send_sm_bare_to_client(
            world,
            client_id,
            sp::sm_ids::AUGMENTATION_REMOVAL_ONLY_ON_AN_AUGMENTED_ITEM,
        );
        return;
    };
    let mineral_id = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.augment_mineral(target_obj))
        .unwrap_or(0);
    let Some(price) = world.data.variations.cancel_fee(item_id, mineral_id) else {
        send_sm_bare_to_client(world, client_id, sp::sm_ids::THIS_IS_NOT_A_SUITABLE_ITEM);
        return;
    };
    send_to_client(
        world,
        client_id,
        sp::ex_put_item_result_for_variation_cancel(
            target_obj, item_id, option1, option2, option3, price,
        ),
    );
}
