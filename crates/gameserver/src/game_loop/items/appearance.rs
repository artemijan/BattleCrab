//! Appearance stones: Java's `Appearance` item handler,
//! `ShapeShiftingItemRequest`, `AppearanceStone.checkConditions` and
//! `findVisualChange`, and the four requests 0xD0:0xC7–0xCA
//! (`RequestExTryToPutShapeShiftingTargetItem`,
//! `RequestExTryToPutShapeShiftingEnchantSupportItem`,
//! `RequestExCancelShape_Shifting_Item`, `RequestShapeShiftingItem`). The
//! stones are `data::appearance_data`.
//!
//! Using a stone opens the window (`ExChooseShapeShiftingItem`). The client
//! puts the target in (0xC7, answered with the cost), then for a normal or
//! blessed stone the item whose look is taken (0xC8), then asks for the
//! change (0xCA). The look goes on the item (`ItemInstance::visual_id`),
//! which the item lists, the paperdoll and the shortcuts show. A look also
//! stops the item from dropping (`Item.isDropable`). The dist has two
//! stones: the restore scroll 94041 and the fixed emerald weapon stone 94042.
//!
//! Java quirks kept:
//! - The handler checks for an open appearance request but not for an
//!   enchant window. With one open, `addRequest` refuses the new request
//!   in silence and the window opens anyway; every request after it then
//!   finds no request.
//! - A fixed stone whose `<visual>` rows hold no match for the weapon still
//!   passes the conditions (only an `ALL` stone looks the rows up). The
//!   change then spends the stone, changes nothing and answers success with
//!   look 0. On the emerald stone that is any rapier, ancient sword, pistol,
//!   one-handed crossbow and so on.
//! - A refused extraction item for a condition the stone puts on the target
//!   answers with the *target* failure packet.
//! - The restore resets the look as a lifetime end does, with the reset
//!   line: "$s1: the item's temporary appearance has been reset." (or the
//!   enchanted form), an `InventoryUpdate` and the user info. Then comes the
//!   change's own update.
//! - The extraction item is in the change's `InventoryUpdate` as modified,
//!   even when a normal stone destroyed it.
//! - The adena is taken with no line, though the cost is 0 on both dist
//!   stones.
//!
//! Differences:
//! - Java holds the request's items by reference and checks their owner,
//!   then looks the stone up again. Here a stone that left the bag fails at
//!   the second lookup, where Java's would fail at the owner check when it
//!   changed hands. Trades, drops and destroys all refuse during an item
//!   request.
//! - The reset broadcasts the full user info, not the `APPAREANCE` part.
//!
//! SKIP(census):
//! - The race leg of `Item.getVisualId` and the visual set skills
//!   (`applyVisualSetSkills` and the equip hooks). No dist stone lists a
//!   race, and no armor set holds a stone's look.
//! - The lifetime (`ItemAppearanceTaskManager`): no dist stone has one.
//! - The handler's guardian branch: the pet window takes no stone.
//! - `isUsing` (`Player.isProcessingItem`), which no request in the port
//!   models yet.

use commons::network::PacketReader;
use commons::system_messages::SmParam;

use crate::data::appearance_data::{
    AppearanceStone, AppearanceTargetType, AppearanceType, HandType, MagicType,
};
use crate::data::item_data::kinds::{ArmorType, CrystalType, ItemKind, WeaponType};
use crate::data::item_data::{
    ADENA_ID, SLOT_CHEST, SLOT_FULL_ARMOR, SLOT_HAIR, SLOT_HAIR2, SLOT_HAIRALL, SLOT_LR_HAND,
    SLOT_R_HAND,
};
use crate::enums::InventorySlot;
use crate::game_loop::character::inventory;
use crate::game_loop::character::player_info::broadcast_user_info;
use crate::game_loop::helpers::{
    self, player_of, send_message, send_sm_bare_to_client, send_sm_to_client, send_to_client,
};
use crate::model::components::commerce::ShapeShiftRequest;
use crate::model::inventory::{Inventory, ItemChange};
use crate::network::server_packets::{self as sp, sm_ids};
use crate::world::World;

