//! Appearance stones — Java `handlers/items/Appearance`, the four
//! `clientpackets/appearance` packets, `Item.setVisualId` /
//! `onVisualLifeTimeEnd` and `ItemAppearanceTaskManager`.
//!
//! A stone opens the shape-shifting window ([`open`]). The client then puts
//! the item to restyle ([`handle_put_target`]), for NORMAL and BLESSED stones
//! the item whose look it borrows ([`handle_put_extract`]), and applies
//! ([`handle_apply`]). The result lives on the item as
//! [`ItemAppearance`]: the visual id every item and paperdoll packet writes,
//! the FIXED stone that set it, and when a timed modification runs out.
//!
//! Deviations:
//! - Java's `getVisualId()` hides the look when the FIXED stone excludes the
//!   owner's race. The paperdoll (`CharInfo`, `ExUserInfoEquipSlot`), the
//!   shortcuts and the owner's item rows (`conditions::owner_rows`) apply it;
//!   a row of another player's item (trade, private store, mail attachment,
//!   commission listing) writes the stored id.
//! - The applied stone's `InventoryUpdate` lists a NORMAL extract item that
//!   was destroyed as removed; Java lists it as modified.
//! - A FIXED look applied to or taken off a worn item re-derives the armor-set
//!   skills the way an equip does. Java's `applyVisualSetSkills` instead adds
//!   every level of the set's skills once the set minimum is met (it skips the
//!   per-skill piece counts), until the next equip settles them (J, fixed:
//!   the per-skill piece counts are honoured at once).

use commons::network::PacketReader;

use crate::data::appearance_data::{
    AppearanceStone, AppearanceTargetType, AppearanceType, armor_fits, hand_fits, magic_fits,
};
use crate::data::item_data::kinds::{CrystalType, ItemKind, WeaponType};
use crate::data::item_data::template::ItemTemplate;
use crate::data::item_data::{ADENA_ID, SLOT_HAIR, SLOT_HAIR2, SLOT_HAIRALL};
use crate::db::ItemRow;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{
    client_for_player, player_of, send_message, send_sm_bare_to_client, send_sm_to_client,
    send_to_client,
};
use crate::game_loop::items;
use crate::model::components::commerce::ShapeShiftRequest;
use crate::model::inventory::{Inventory, ItemAppearance, ItemChange, ItemInstance};
use crate::network::server_packets::{self as sp, SmParam, sm_ids};
use crate::world::World;

/// `ItemAppearanceTaskManager`'s 1 s check, in ticks.
pub(crate) const SWEEP_PERIOD: u64 = 10;

/// `Appearance.onItemUse`: open the shape-shifting window for a stone.
///
/// Java's `addRequest` refuses quietly beside an enchant (the request cannot
/// work with another item request) and still opens the window; so does this.
pub(crate) fn open(world: &mut World, client_id: u32, player: i32, stone_oid: i32) {
    if world.objects.has_component::<ShapeShiftRequest>(&player) {
        return send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::APPEARANCE_MODIFICATION_OR_RESTORATION_IN_PROGRESS_PLEASE_TRY_AGAIN_AFTER_COMPLETING_THIS_TASK,
        );
    }
    let Some(stone_id) = inventory::item_id_of(world, player, stone_oid) else {
        return;
    };
    let Some(stone) = world.data.appearance.stone(stone_id) else {
        return send_message(
            world,
            client_id,
            "This item is either not an appearance stone or is currently not handled!",
        );
    };
    let target = if stone.target_types.len() > 1 {
        AppearanceTargetType::All
    } else {
        stone.first_target().unwrap_or_default()
    };
    let packet = sp::ex_choose_shape_shifting_item(target as i32, stone.kind as i32, stone.id);
    // Java's `addRequest` refuses the request beside another item request.
    if !crate::game_loop::helpers::has_item_request(world, player) {
        world.objects.add_components(
            &player,
            ShapeShiftRequest {
                stone_oid,
                extract_oid: 0,
            },
        );
    }
    send_to_client(world, client_id, packet);
}

