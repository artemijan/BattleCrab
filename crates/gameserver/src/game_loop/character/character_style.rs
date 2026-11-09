//! Character styles (`clientpackets/characterstyle`, Java `Player`'s
//! `modifyCharacterStyle` / `setActiveCharacterStyle` /
//! `getActiveCharacterStyleId` and their readers): the weapon and armor
//! looks, the kill effect and the chat background a player unlocks with
//! items, all kept in player variables.
//!
//! The variable keys are Java's enum names: `AVAILABLE_CHARACTER_STYLES_`,
//! `FAVORITE_CHARACTER_STYLES_` and `ACTIVE_CHARACTER_STYLE_` plus the
//! category, the weapon's active style with `_` and the dual inventory slot.
//!
//! Java quirks kept:
//! - `CharacterStyleDataHolder.canUse` refuses the player who matches an
//!   activatable entry.
//! - Unlocking adds the style even when it is already listed, and so does a
//!   favorite.
//! - An unknown category in select or favorite writes the `null` key.
//! - The select and unregister costs leave the bag without an
//!   `InventoryUpdate` (the inventory's own destroy sends none).
//! - Unregistering a weapon style reads the slot's active style with no
//!   default; with none set Java throws after taking the costs, so the port
//!   stops there too.
//! - The weapon look applies only to a right-hand item of the style's weapon
//!   type; the armor look to the chest.
//!
//! Difference: select's `reloadEquippedItems` (unequip and re-equip every
//! item for the listeners) is not run; the look itself only needs the
//! refreshed packets.

use commons::network::PacketReader;

use crate::data::character_styles_data::StyleCategory;
use crate::data::item_data::kinds::ItemKind;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::model::Player;
use crate::model::components::player::PlayerVariables;
use crate::model::inventory::{Inventory, PaperdollSlot, StyleLook};
use crate::network::server_packets as sp;
use crate::network::server_packets::sm_ids;
use crate::world::World;

/// `PlayerVariables.AVAILABLE_CHARACTER_STYLES`.
const AVAILABLE: &str = "AVAILABLE_CHARACTER_STYLES_";
/// `PlayerVariables.FAVORITE_CHARACTER_STYLES`.
const FAVORITE: &str = "FAVORITE_CHARACTER_STYLES_";
/// `PlayerVariables.ACTIVE_CHARACTER_STYLE`.
const ACTIVE: &str = "ACTIVE_CHARACTER_STYLE_";

/// The category as Java's string concatenation writes it.
fn name_of(category: Option<StyleCategory>) -> &'static str {
    category.map_or("null", StyleCategory::name)
}

fn int_var(vars: &PlayerVariables, key: &str) -> Option<i32> {
    vars.0.get(key).and_then(|v| v.parse().ok())
}

/// `getActiveCharacterStyleId(type, inventorySlot)`: the slot's key, then
/// the plain one.
fn active_in_slot(vars: &PlayerVariables, category: StyleCategory, slot: i32) -> i32 {
    match int_var(vars, &format!("{ACTIVE}{}_{slot}", category.name())).unwrap_or(0) {
        0 => int_var(vars, &format!("{ACTIVE}{}", category.name())).unwrap_or(0),
        id => id,
    }
}

/// `getActiveCharacterStyleId(type)`: the weapon reads the current slot's key
/// with no default (`None` where Java throws); the rest default to 0.
fn active(world: &World, player: i32, category: StyleCategory) -> Option<i32> {
    let vars = world.objects.get_component::<PlayerVariables>(&player)?;
    if category == StyleCategory::AppearanceWeapon {
        let slot = crate::game_loop::character::dual_inventory::slot_of(world, player);
        int_var(vars, &format!("{ACTIVE}{}_{slot}", category.name()))
    } else {
        Some(int_var(vars, &format!("{ACTIVE}{}", category.name())).unwrap_or(0))
    }
}