/// What the checks read off an item in the bag.
#[derive(Debug, Clone, Copy)]
struct Facts {
    object_id: i32,
    item_id: i32,
    kind: ItemKind,
    weapon_type: WeaponType,
    armor_type: ArmorType,
    /// `getItemType()`, as the kind and the type's ordinal.
    item_type: (ItemKind, i32),
    body_part: i64,
    crystal: CrystalType,
    magic_weapon: bool,
    appearanceable: bool,
    visual_id: i32,
    enchant: i32,
    /// The paperdoll slot, `None` when not worn.
    slot: Option<usize>,
}

impl Facts {
    fn is_hair(&self) -> bool {
        matches!(self.body_part, SLOT_HAIR | SLOT_HAIR2 | SLOT_HAIRALL)
    }
}

/// The facts of `object_id` in the player's bag, `None` when it is not there.
fn facts(world: &World, player: i32, object_id: i32) -> Option<Facts> {
    let inv = world.objects.get_component::<Inventory>(&player)?;
    let item = inv.by_object_id(object_id)?;
    let t = world.data.item_data.get(item.item_id)?;
    let weapon_type = world.data.item_data.weapon_type(item.item_id);
    let armor_type = world.data.item_data.armor_type(item.item_id);
    let sub = match t.kind {
        ItemKind::Weapon => weapon_type as i32,
        ItemKind::Armor => armor_type as i32,
        ItemKind::Etc => t.etc_item_type as i32,
    };
    Some(Facts {
        object_id,
        item_id: item.item_id,
        kind: t.kind,
        weapon_type,
        armor_type,
        item_type: (t.kind, sub),
        body_part: t.body_part,
        crystal: t.crystal_type,
        magic_weapon: t.is_magic_weapon,
        appearanceable: t.is_appearanceable,
        visual_id: item.visual_id,
        enchant: item.enchant_level,
        slot: inv.paperdoll_slot_of(object_id),
    })
}

/// The id of the item `object_id` in the bag.
fn item_id_in_bag(world: &World, player: i32, object_id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.by_object_id(object_id))
        .map(|it| it.item_id)
}

/// The open request, `None` when there is none or the player is busy
/// (`isInStoreMode`, `isCrafting`, `isProcessingRequest`,
/// `isProcessingTransaction`).
fn usable_request(world: &World, player: i32) -> Option<ShapeShiftRequest> {
    let request = *world.objects.get_component::<ShapeShiftRequest>(&player)?;
    let busy = helpers::is_in_store_mode(world, player)
        || crate::game_loop::commerce::crafting::is_crafting(world, player)
        || crate::game_loop::npc::fake_player::is_processing_request(world, player)
        || helpers::is_processing_transaction(world, player);
    (!busy).then_some(request)
}

fn remove_request(world: &mut World, player: i32) {
    world.objects.remove_component::<ShapeShiftRequest>(&player);
}

/// The stone of the request, by its item id, when it is still in the bag
/// and is a stone.
fn stone_of(world: &World, player: i32, request: &ShapeShiftRequest) -> Option<AppearanceStone> {
    let stone_id = item_id_in_bag(world, player, request.stone_oid)?;
    world.data.appearance.get(stone_id).cloned()
}