/// Java's opening gate of the three window packets: no request, or the
/// player is in a store, crafting, answering a request or trading.
fn busy(world: &mut World, player: i32) -> bool {
    !world.objects.has_component::<ShapeShiftRequest>(&player)
        || world
            .objects
            .get_component::<crate::model::Player>(&player)
            .is_some_and(|p| p.store_type != 0)
        || crate::game_loop::character::requests::is_processing_request(world, player)
        || crate::game_loop::character::requests::is_processing_transaction(world, player)
}

fn request(world: &World, player: i32) -> ShapeShiftRequest {
    world
        .objects
        .get_component::<ShapeShiftRequest>(&player)
        .copied()
        .unwrap_or_default()
}

fn remove_request(world: &mut World, player: i32) {
    world.objects.remove_component::<ShapeShiftRequest>(&player);
}

fn is_equipped(world: &World, player: i32, oid: i32) -> bool {
    world
        .objects
        .get_component::<Inventory>(&player)
        .is_some_and(|inv| inv.paperdoll_slot_of(oid).is_some())
}

fn race(world: &World, player: i32) -> i32 {
    world
        .objects
        .get_component::<crate::model::Player>(&player)
        .map_or(0, |p| p.race)
}

fn is_hair(t: &ItemTemplate) -> bool {
    matches!(t.body_part, SLOT_HAIR | SLOT_HAIR2 | SLOT_HAIRALL)
}

/// `getItemType()` as a comparable value: the weapon type of a weapon, the
/// armor type of an armor, the etc type of anything else.
#[derive(PartialEq, Eq)]
enum ItemType {
    Weapon(WeaponType),
    Armor(crate::data::item_data::kinds::ArmorType),
    Etc(crate::data::item_data::kinds::EtcItemType),
}

fn item_type(world: &World, t: &ItemTemplate) -> ItemType {
    match t.kind {
        ItemKind::Weapon => ItemType::Weapon(world.data.item_data.weapon_type(t.item_id)),
        ItemKind::Armor => ItemType::Armor(world.data.item_data.armor_type(t.item_id)),
        _ => ItemType::Etc(t.etc_item_type),
    }
}

/// `CrystalType.isGreater`.
fn grade_above(a: CrystalType, b: CrystalType) -> bool {
    a.level() > b.level()
}

