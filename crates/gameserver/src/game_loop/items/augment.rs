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
//! Scope: the augment is stored, displayed (`paperdoll_augmentation` →
//! `ExUserInfoEquipSlot`), and cancellable. **Not yet**: the option *effects*
//! (the `stats/augmentation/options/*` stat/skill bonuses — a huge separate
//! data set), and `item_variations` DB persistence (augments are session-only
//! for now). The item-list mask display bit is also still 0.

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

/// The fee for augmenting `target_obj` with life stone `mineral_id`, when the
/// target may be augmented (Java `VariationData.getFee` plus
/// `AbstractRefinePacket.isValid`, narrowed). Essence dropped Salvation's
/// already-augmented refusal: a new augment replaces the old one.
fn resolve_fee(
    world: &World,
    player: i32,
    target_obj: i32,
    mineral_id: i32,
) -> Option<&crate::data::variation_data::VariationFee> {
    let inv = world.objects.get_component::<Inventory>(&player)?;
    let target = inv.by_object_id(target_obj)?;
    // `AbstractRefinePacket.isValid`: a shadow item is refused outright — its
    // own description says so ("cannot … be granted functions besides
    // enchantment"), and the augment would evaporate with the item anyway.
    if item_mana::is_shadow_item(target.mana_left) || target.is_time_limited() {
        return None;
    }
    let template = world.data.item_data.get(target.item_id)?;
    // The hero and common refusals; no Essence item is `is_pvp`, so the
    // `ALT_ALLOW_AUGMENT_PVP_ITEMS` test has nothing to refuse.
    if template.is_hero_item() || template.is_common() {
        return None;
    }
    if !matches!(template.kind, ItemKind::Weapon | ItemKind::Armor) {
        return None;
    }
    // `AbstractRefinePacket.isValid`'s last line — the blacklist check, after
    // every type test has passed.
    if world
        .cfg
        .character
        .augmentation_black_list
        .binary_search(&target.item_id)
        .is_ok()
    {
        return None;
    }
    world.data.variations.fee(target.item_id, mineral_id)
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
    if resolve_fee(world, player, target_obj, mineral_id).is_none() {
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
    // Java `AbstractRefinePacket.isValid`: no augmenting while cursed.
    if cursed_weapon::is_cursed(world, player)
        || resolve_fee(world, player, target_obj, mineral_id).is_none()
    {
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

fn refresh_slot_if_equipped(world: &mut World, player: i32, target_obj: i32, client_id: u32) {
    if world
        .objects
        .get_component::<Inventory>(&player)
        .is_some_and(|inv| inv.paperdoll_slot_of(target_obj).is_some())
    {
        items::refresh_worn_item(world, client_id, player, target_obj);
    }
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

    let (Some(target_item_id), Some(mineral_id)) = (
        inventory::item_id_of(world, player, target_obj),
        world
            .objects
            .get_component::<Inventory>(&player)
            .and_then(|inv| inv.augment_mineral(target_obj)),
    ) else {
        fail(world);
        return;
    };
    let Some(price) = world.data.variations.cancel_fee(target_item_id, mineral_id) else {
        fail(world);
        return;
    };
    if price < 0
        || !world
            .objects
            .get_component::<Inventory>(&player)
            .is_some_and(|inv| inv.count_of(ADENA_ID) >= price)
    {
        fail(world);
        return;
    }
    // Java `Item.setAugmentation(null)` removes the bonuses first — read the
    // option ids off the item *before* they are wiped, or nothing is removed
    // and the modifiers linger on an item that is no longer augmented.
    options::remove_item_options(world, player, target_obj);
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
        inv.remove_item(ADENA_ID, price);
        inv.remove_augmentation(target_obj);
    }
    send_to_client(world, client_id, sp::ex_variation_cancel_result(true));
    inventory::send_inventory_item_list(world, player);
    refresh_slot_if_equipped(world, player, target_obj, client_id);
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
    let Some(fee) = resolve_fee(world, player, target_obj, mineral_id) else {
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