/// `Appearance.onItemUse` for a player.
pub(crate) fn use_stone(
    world: &mut World,
    client_id: u32,
    player: i32,
    stone_oid: i32,
    stone_item_id: i32,
) -> bool {
    if world.objects.has_component::<ShapeShiftRequest>(&player) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::APPEARANCE_MODIFICATION_OR_RESTORATION_IN_PROGRESS_PLEASE_TRY_AGAIN_AFTER_COMPLETING_THIS_TASK,
        );
        return false;
    }
    let Some(stone) = world.data.appearance.get(stone_item_id).cloned() else {
        send_message(
            world,
            client_id,
            "This item is either not an appearance stone or is currently not handled!",
        );
        return false;
    };
    // `addRequest`: `canWorkWith` refuses next to another item request.
    if !helpers::has_item_request(world, player) {
        world.objects.add_components(
            &player,
            ShapeShiftRequest {
                stone_oid,
                extract_oid: 0,
            },
        );
    }
    // `ExChooseShapeShiftingItem`'s `findFirst().get()` throws on a stone
    // with no target type, so nothing is sent.
    if stone.target_types.is_empty() {
        return false;
    }
    let target_type = if stone.target_types.len() > 1 {
        AppearanceTargetType::All
    } else {
        stone.first_target_type()
    };
    send_to_client(
        world,
        client_id,
        sp::ex_choose_shape_shifting_item(target_type as i32, stone.kind as i32, stone.id),
    );
    true
}

/// `AppearanceStone.checkConditions`: whether `target` may take the stone,
/// with the line of the refusal.
fn check_conditions(
    world: &World,
    client_id: u32,
    player: i32,
    stone: &AppearanceStone,
    target: &Facts,
) -> bool {
    let refuse = |id: i16| {
        send_sm_bare_to_client(world, client_id, id);
        false
    };
    if stone.target_types.is_empty() {
        return false;
    }
    let race = helpers::player(world, player).map_or(0, |p| p.race);
    if target.slot.is_some()
        && (stone.races_not.contains(&race)
            || (!stone.races.is_empty() && !stone.races.contains(&race)))
    {
        return refuse(
            sm_ids::YOU_CANNOT_MODIFY_AN_EQUIPPED_ITEM_INTO_THE_APPEARANCE_OF_AN_UNEQUIPPABLE_ITEM_PLEASE_CHECK_RACE_GENDER_RESTRICTIONS_YOU_CAN_MODIFY_THE_APPEARANCE_IF_YOU_UNEQUIP_THE_ITEM,
        );
    }
    let has = |t: AppearanceTargetType| stone.target_types.contains(&t);
    if stone.kind == AppearanceType::Restore {
        if target.visual_id == 0 {
            return refuse(sm_ids::YOU_CANNOT_RESTORE_ITEMS_THAT_HAVE_NOT_BEEN_MODIFIED);
        }
        let wrong_kind = match target.kind {
            ItemKind::Weapon => !has(AppearanceTargetType::Weapon),
            ItemKind::Armor => !has(AppearanceTargetType::Armor) && !target.is_hair(),
            ItemKind::Etc => !has(AppearanceTargetType::Accessory),
        };
        if wrong_kind || (target.is_hair() && !has(AppearanceTargetType::Accessory)) {
            return refuse(sm_ids::THIS_ITEM_DOES_NOT_MEET_REQUIREMENTS);
        }
    } else {
        match stone.first_target_type() {
            AppearanceTargetType::None => return false,
            AppearanceTargetType::Weapon => {
                if target.kind != ItemKind::Weapon {
                    return refuse(sm_ids::WEAPONS_ONLY);
                }
                if target.crystal == CrystalType::None {
                    return refuse(sm_ids::YOU_CANNOT_MODIFY_OR_RESTORE_NO_GRADE_ITEMS);
                }
            }
            AppearanceTargetType::Armor => {
                if target.kind != ItemKind::Armor {
                    return refuse(sm_ids::ARMOR_ONLY);
                }
                if target.crystal == CrystalType::None {
                    return refuse(sm_ids::YOU_CANNOT_MODIFY_OR_RESTORE_NO_GRADE_ITEMS);
                }
            }
            AppearanceTargetType::Accessory => {
                if !target.is_hair() {
                    return refuse(sm_ids::HEAD_ACCESSORIES_ONLY);
                }
            }
            AppearanceTargetType::All => {
                if (!stone.crystal_types.is_empty()
                    && !stone.crystal_types.contains(&target.crystal))
                    || find_visual_change(stone, target).is_none()
                {
                    return refuse(sm_ids::THIS_ITEM_DOES_NOT_MEET_REQUIREMENTS);
                }
                return true;
            }
        }
    }
    if !stone.crystal_types.is_empty() && !stone.crystal_types.contains(&target.crystal) {
        return refuse(sm_ids::THIS_ITEM_DOES_NOT_MEET_REQUIREMENTS);
    }
    if target.kind == ItemKind::Armor
        && !stone.body_parts.is_empty()
        && !stone.body_parts.contains(&target.body_part)
    {
        return refuse(sm_ids::THIS_ITEM_DOES_NOT_MEET_REQUIREMENTS);
    }
    if stone.weapon_type != WeaponType::None {
        if !weapon_type_matches(stone.weapon_type, target) {
            return refuse(sm_ids::THIS_ITEM_CANNOT_BE_EXTRACTED);
        }
        if !hand_matches(stone.hand_type, target) || !magic_matches(stone.magic_type, target) {
            return refuse(sm_ids::THIS_ITEM_DOES_NOT_MEET_REQUIREMENTS);
        }
    }
    if !armor_type_matches(stone.armor_type, target) {
        return refuse(sm_ids::THIS_ITEM_DOES_NOT_MEET_REQUIREMENTS);
    }
    true
}