/// `AppearanceStone.checkConditions` — sends its own refusal message.
fn check_conditions(
    world: &World,
    client_id: u32,
    player: i32,
    stone: &AppearanceStone,
    target: &ItemInstance,
) -> bool {
    let Some(t) = world.data.item_data.get(target.item_id) else {
        return false;
    };
    let refuse = |sm: i16| {
        send_sm_bare_to_client(world, client_id, sm);
        false
    };
    let Some(first_target) = stone.first_target() else {
        return false;
    };
    let race = race(world, player);
    if is_equipped(world, player, target.object_id) && !stone.allows_race(race) {
        return refuse(
            sm_ids::YOU_CANNOT_MODIFY_AN_EQUIPPED_ITEM_INTO_THE_APPEARANCE_OF_AN_UNEQUIPPABLE_ITEM_PLEASE_CHECK_RACE_GENDER_RESTRICTIONS_YOU_CAN_MODIFY_THE_APPEARANCE_IF_YOU_UNEQUIP_THE_ITEM,
        );
    }
    let is_weapon = t.kind == ItemKind::Weapon;
    let is_armor = t.kind == ItemKind::Armor;
    let targets = |tt: AppearanceTargetType| stone.target_types.contains(&tt);
    if stone.kind == AppearanceType::Restore {
        if world.data.appearance.visual_id(&target.appearance, race) == 0 {
            return refuse(sm_ids::YOU_CANNOT_RESTORE_ITEMS_THAT_HAVE_NOT_BEEN_MODIFIED);
        }
        if (is_weapon && !targets(AppearanceTargetType::Weapon))
            || (is_armor && !targets(AppearanceTargetType::Armor) && !is_hair(t))
            || (t.kind == ItemKind::Etc && !targets(AppearanceTargetType::Accessory))
        {
            return refuse(sm_ids::THIS_ITEM_DOES_NOT_MEET_REQUIREMENTS);
        }
        if is_hair(t) && !targets(AppearanceTargetType::Accessory) {
            return refuse(sm_ids::THIS_ITEM_DOES_NOT_MEET_REQUIREMENTS);
        }
    } else {
        match first_target {
            AppearanceTargetType::None => return false,
            AppearanceTargetType::Weapon => {
                if !is_weapon {
                    return refuse(sm_ids::WEAPONS_ONLY);
                }
                if t.crystal_type == CrystalType::None {
                    return refuse(sm_ids::YOU_CANNOT_MODIFY_OR_RESTORE_NO_GRADE_ITEMS);
                }
            }
            AppearanceTargetType::Armor => {
                if !is_armor {
                    return refuse(sm_ids::ARMOR_ONLY);
                }
                if t.crystal_type == CrystalType::None {
                    return refuse(sm_ids::YOU_CANNOT_MODIFY_OR_RESTORE_NO_GRADE_ITEMS);
                }
            }
            AppearanceTargetType::Accessory => {
                if !is_hair(t) {
                    return refuse(sm_ids::HAIR_ACCESSORIES_ONLY);
                }
            }
            AppearanceTargetType::All => {
                if !stone.crystal_types.is_empty() && !stone.crystal_types.contains(&t.crystal_type)
                {
                    return refuse(sm_ids::THIS_ITEM_DOES_NOT_MEET_REQUIREMENTS);
                }
                if stone.find_visual_change(&world.data.item_data, t).is_none() {
                    return refuse(sm_ids::THIS_ITEM_DOES_NOT_MEET_REQUIREMENTS);
                }
                return true;
            }
        }
    }
    if !stone.crystal_types.is_empty() && !stone.crystal_types.contains(&t.crystal_type) {
        return refuse(sm_ids::THIS_ITEM_DOES_NOT_MEET_REQUIREMENTS);
    }
    if is_armor && !stone.body_parts.is_empty() && !stone.body_parts.contains(&t.body_part) {
        return refuse(sm_ids::THIS_ITEM_DOES_NOT_MEET_REQUIREMENTS);
    }
    if stone.weapon_type != WeaponType::None {
        let weapon_type = world.data.item_data.weapon_type(t.item_id);
        if (!is_weapon || weapon_type != stone.weapon_type)
            && (stone.weapon_type != WeaponType::Crossbow
                || (weapon_type != WeaponType::Crossbow
                    && weapon_type != WeaponType::TwoHandCrossbow))
        {
            return refuse(sm_ids::THIS_ITEM_CANNOT_BE_USED_AS_AN_APPEARANCE_WEAPON);
        }
        if !hand_fits(stone.hand_type, t.body_part)
            || !magic_fits(stone.magic_type, t.is_magic_weapon)
        {
            return refuse(sm_ids::THIS_ITEM_DOES_NOT_MEET_REQUIREMENTS);
        }
    }
    if !armor_fits(
        stone.armor_type,
        is_armor,
        world.data.item_data.armor_type(t.item_id),
    ) {
        return refuse(sm_ids::THIS_ITEM_DOES_NOT_MEET_REQUIREMENTS);
    }
    true
}

/// The stone of the open request, re-read from the inventory, with its
/// `AppearanceStone`.
fn request_stone(world: &World, player: i32) -> Option<(ItemInstance, AppearanceStone)> {
    let stone_item = crate::game_loop::character::inventory::item_copy(
        world,
        player,
        request(world, player).stone_oid,
    )?;
    let stone = world.data.appearance.stone(stone_item.item_id)?.clone();
    Some((stone_item, stone))
}

fn is_appearanceable(world: &World, item: &ItemInstance) -> bool {
    world
        .data
        .item_data
        .get(item.item_id)
        .is_some_and(|t| t.is_appearanceable)
}