/// `setActiveCharacterStyle`.
fn set_active(world: &mut World, player: i32, category: Option<StyleCategory>, style_id: i32) {
    let key = if category == Some(StyleCategory::AppearanceWeapon) {
        let slot = crate::game_loop::character::dual_inventory::slot_of(world, player);
        format!("{ACTIVE}{}_{slot}", name_of(category))
    } else {
        format!("{ACTIVE}{}", name_of(category))
    };
    helpers::set_player_var_int(world, player, &key, style_id);
}

fn list(world: &World, player: i32, prefix: &str, category: Option<StyleCategory>) -> Vec<i32> {
    world
        .objects
        .get_component::<PlayerVariables>(&player)
        .map(|v| v.get_int_list(&format!("{prefix}{}", name_of(category))))
        .unwrap_or_default()
}

/// `modifyCharacterStyle`.
fn modify(
    world: &mut World,
    player: i32,
    category: Option<StyleCategory>,
    style_id: i32,
    favorite: bool,
    add: bool,
) {
    let prefix = if favorite { FAVORITE } else { AVAILABLE };
    let mut styles = list(world, player, prefix, category);
    if add {
        styles.push(style_id);
    } else if let Some(i) = styles.iter().position(|&s| s == style_id) {
        styles.remove(i);
    }
    if let Some(vars) = world.objects.get_component_mut::<PlayerVariables>(&player) {
        vars.set_int_list(&format!("{prefix}{}", name_of(category)), &styles);
    }
}

/// The active map the list packet carries: both slots for the weapon.
fn active_map(world: &World, player: i32, category: StyleCategory) -> Vec<(i32, i32)> {
    let Some(vars) = world.objects.get_component::<PlayerVariables>(&player) else {
        return vec![(0, 0)];
    };
    if category == StyleCategory::AppearanceWeapon {
        vec![
            (0, active_in_slot(vars, category, 0)),
            (1, active_in_slot(vars, category, 1)),
        ]
    } else {
        vec![(
            0,
            int_var(vars, &format!("{ACTIVE}{}", category.name())).unwrap_or(0),
        )]
    }
}

fn send_list(world: &World, client_id: u32, player: i32, category: StyleCategory) {
    let packet = sp::ex_character_style_list(
        category.client_id(),
        world.data.character_styles.swap_cost(category),
        &active_map(world, player, category),
        &list(world, player, FAVORITE, Some(category)),
        &list(world, player, AVAILABLE, Some(category)),
    );
    helpers::send_to_client(world, client_id, packet);
}

/// `getInventory().destroyItemByItemId(...)`: the bag's own destroy, which
/// sends nothing. `None` when nothing was taken.
fn destroy(
    world: &mut World,
    player: i32,
    item_id: i32,
    count: i64,
) -> Option<Vec<crate::model::inventory::ItemChange>> {
    let changes = world
        .objects
        .get_component_mut::<Inventory>(&player)?
        .remove_item(item_id, count);
    (!changes.is_empty()).then_some(changes)
}

/// `ExRequestCharacterStyleList`: one list per category.
pub(crate) fn handle_list(world: &mut World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    for category in StyleCategory::ALL {
        send_list(world, client_id, player, category);
    }
}

