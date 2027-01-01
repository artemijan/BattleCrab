use super::cursed_weapon;
use crate::game_loop::activities::fishing;
use crate::game_loop::character::inventory;
use crate::game_loop::character::requests::is_processing_transaction;
use crate::game_loop::character::sit_stand::is_sitting;
use crate::game_loop::helpers::{
    is_dead, player_and_fields, player_and_ints, player_of, send_sm_bare_to_client, send_to_client,
};
use crate::game_loop::items::{item_mana, unequip_recording};
use crate::game_loop::quests::{self, ItemEvent};
use crate::game_loop::skills::abnormal::{has_abnormal_type, is_blocked_from_actions};
use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::commerce::{EnchantItemAttributeRequest, EnchantRequest, Trade};
use data::model::inventory::{Inventory, ItemChange, ItemInstance};
use data::variation_data::VariationFee;
use network::client_packets as cp;
use network::server_packets::{self as sp, sm_ids};

pub(crate) fn open_window(world: &mut World, client_id: u32, make: bool) {
    let packet = if make {
        sp::ex_show_variation_make_window()
    } else {
        sp::ex_show_variation_cancel_window()
    };
    send_to_client(world, client_id, packet);
}

fn in_bag(world: &World, player: i32, object_id: i32) -> bool {
    world
        .objects
        .get_component::<Inventory>(&player)
        .is_some_and(|inv| {
            inv.by_object_id(object_id).is_some() && inv.paperdoll_slot_of(object_id).is_none()
        })
}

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
    if world.objects.has_component::<EnchantRequest>(&player)
        || world
            .objects
            .has_component::<EnchantItemAttributeRequest>(&player)
    {
        return false;
    }
    !is_processing_transaction(world, player)
}

fn item_can_be_augmented(world: &World, item: &ItemInstance) -> bool {
    use data::item_data::kinds::ItemKind;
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
    world
        .cfg
        .character
        .augmentation_black_list
        .binary_search(&item.item_id)
        .is_err()
}

fn is_valid(world: &mut World, client_id: u32, player: i32, target: &ItemInstance) -> bool {
    player_can_augment(world, client_id, player) && item_can_be_augmented(world, target)
}

fn is_valid_with_mineral(
    world: &mut World,
    client_id: u32,
    player: i32,
    target: &ItemInstance,
    mineral_obj: i32,
) -> bool {
    is_valid(world, client_id, player, target) && in_bag(world, player, mineral_obj)
}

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

fn named_item(world: &World, client_id: u32, body: &[u8]) -> Option<(i32, ItemInstance)> {
    let (player, item_oid) = player_and_fields::<i32>(world, client_id, body)?;
    Some((player, inventory::item_copy(world, player, item_oid)?))
}

pub(crate) fn handle_confirm_target_item(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, target)) = named_item(world, client_id, body) else {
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
        sp::ex_put_item_result_for_variation_make(target.object_id, target.item_id),
    );
}

pub(crate) fn handle_confirm_refiner(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, [target_obj, refiner_obj])) = player_and_ints(world, client_id, body) else {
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
    let packet = sp::ex_put_intensive_result_for_variation_make(&refiner, &fee);
    send_to_client(world, client_id, packet);
}

struct RefineItems {
    player: i32,
    target: ItemInstance,
    mineral: ItemInstance,
    gemstone: ItemInstance,
    fee_count: i64,
    fee: Option<VariationFee>,
}

fn refine_items(world: &World, client_id: u32, body: &[u8]) -> Option<RefineItems> {
    let player = player_of(world, client_id)?;
    let request = cp::items::RefineRequest::read(body)?;
    let target = inventory::item_copy(world, player, request.target_obj)?;
    let mineral = inventory::item_copy(world, player, request.mineral_obj)?;
    Some(RefineItems {
        player,
        target,
        mineral,
        gemstone: inventory::item_copy(world, player, request.fee_obj)?,
        fee_count: request.fee_count,
        fee: world
            .data
            .variations
            .fee(target.item_id, mineral.item_id)
            .copied(),
    })
}

pub(crate) fn handle_confirm_gemstone(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(RefineItems {
        player,
        target,
        mineral,
        gemstone,
        fee_count,
        fee,
    }) = refine_items(world, client_id, body)
    else {
        return;
    };
    if !is_valid_with_fee(
        world,
        client_id,
        player,
        &target,
        mineral.object_id,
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
        sp::ex_put_commission_result_for_variation_make(
            gemstone.object_id,
            gemstone.item_id,
            fee_count,
        ),
    );
}

pub(crate) fn handle_refine(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(RefineItems {
        player,
        target,
        mineral,
        gemstone,
        fee_count,
        fee,
    }) = refine_items(world, client_id, body)
    else {
        return;
    };
    let target_obj = target.object_id;
    let fail =
        |world: &World| send_to_client(world, client_id, sp::ex_variation_result(0, 0, false));
    if !is_valid_with_fee(
        world,
        client_id,
        player,
        &target,
        mineral.object_id,
        &gemstone,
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
    let is_magic = world
        .data
        .item_data
        .get(target.item_id)
        .is_some_and(|t| t.is_magic_weapon);
    let Some((option1, option2)) = world.roll_augment(mineral.item_id, is_magic) else {
        fail(world);
        return;
    };

    // The unequipped items join the closing `InventoryUpdate`, after the result
    // packet.
    let mut updated = unequip_recording(world, client_id, player, target_obj);
    let Some(mineral_change) =
        inventory::remove_inventory_item_change(world, player, mineral.object_id, 1)
    else {
        return;
    };
    inventory::send_inventory_update(world, player, &[mineral_change]);
    let Some(fee_change) =
        inventory::remove_inventory_item_change(world, player, gemstone.object_id, fee_count)
    else {
        return;
    };
    inventory::send_inventory_update(world, player, &[fee_change]);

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
    inventory::send_inventory_update(world, player, &changes);
    let item_id = target.item_id;
    quests::notify_item_event(world, client_id, player, item_id, ItemEvent::Improved);
}

pub(crate) fn handle_confirm_cancel_item(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((_, target)) = named_item(world, client_id, body) else {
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
            .is_some_and(data::item_data::template::ItemTemplate::is_pvp_item);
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
        sp::ex_put_item_result_for_variation_cancel(&target, price),
    );
}

pub(crate) fn handle_refine_cancel(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, target_obj)) = player_and_fields::<i32>(world, client_id, body) else {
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
    let mut updated = unequip_recording(world, client_id, player, target_obj);
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
        inv.remove_augmentation(target_obj);
    }
    send_to_client(world, client_id, sp::ex_variation_cancel_result(true));
    if !updated.contains(&target_obj) {
        updated.push(target_obj);
    }
    let changes: Vec<ItemChange> = inventory::modified_changes(world, player, &updated);
    inventory::send_inventory_update(world, player, &changes);
}