/// `RequestExTryToPutShapeShiftingTargetItem` (Ex 0xC4).
pub(crate) fn handle_put_target(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let Some(target_oid) = PacketReader::new(body).read_i32() else {
        return;
    };
    let failed = |world: &World| {
        send_to_client(
            world,
            client_id,
            sp::ex_put_shape_shifting_target_item_result(sp::SHAPE_SHIFTING_FAILED, 0),
        )
    };
    if busy(world, player) {
        failed(world);
        return send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_USE_THIS_SYSTEM_DURING_TRADING_PRIVATE_STORE_AND_WORKSHOP_SETUP,
        );
    }
    let Some(target) = crate::game_loop::character::inventory::item_copy(world, player, target_oid)
    else {
        failed(world);
        return remove_request(world, player);
    };
    if !is_appearanceable(world, &target) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THIS_ITEM_CANNOT_BE_MODIFIED_OR_RESTORED,
        );
        return failed(world);
    }
    let Some((_, stone)) = request_stone(world, player) else {
        failed(world);
        return remove_request(world, player);
    };
    if !check_conditions(world, client_id, player, &stone, &target) {
        return failed(world);
    }
    send_to_client(
        world,
        client_id,
        sp::ex_put_shape_shifting_target_item_result(sp::SHAPE_SHIFTING_SUCCESS, stone.cost),
    );
}

/// `RequestExTryToPutShapeShiftingEnchantSupportItem` (Ex 0xC5): the item
/// whose look a NORMAL or BLESSED stone copies.
pub(crate) fn handle_put_extract(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let mut r = PacketReader::new(body);
    let (Some(target_oid), Some(extract_oid)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    if busy(world, player) {
        return send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_USE_THIS_SYSTEM_DURING_TRADING_PRIVATE_STORE_AND_WORKSHOP_SETUP,
        );
    }
    let failed = |world: &World| {
        send_to_client(
            world,
            client_id,
            sp::ex_put_shape_shifting_extraction_item_result(sp::SHAPE_SHIFTING_FAILED),
        )
    };
    let refuse = |world: &World, sm: i16| {
        send_sm_bare_to_client(world, client_id, sm);
        failed(world);
    };
    let (Some(target), Some(extract)) = (
        crate::game_loop::character::inventory::item_copy(world, player, target_oid),
        crate::game_loop::character::inventory::item_copy(world, player, extract_oid),
    ) else {
        return remove_request(world, player);
    };
    if !is_appearanceable(world, &extract) {
        return refuse(world, sm_ids::THIS_ITEM_DOES_NOT_MEET_REQUIREMENTS);
    }
    let Some((_, stone)) = request_stone(world, player) else {
        return remove_request(world, player);
    };
    if matches!(stone.kind, AppearanceType::Restore | AppearanceType::Fixed) {
        return remove_request(world, player);
    }
    if world
        .data
        .appearance
        .visual_id(&extract.appearance, race(world, player))
        > 0
    {
        failed(world);
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_EXTRACT_FROM_A_MODIFIED_ITEM,
        );
        return remove_request(world, player);
    }
    let (Some(tt), Some(et)) = (
        world.data.item_data.get(target.item_id),
        world.data.item_data.get(extract.item_id),
    ) else {
        return;
    };
    if item_type(world, et) != item_type(world, tt)
        || extract.item_id == target.item_id
        || extract.object_id == target.object_id
    {
        return refuse(world, sm_ids::THIS_ITEM_DOES_NOT_MEET_REQUIREMENTS);
    }
    if !body_parts_match(et, tt) {
        return refuse(world, sm_ids::THIS_ITEM_DOES_NOT_MEET_REQUIREMENTS);
    }
    if grade_above(et.crystal_type, tt.crystal_type) {
        return refuse(
            world,
            sm_ids::YOU_CANNOT_EXTRACT_FROM_ITEMS_THAT_ARE_HIGHER_GRADE_THAN_ITEMS_TO_BE_MODIFIED,
        );
    }
    if !check_conditions(world, client_id, player, &stone, &target) {
        // Java answers this one with the *target* packet's FAILED.
        return send_to_client(
            world,
            client_id,
            sp::ex_put_shape_shifting_target_item_result(sp::SHAPE_SHIFTING_FAILED, 0),
        );
    }
    if let Some(req) = world
        .objects
        .get_component_mut::<ShapeShiftRequest>(&player)
    {
        req.extract_oid = extract_oid;
    }
    send_to_client(
        world,
        client_id,
        sp::ex_put_shape_shifting_extraction_item_result(sp::SHAPE_SHIFTING_SUCCESS),
    );
}