/// The weapon type leg: the same type, or for `CROSSBOW` either crossbow.
fn weapon_type_matches(wanted: WeaponType, target: &Facts) -> bool {
    if target.kind == ItemKind::Weapon && target.weapon_type == wanted {
        return true;
    }
    wanted == WeaponType::Crossbow
        && target.kind == ItemKind::Weapon
        && matches!(
            target.weapon_type,
            WeaponType::Crossbow | WeaponType::TwoHandCrossbow
        )
}

fn hand_matches(hand: HandType, target: &Facts) -> bool {
    match hand {
        HandType::OneHanded => target.body_part == SLOT_R_HAND,
        HandType::TwoHanded => target.body_part == SLOT_LR_HAND,
        HandType::None => true,
    }
}

fn magic_matches(magic: MagicType, target: &Facts) -> bool {
    match magic {
        MagicType::Magical => target.magic_weapon,
        MagicType::Physical => !target.magic_weapon,
        MagicType::None => true,
    }
}

/// The armor type leg: only `SHIELD` and `SIGIL` are checked.
fn armor_type_matches(wanted: ArmorType, target: &Facts) -> bool {
    match wanted {
        ArmorType::Shield | ArmorType::Sigil => {
            target.kind == ItemKind::Armor && target.armor_type == wanted
        }
        _ => true,
    }
}

/// `AppearanceStone.findVisualChange`: the first `<visual>` row the target
/// fits, in file order.
fn find_visual_change(stone: &AppearanceStone, target: &Facts) -> Option<i32> {
    stone
        .visuals
        .iter()
        .find(|h| {
            if target.kind == ItemKind::Armor && h.body_part != 0 && target.body_part != h.body_part
            {
                return false;
            }
            if h.weapon_type != WeaponType::None
                && (!weapon_type_matches(h.weapon_type, target)
                    || !hand_matches(h.hand_type, target)
                    || !magic_matches(h.magic_type, target))
            {
                return false;
            }
            armor_type_matches(h.armor_type, target)
        })
        .map(|h| h.visual_id)
}

/// The checks the extraction item must pass against the target: the same
/// item type, another item, the same body part (a full armor counts for a
/// chest) and no higher grade. `Err` is which one failed.
enum ExtractFit {
    Fits,
    Mismatch,
    HigherGrade,
}

fn extract_fit(extract: &Facts, target: &Facts) -> ExtractFit {
    if extract.item_type != target.item_type
        || extract.item_id == target.item_id
        || extract.object_id == target.object_id
        || (extract.body_part != target.body_part
            && (extract.body_part != SLOT_FULL_ARMOR || target.body_part != SLOT_CHEST))
    {
        return ExtractFit::Mismatch;
    }
    if extract.crystal.level() > target.crystal.level() {
        return ExtractFit::HigherGrade;
    }
    ExtractFit::Fits
}