/// `ExRequestCharacterStyleRegister`.
pub(crate) fn handle_register(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(kind), Some(style_id), Some(cost_item_id)) =
        (r.read_i32(), r.read_i32(), r.read_i32())
    else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let fail = sp::ex_character_style_register(0, 0);
    let category = StyleCategory::by_client_id(kind);
    let Some((category, style)) = category.and_then(|c| {
        world
            .data
            .character_styles
            .style(c, style_id)
            .cloned()
            .map(|s| (c, s))
    }) else {
        helpers::send_to_client(world, client_id, fail);
        return;
    };
    if category == StyleCategory::AppearanceArmor {
        let (race, sex, class) = world
            .objects
            .get_component::<Player>(&player)
            .map_or((0, 0, 0), |p| (p.race, i32::from(p.is_female), p.class_id));
        if !style.can_use(race, sex, class) {
            helpers::send_sm_bare_to_client(
                world,
                client_id,
                sm_ids::YOU_DO_NOT_MEET_THE_REQUIRED_CONDITION_TO_EQUIP_THAT_ITEM,
            );
            helpers::send_to_client(world, client_id, fail);
            return;
        }
    }
    let cost = style
        .activate_cost
        .iter()
        .find(|&&(id, _)| id == cost_item_id)
        .copied();
    let Some((_, count)) =
        cost.filter(|&(id, count)| inventory::count_of(world, player, id) >= count)
    else {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_DO_NOT_HAVE_ENOUGH_REQUIRED_ITEMS,
        );
        helpers::send_to_client(world, client_id, fail);
        return;
    };
    let Some(changes) = destroy(world, player, cost_item_id, count) else {
        helpers::send_to_client(world, client_id, fail);
        return;
    };
    inventory::send_inventory_update(world, player, changes);
    modify(world, player, Some(category), style_id, false, true);
    helpers::send_to_client(
        world,
        client_id,
        sp::ex_character_style_register(1, style_id),
    );
    send_list(world, client_id, player, category);
}

/// `ExRequestCharacterStyleSelect`.
pub(crate) fn handle_select(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(kind), Some(style_id)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let category = StyleCategory::by_client_id(kind);
    if style_id != 0
        && let Some((id, count)) = category.and_then(|c| world.data.character_styles.swap_cost(c))
        && (inventory::count_of(world, player, id) < count
            || destroy(world, player, id, count).is_none())
    {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_DO_NOT_HAVE_ENOUGH_REQUIRED_ITEMS,
        );
        return;
    }
    set_active(world, player, category, style_id);
    helpers::send_to_client(world, client_id, sp::ex_character_style_select());
    if matches!(
        category,
        Some(StyleCategory::AppearanceArmor | StyleCategory::AppearanceWeapon)
    ) {
        send_equip_slot(world, client_id, player);
        crate::game_loop::character::player_info::broadcast_user_info(world, player);
    }
}

/// `ExUserInfoEquipSlot` with the player's looks.
fn send_equip_slot(world: &World, client_id: u32, player: i32) {
    let Some(inv) = world.objects.get_component::<Inventory>(&player) else {
        return;
    };
    let packet = crate::network::enter_world::ex_user_info_equip_slot(
        player,
        inv,
        world.cfg.transmog.enabled,
        style_look(world, player),
    );
    helpers::send_to_client(world, client_id, packet);
}

/// `ExRequestCharacterStyleUpdateFavorite`.
pub(crate) fn handle_update_favorite(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(kind), Some(style_id), Some(favorite)) = (r.read_i32(), r.read_i32(), r.read_u8())
    else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let category = StyleCategory::by_client_id(kind);
    modify(world, player, category, style_id, true, favorite != 0);
    helpers::send_to_client(world, client_id, sp::ex_character_style_update_favorite());
}

/// `ExRequestCharacterStyleUnregister`.
pub(crate) fn handle_unregister(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(kind), Some(style_id)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let fail = sp::ex_character_style_unregister(0);
    let Some((category, style)) = StyleCategory::by_client_id(kind).and_then(|c| {
        world
            .data
            .character_styles
            .style(c, style_id)
            .cloned()
            .map(|s| (c, s))
    }) else {
        helpers::send_to_client(world, client_id, fail);
        return;
    };
    if !list(world, player, AVAILABLE, Some(category)).contains(&style_id) {
        helpers::send_to_client(world, client_id, fail);
        return;
    }
    if style
        .deactivate_cost
        .iter()
        .any(|&(id, count)| inventory::count_of(world, player, id) < count)
    {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_DO_NOT_HAVE_ENOUGH_REQUIRED_ITEMS,
        );
        helpers::send_to_client(world, client_id, fail);
        return;
    }
    for &(id, count) in &style.deactivate_cost {
        let _ = destroy(world, player, id, count);
    }
    let Some(current) = active(world, player, category) else {
        return;
    };
    if current == style_id {
        set_active(world, player, Some(category), 0);
    }
    modify(world, player, Some(category), style_id, false, false);
    helpers::send_to_client(world, client_id, sp::ex_character_style_unregister(1));
    send_list(world, client_id, player, category);
    crate::game_loop::character::player_info::broadcast_user_info(world, player);
}