/// Same body part, or a full armor lending its look to a chest.
fn body_parts_match(extract: &ItemTemplate, target: &ItemTemplate) -> bool {
    use crate::data::item_data::{SLOT_CHEST, SLOT_FULL_ARMOR};
    extract.body_part == target.body_part
        || (extract.body_part == SLOT_FULL_ARMOR && target.body_part == SLOT_CHEST)
}

/// `RequestExCancelShape_Shifting_Item` (Ex 0xC6).
pub(crate) fn handle_cancel(world: &mut World, client_id: u32) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    remove_request(world, player);
    send_to_client(
        world,
        client_id,
        sp::ex_shape_shifting_result(sp::SHAPE_SHIFTING_FAILED, 0, 0),
    );
}

/// `RequestShapeShiftingItem` (Ex 0xC7): pay and apply.
pub(crate) fn handle_apply(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let Some(target_oid) = PacketReader::new(body).read_i32() else {
        return;
    };
    let close = |world: &World| {
        send_to_client(
            world,
            client_id,
            sp::ex_shape_shifting_result(sp::SHAPE_SHIFTING_CLOSE, 0, 0),
        )
    };
    if busy(world, player) {
        close(world);
        return send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_USE_THIS_SYSTEM_DURING_TRADING_PRIVATE_STORE_AND_WORKSHOP_SETUP,
        );
    }
    let abort = |world: &mut World| {
        close(world);
        remove_request(world, player);
    };
    let Some(target) = crate::game_loop::character::inventory::item_copy(world, player, target_oid)
    else {
        return abort(world);
    };
    if !is_appearanceable(world, &target) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THIS_ITEM_CANNOT_BE_MODIFIED_OR_RESTORED,
        );
        return abort(world);
    }
    let Some((stone_item, stone)) = request_stone(world, player) else {
        return abort(world);
    };
    if !check_conditions(world, client_id, player, &stone, &target) {
        return abort(world);
    }
    let Some(tt) = world.data.item_data.get(target.item_id).cloned() else {
        return abort(world);
    };
    let race = race(world, player);
    let extract_oid = request(world, player).extract_oid;
    let extract = crate::game_loop::character::inventory::item_copy(world, player, extract_oid);
    let mut extract_item_id = 0;
    if !matches!(stone.kind, AppearanceType::Restore | AppearanceType::Fixed) {
        let Some(extract) = extract else {
            return abort(world);
        };
        let Some(et) = world.data.item_data.get(extract.item_id) else {
            return abort(world);
        };
        if !et.is_appearanceable
            || grade_above(et.crystal_type, tt.crystal_type)
            || world.data.appearance.visual_id(&extract.appearance, race) > 0
            || item_type(world, et) != item_type(world, &tt)
            || extract.item_id == target.item_id
            || extract.object_id == target.object_id
            || !body_parts_match(et, &tt)
        {
            return abort(world);
        }
        extract_item_id = extract.item_id;
    }
    if stone.cost > inventory::adena(world, player) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_MODIFY_AS_YOU_DO_NOT_HAVE_ENOUGH_ADENA,
        );
        return abort(world);
    }

    let mut changes = Vec::new();
    if stone.kind == AppearanceType::Normal {
        match items::destroy_item_by_object_id(world, player, extract_oid, 1) {
            Some(change) => changes.push(change),
            None => {
                send_to_client(
                    world,
                    client_id,
                    sp::ex_shape_shifting_result(sp::SHAPE_SHIFTING_FAILED, 0, 0),
                );
                return remove_request(world, player);
            }
        }
    } else if let Some(extract) = extract {
        changes.push(ItemChange::Modified(extract));
    }
    changes.extend(items::destroy_item_by_object_id(
        world,
        player,
        stone_item.object_id,
        1,
    ));
    if stone.cost > 0
        && let Some(inv) = world.objects.get_component_mut::<Inventory>(&player)
    {
        changes.extend(inv.remove_item(ADENA_ID, stone.cost));
    }

    match stone.kind {
        AppearanceType::Restore => {
            set_visual_id(world, player, target_oid, 0);
        }
        AppearanceType::Normal | AppearanceType::Blessed => {
            set_visual_id(world, player, target_oid, extract_item_id);
        }
        AppearanceType::Fixed => {
            let visual = if stone.visuals.is_empty() {
                Some(stone.visual_id)
            } else {
                stone
                    .find_visual_change(&world.data.item_data, &tt)
                    .map(|h| h.visual_id)
            };
            if let Some(visual) = visual {
                extract_item_id = visual;
                set_visual_id(world, player, target_oid, visual);
                with_appearance(world, player, target_oid, |a| a.stone_id = stone.id);
            }
            // `removeVisualSetSkills` / `applyVisualSetSkills` on a worn item.
            if is_equipped(world, player, target_oid) {
                items::armor_sets::refresh_armor_sets(world, player);
            }
        }
        AppearanceType::None => {}
    }
    if stone.kind != AppearanceType::Restore && stone.life_time_ms > 0 {
        let end = commons::util::now_millis() + stone.life_time_ms;
        with_appearance(world, player, target_oid, |a| a.life_time = end);
    }

    changes.extend(inventory::modified_changes(world, player, &[target_oid]));
    inventory::send_inventory_update(world, player, changes);
    remove_request(world, player);
    send_to_client(
        world,
        client_id,
        sp::ex_shape_shifting_result(sp::SHAPE_SHIFTING_SUCCESS, target.item_id, extract_item_id),
    );
    let slot = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.paperdoll_slot_of(target_oid));
    if let Some(slot) = slot {
        crate::game_loop::character::player_info::broadcast_user_info(world, player);
        crate::game_loop::character::player_info::send_user_info_equip_slot(
            world,
            player,
            Some(slot),
        );
    }
    if let Some(inv) = world.objects.get_component::<Inventory>(&player) {
        send_to_client(
            world,
            client_id,
            crate::network::enter_world::ex_adena_inven_count(inv),
        );
    }
}