/// The line every request opens with when there is no request or the player
/// is busy.
fn refuse_busy(world: &World, client_id: u32) {
    send_sm_bare_to_client(
        world,
        client_id,
        sm_ids::YOU_CANNOT_USE_THIS_SYSTEM_DURING_TRADING_PRIVATE_STORE_AND_WORKSHOP_SETUP,
    );
}

/// `RequestExTryToPutShapeShiftingTargetItem` (0xC7): `d targetObjectId`.
pub(crate) fn handle_put_target(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let Some(target_oid) = PacketReader::new(body).read_i32() else {
        return;
    };
    let failed = sp::ex_put_shape_shifting_target_item_result(sp::SHAPE_SHIFT_FAILED, 0);
    let Some(request) = usable_request(world, player) else {
        send_to_client(world, client_id, failed);
        refuse_busy(world, client_id);
        return;
    };
    let Some(target) = facts(world, player, target_oid) else {
        send_to_client(world, client_id, failed);
        remove_request(world, player);
        return;
    };
    if !target.appearanceable {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THIS_ITEM_CANNOT_BE_MODIFIED_OR_RESTORED,
        );
        send_to_client(world, client_id, failed);
        return;
    }
    let Some(stone) = stone_of(world, player, &request) else {
        send_to_client(world, client_id, failed);
        remove_request(world, player);
        return;
    };
    if !check_conditions(world, client_id, player, &stone, &target) {
        send_to_client(world, client_id, failed);
        return;
    }
    send_to_client(
        world,
        client_id,
        sp::ex_put_shape_shifting_target_item_result(sp::SHAPE_SHIFT_SUCCESS, stone.cost.into()),
    );
}

/// `RequestExTryToPutShapeShiftingEnchantSupportItem` (0xC8):
/// `d targetObjectId, d extractObjectId`.
pub(crate) fn handle_put_extract(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let mut r = PacketReader::new(body);
    let (Some(target_oid), Some(extract_oid)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let failed = || sp::ex_put_shape_shifting_extraction_item_result(sp::SHAPE_SHIFT_FAILED);
    let Some(request) = usable_request(world, player) else {
        refuse_busy(world, client_id);
        return;
    };
    let (Some(target), Some(extract)) = (
        facts(world, player, target_oid),
        facts(world, player, extract_oid),
    ) else {
        remove_request(world, player);
        return;
    };
    if !extract.appearanceable {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THIS_ITEM_DOES_NOT_MEET_REQUIREMENTS,
        );
        send_to_client(world, client_id, failed());
        return;
    }
    let Some(stone) = stone_of(world, player, &request) else {
        remove_request(world, player);
        return;
    };
    if matches!(stone.kind, AppearanceType::Restore | AppearanceType::Fixed) {
        remove_request(world, player);
        return;
    }
    if extract.visual_id > 0 {
        send_to_client(world, client_id, failed());
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_EXTRACT_FROM_A_MODIFIED_ITEM,
        );
        remove_request(world, player);
        return;
    }
    match extract_fit(&extract, &target) {
        ExtractFit::Mismatch => {
            send_sm_bare_to_client(
                world,
                client_id,
                sm_ids::THIS_ITEM_DOES_NOT_MEET_REQUIREMENTS,
            );
            send_to_client(world, client_id, failed());
            return;
        }
        ExtractFit::HigherGrade => {
            send_sm_bare_to_client(
                world,
                client_id,
                sm_ids::YOU_CANNOT_EXTRACT_FROM_ITEMS_THAT_ARE_HIGHER_GRADE_THAN_ITEMS_TO_BE_MODIFIED,
            );
            send_to_client(world, client_id, failed());
            return;
        }
        ExtractFit::Fits => {}
    }
    if !check_conditions(world, client_id, player, &stone, &target) {
        send_to_client(
            world,
            client_id,
            sp::ex_put_shape_shifting_target_item_result(sp::SHAPE_SHIFT_FAILED, 0),
        );
        return;
    }
    if let Some(q) = world
        .objects
        .get_component_mut::<ShapeShiftRequest>(&player)
    {
        q.extract_oid = extract_oid;
    }
    send_to_client(
        world,
        client_id,
        sp::ex_put_shape_shifting_extraction_item_result(sp::SHAPE_SHIFT_SUCCESS),
    );
}