/// `getArmorShiftedDisplayId` / `getWeaponShiftedDisplayId` over a
/// player's paperdoll, from its variables and dual inventory slot.
pub(crate) fn style_look_of(
    data: &crate::data::GameData,
    vars: &PlayerVariables,
    inv: &Inventory,
    dual_slot: i32,
) -> StyleLook {
    let styles = &data.character_styles;
    let chest = inv
        .paperdoll_item(PaperdollSlot::Chest)
        .filter(|i| {
            data.item_data
                .get(i.item_id)
                .is_some_and(|t| t.kind == ItemKind::Armor)
        })
        .and_then(|_| {
            let style = active_in_slot(vars, StyleCategory::AppearanceArmor, dual_slot);
            let visual = if style > 0 {
                styles.armor_visual_id(style)
            } else {
                0
            };
            (visual > 0).then_some(visual)
        });
    let rhand = inv.paperdoll_item(PaperdollSlot::RHand).and_then(|item| {
        if data
            .item_data
            .get(item.item_id)
            .is_some_and(|t| t.kind == ItemKind::Armor)
        {
            return None;
        }
        let style = active_in_slot(vars, StyleCategory::AppearanceWeapon, dual_slot);
        if style <= 0 {
            return None;
        }
        let holder = styles.style(StyleCategory::AppearanceWeapon, style)?;
        if holder.weapon_type != data.item_data.weapon_type(item.item_id) {
            return None;
        }
        let visual = styles.weapon_visual_id(style);
        (visual > 0).then_some(visual)
    });
    StyleLook { chest, rhand }
}

/// [`style_look_of`] for a player in the world.
pub(crate) fn style_look(world: &World, player: i32) -> StyleLook {
    let (Some(vars), Some(inv)) = (
        world.objects.get_component::<PlayerVariables>(&player),
        world.objects.get_component::<Inventory>(&player),
    ) else {
        return StyleLook::default();
    };
    let slot = crate::game_loop::character::dual_inventory::slot_of(world, player);
    style_look_of(&world.data, vars, inv, slot)
}

/// The chat background `CreatureSay` and `ExPartyRoomAnnounce` write.
pub(crate) fn chat_background(world: &World, player: i32) -> i32 {
    helpers::player_var_int(
        world,
        player,
        &format!("{ACTIVE}{}", StyleCategory::ChatBackground.name()),
        0,
    )
}

/// `Creature.doDie`'s kill effect: a player killer's active kill effect
/// style plays its skill on the dead creature.
pub(crate) fn on_kill(world: &World, killer: i32, victim: i32) {
    if !world.objects.has_component::<Player>(&killer) {
        return;
    }
    let Some(style) = active(world, killer, StyleCategory::KillEffect).filter(|&s| s > 0) else {
        return;
    };
    let Some((skill_id, level)) = world.data.character_styles.kill_effect(style) else {
        return;
    };
    if skill_id <= 0 {
        return;
    }
    let Some(pos) = crate::game_loop::space::position::maybe_position(world, victim) else {
        return;
    };
    let at = (victim, pos.x, pos.y, pos.z);
    let packet = sp::magic_skill_use_raw(at, at, skill_id, level, 0);
    crate::game_loop::net::broadcast::broadcast_including_self(world, victim, &packet);
}