fn with_appearance(world: &mut World, player: i32, oid: i32, f: impl FnOnce(&mut ItemAppearance)) {
    let Some(mut appearance) =
        crate::game_loop::character::inventory::item_copy(world, player, oid)
            .map(|it| it.appearance)
    else {
        return;
    };
    f(&mut appearance);
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
        inv.set_item_appearance(oid, appearance);
    }
}

/// `Item.setVisualId`: 0 ends the modification (with its messages).
fn set_visual_id(world: &mut World, player: i32, oid: i32, visual_id: i32) {
    with_appearance(world, player, oid, |a| a.visual_id = visual_id);
    if visual_id == 0 {
        end_modification(world, player, oid);
    }
}

/// `Item.onVisualLifeTimeEnd`: drop the three variables, refresh the owner and
/// tell them the item looks like itself again.
fn end_modification(world: &mut World, player: i32, oid: i32) {
    with_appearance(world, player, oid, |a| *a = ItemAppearance::default());
    // `removeVisualSetSkills`, which only acts on a worn item.
    if is_equipped(world, player, oid) {
        items::armor_sets::refresh_armor_sets(world, player);
    }
    let Some(it) = crate::game_loop::character::inventory::item_copy(world, player, oid) else {
        return;
    };
    crate::game_loop::character::player_info::broadcast_user_info_of(
        world,
        player,
        &[crate::enums::UserInfoType::Appearance],
    );
    inventory::send_inventory_update(world, player, vec![ItemChange::Modified(it)]);
    send_restored(world, player, it.item_id, it.enchant_level);
}