/// `RequestExCancelShape_Shifting_Item` (0xC9): the request goes and the
/// window gets a failure.
pub(crate) fn handle_cancel(world: &mut World, client_id: u32) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    remove_request(world, player);
    send_to_client(
        world,
        client_id,
        sp::ex_shape_shifting_result(sp::SHAPE_SHIFT_FAILED, 0, 0),
    );
}

/// `RequestShapeShiftingItem` (0xCA): `d targetObjectId`.
pub(crate) fn handle_shape_shift(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let Some(target_oid) = PacketReader::new(body).read_i32() else {
        return;
    };
    let close = |world: &mut World| {
        send_to_client(
            world,
            client_id,
            sp::ex_shape_shifting_result(sp::SHAPE_SHIFT_CLOSE, 0, 0),
        );
        remove_request(world, player);
    };
    let Some(request) = usable_request(world, player) else {
        send_to_client(
            world,
            client_id,
            sp::ex_shape_shifting_result(sp::SHAPE_SHIFT_CLOSE, 0, 0),
        );
        refuse_busy(world, client_id);
        return;
    };
    let Some(target) = facts(world, player, target_oid) else {
        return close(world);
    };
    if !target.appearanceable {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THIS_ITEM_CANNOT_BE_MODIFIED_OR_RESTORED,
        );
        return close(world);
    }
    let Some(stone) = stone_of(world, player, &request) else {
        return close(world);
    };
    if !check_conditions(world, client_id, player, &stone, &target) {
        return close(world);
    }
    let mut extract = None;
    let mut extract_item_id = 0;
    if !matches!(stone.kind, AppearanceType::Restore | AppearanceType::Fixed) {
        let Some(e) = facts(world, player, request.extract_oid) else {
            return close(world);
        };
        if !e.appearanceable
            || e.visual_id > 0
            || !matches!(extract_fit(&e, &target), ExtractFit::Fits)
        {
            return close(world);
        }
        extract_item_id = e.item_id;
        extract = Some(e);
    }
    let cost = i64::from(stone.cost);
    if cost > inventory::adena(world, player) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_MODIFY_AS_YOU_DO_NOT_HAVE_ENOUGH_ADENA,
        );
        return close(world);
    }

    // The extraction item of a normal stone, the stone and the adena.
    let mut extract_snapshot = extract.and_then(|e| {
        world
            .objects
            .get_component::<Inventory>(&player)
            .and_then(|inv| inv.by_object_id(e.object_id).copied())
    });
    if stone.kind == AppearanceType::Normal
        && let Some(e) = extract
    {
        let destroyed = world
            .objects
            .get_component_mut::<Inventory>(&player)
            .and_then(|inv| inv.remove_by_object_id(e.object_id, 1));
        if destroyed.is_none() {
            send_to_client(
                world,
                client_id,
                sp::ex_shape_shifting_result(sp::SHAPE_SHIFT_FAILED, 0, 0),
            );
            remove_request(world, player);
            return;
        }
        if let Some(inv) = world.objects.get_component::<Inventory>(&player)
            && let Some(left) = inv.by_object_id(e.object_id)
        {
            extract_snapshot = Some(*left);
        }
    }
    let stone_change = world
        .objects
        .get_component_mut::<Inventory>(&player)
        .and_then(|inv| inv.remove_by_object_id(request.stone_oid, 1));
    if cost > 0 {
        let adena_change = world
            .objects
            .get_component_mut::<Inventory>(&player)
            .and_then(|inv| {
                let oid = inv.first_of_item(ADENA_ID)?.object_id;
                inv.remove_by_object_id(oid, cost)
            });
        if let Some(change) = adena_change {
            inventory::send_inventory_update(world, player, vec![change]);
        }
    }

    match stone.kind {
        AppearanceType::Restore => {
            set_look(world, player, target_oid, 0, 0);
            announce_reset(world, client_id, player, &target);
        }
        AppearanceType::Normal | AppearanceType::Blessed => {
            let stone_id = target_stone_id(world, player, target_oid);
            set_look(world, player, target_oid, extract_item_id, stone_id);
        }
        AppearanceType::Fixed => {
            let look = if stone.visuals.is_empty() {
                Some(stone.visual_id)
            } else {
                find_visual_change(&stone, &target)
            };
            if let Some(look) = look {
                extract_item_id = look;
                set_look(world, player, target_oid, look, stone.id);
            }
        }
        AppearanceType::None => {}
    }
    let (visual_id, stone_id) = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.by_object_id(target_oid))
        .map_or((0, 0), |it| (it.visual_id, it.visual_stone_id));
    let _ = world.db.send(crate::db::DbCommand::SetItemVisual {
        object_id: target_oid,
        visual_id,
        stone_id,
    });

    let mut changes = Vec::new();
    if let Some(it) = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.by_object_id(target_oid).copied())
    {
        changes.push(ItemChange::Modified(it));
    }
    if let Some(it) = extract_snapshot {
        changes.push(ItemChange::Modified(it));
    }
    if let Some(change) = stone_change {
        changes.push(change);
    }
    inventory::send_inventory_update(world, player, changes);

    remove_request(world, player);
    send_to_client(
        world,
        client_id,
        sp::ex_shape_shifting_result(sp::SHAPE_SHIFT_SUCCESS, target.item_id, extract_item_id),
    );
    if let Some(slot) = target.slot {
        broadcast_user_info(world, player);
        send_equip_slot(world, client_id, player, slot);
    }
    if let Some(inv) = world.objects.get_component::<Inventory>(&player) {
        send_to_client(
            world,
            client_id,
            crate::network::enter_world::ex_adena_inven_count(inv),
        );
    }
}