/// `onVisualLifeTimeEnd`'s message: the enchanted or the plain line.
fn send_restored(world: &World, player: i32, item_id: i32, enchant: i32) {
    let Some(client_id) = client_for_player(world, player) else {
        return;
    };
    if enchant > 0 {
        send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_S2_HAS_BEEN_RESTORED_TO_ITS_PREVIOUS_APPEARANCE_AS_ITS_TEMPORARY_MODIFICATION_HAS_EXPIRED,
            &[SmParam::Int(enchant), SmParam::ItemName(item_id)],
        );
    } else {
        send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_HAS_BEEN_RESTORED_TO_ITS_PREVIOUS_APPEARANCE_AS_ITS_TEMPORARY_MODIFICATION_HAS_EXPIRED,
            &[SmParam::ItemName(item_id)],
        );
    }
}

/// `ItemAppearanceTaskManager.run`: end every online modification whose
/// time is past.
pub(crate) fn sweep(world: &mut World) {
    let now = commons::util::now_millis();
    let due: Vec<(i32, i32)> = world
        .in_game_player_oids()
        .filter_map(|player| {
            let inv = world.objects.get_component::<Inventory>(&player)?;
            Some(
                inv.items()
                    .iter()
                    .filter(|it| it.appearance.life_time > 0 && now > it.appearance.life_time)
                    .map(|it| (player, it.object_id))
                    .collect::<Vec<_>>(),
            )
        })
        .flatten()
        .collect();
    for (player, oid) in due {
        end_modification(world, player, oid);
    }
    // Java's manager holds the warehoused items too, and `asPlayer()` finds
    // their online owner: the look ends on time there as well, with the
    // `UserInfo` and the message. Its `InventoryUpdate` names an item that is
    // not in the bag (J, fixed: not sent).
    let stored: Vec<(i32, i32, i32, i32)> = world
        .in_game_player_oids()
        .filter_map(|player| {
            let wh = world
                .objects
                .get_component::<crate::model::inventory::Warehouse>(&player)?;
            Some(
                wh.0.items()
                    .iter()
                    .filter(|it| it.appearance.life_time > 0 && now > it.appearance.life_time)
                    .map(|it| (player, it.object_id, it.item_id, it.enchant_level))
                    .collect::<Vec<_>>(),
            )
        })
        .flatten()
        .collect();
    for (player, oid, item_id, enchant) in stored {
        if let Some(wh) = world
            .objects
            .get_component_mut::<crate::model::inventory::Warehouse>(&player)
        {
            wh.0.set_item_appearance(oid, ItemAppearance::default());
        }
        crate::game_loop::character::player_info::broadcast_user_info_of(
            world,
            player,
            &[crate::enums::UserInfoType::Appearance],
        );
        send_restored(world, player, item_id, enchant);
    }
}

/// `Item.scheduleVisualLifeTime` at load: a modification already past its
/// time ends before the player is in the world, so without messages.
pub(crate) fn restore(row: &mut ItemRow, now_ms: i64) {
    if row.appearance.life_time > 0 && row.appearance.life_time - now_ms <= 0 {
        row.appearance = ItemAppearance::default();
    }
}

/// The ITEM-shortcut tail Java's `ShortcutInit` / `ShortcutRegister` read off
/// the item: its augment options and visual id, zeros when the item is gone.
pub(crate) fn shortcut_item_tail<'a>(
    inv: Option<&'a Inventory>,
    data: &'a crate::data::GameData,
    race: i32,
) -> impl Fn(i32) -> [i32; 3] + 'a {
    move |oid| {
        inv.and_then(|inv| inv.by_object_id(oid))
            .map_or([0; 3], |it| {
                let (option1, option2) = if it.is_augmented() {
                    (it.augment_option1, it.augment_option2)
                } else {
                    (0, 0)
                };
                [
                    option1,
                    option2,
                    data.appearance.visual_id(&it.appearance, race),
                ]
            })
    }
}

/// [`shortcut_item_tail`] for an in-game player.
pub(crate) fn player_shortcut_item_tail(
    world: &World,
    player: i32,
) -> impl Fn(i32) -> [i32; 3] + '_ {
    shortcut_item_tail(
        world.objects.get_component::<Inventory>(&player),
        &world.data,
        race(world, player),
    )
}