/// The stone id the item already carries: a normal or blessed change sets
/// the look alone.
fn target_stone_id(world: &World, player: i32, object_id: i32) -> i32 {
    world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.by_object_id(object_id))
        .map_or(0, |it| it.visual_stone_id)
}

/// The item's look and stone.
fn set_look(world: &mut World, player: i32, object_id: i32, visual_id: i32, stone_id: i32) {
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
        inv.set_visual(object_id, visual_id, stone_id);
    }
}

/// `onVisualLifeTimeEnd(true)` for the restore: the reset item's update,
/// the user info and the reset line.
fn announce_reset(world: &mut World, client_id: u32, player: i32, target: &Facts) {
    if let Some(it) = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.by_object_id(target.object_id).copied())
    {
        inventory::send_inventory_update(world, player, vec![ItemChange::Modified(it)]);
    }
    broadcast_user_info(world, player);
    if target.enchant > 0 {
        send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_S2_THE_ITEM_S_TEMPORARY_APPEARANCE_HAS_BEEN_RESET,
            &[
                SmParam::Int(target.enchant),
                SmParam::ItemName(target.item_id),
            ],
        );
    } else {
        send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_THE_ITEM_S_TEMPORARY_APPEARANCE_HAS_BEEN_RESET,
            &[SmParam::ItemName(target.item_id)],
        );
    }
}

/// `ExUserInfoEquipSlot` with the components whose slot the target sits in.
fn send_equip_slot(world: &World, client_id: u32, player: i32, slot: usize) {
    let Some(inv) = world.objects.get_component::<Inventory>(&player) else {
        return;
    };
    let slots: Vec<InventorySlot> = InventorySlot::VALUES
        .iter()
        .copied()
        .filter(|s| s.slot() as usize == slot)
        .collect();
    send_to_client(
        world,
        client_id,
        crate::network::enter_world::ex_user_info_equip_slots(
            player,
            inv,
            world.cfg.transmog.enabled,
            crate::game_loop::character::character_style::style_look(world, player),
            &slots,
        ),
    );
}
