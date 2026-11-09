//! The auto-use shortcuts: `ExRequestActivateAutoShortcut` and the `Player`
//! methods behind it (`addAutoShortcut`, `removeAutoShortcut`,
//! `restoreAutoShortcutVisual`, `restoreAutoShortcuts`).
//!
//! A shortcut switched on for auto use is flagged (`Shortcut.auto_use`, the
//! byte `ShortcutInit` and `ShortcutRegister` carry) and its position goes in
//! the `AUTO_USE_SHORTCUTS` variable. What it holds joins the auto-use lists
//! (`use_items`): a non-potion item the supply items, a potion on page 23 the
//! potion slot, a skill with a negative effect the attack skills, any other
//! skill the buffs, and anything else the actions.

use super::use_items;
use crate::data::item_data::kinds::EtcItemType;
use crate::game_loop::helpers::send_to_player;
use crate::model::components::player::{AUTO_USE_SHORTCUTS, PlayerVariables, Shortcuts};
use crate::model::components::skills::SkillBook;
use crate::model::inventory::Inventory;
use crate::model::shortcut::{MAX_SHORTCUTS_PER_BAR, Shortcut, ShortcutType};
use crate::network::server_packets;
use crate::world::World;
use commons::network::PacketReader;

/// The supply pages `ExRequestActivateAutoShortcut`'s "all" switch walks.
const SUPPLY_PAGES: [i32; 2] = [22, 24];
/// The page of the two potion slots (1 the player's, 2 the pet's).
const POTION_PAGE: i32 = 23;

fn position(slot: i32, page: i32) -> i32 {
    slot + page * MAX_SHORTCUTS_PER_BAR
}

fn positions(world: &World, player_oid: i32) -> Option<Vec<i32>> {
    world
        .objects
        .get_component::<PlayerVariables>(&player_oid)
        .filter(|v| v.0.contains_key(AUTO_USE_SHORTCUTS))
        .map(|v| v.get_int_list(AUTO_USE_SHORTCUTS))
}

fn store_positions(world: &mut World, player_oid: i32, list: &[i32]) {
    if let Some(v) = world
        .objects
        .get_component_mut::<PlayerVariables>(&player_oid)
    {
        v.set_int_list(AUTO_USE_SHORTCUTS, list);
    }
}

/// `List.remove(Integer)`: the first occurrence.
fn remove_position(list: &mut Vec<i32>, position: i32) {
    if let Some(i) = list.iter().position(|&p| p == position) {
        list.remove(i);
    }
}

/// `Shortcuts.getShortcut(slot, page)`: an item shortcut whose item is gone
/// is deleted on the way out.
pub(crate) fn shortcut_at(
    world: &mut World,
    player_oid: i32,
    slot: i32,
    page: i32,
) -> Option<Shortcut> {
    let sc = *world
        .objects
        .get_component::<Shortcuts>(&player_oid)?
        .get(slot, page)?;
    if sc.kind == ShortcutType::Item && item_by_object_id(world, player_oid, sc.id).is_none() {
        if let Some(shortcuts) = world.objects.get_component_mut::<Shortcuts>(&player_oid) {
            shortcuts.remove(slot, page);
        }
        return None;
    }
    Some(sc)
}

fn all_shortcuts(world: &World, player_oid: i32) -> Vec<Shortcut> {
    world
        .objects
        .get_component::<Shortcuts>(&player_oid)
        .map(|s| s.iter().copied().collect())
        .unwrap_or_default()
}

fn set_auto_use(world: &mut World, player_oid: i32, sc: &Shortcut, on: bool) {
    if let Some(shortcuts) = world.objects.get_component_mut::<Shortcuts>(&player_oid)
        && let Some(stored) = shortcuts.0.get_mut(&sc.client_slot())
    {
        stored.auto_use = on;
    }
}

/// The item id behind an inventory object id, and whether it is a potion.
fn item_by_object_id(world: &World, player_oid: i32, object_id: i32) -> Option<(i32, bool)> {
    let item_id = world
        .objects
        .get_component::<Inventory>(&player_oid)?
        .by_object_id(object_id)?
        .item_id;
    let potion = world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.etc_item_type == EtcItemType::Potion);
    Some((item_id, potion))
}

/// `getKnownSkill(id)`: the level the player has it at.
fn known_level(world: &World, player_oid: i32, skill_id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<SkillBook>(&player_oid)
        .and_then(|b| b.0.get(&skill_id).copied())
}

/// The level a servitor, then the pet, knows `skill_id` at: their template's
/// skill list, then `PetSkillData`.
fn summon_known_level(world: &World, player_oid: i32, skill_id: i32) -> Option<i32> {
    let refs = world
        .objects
        .get_component::<crate::model::components::summons::SummonRef>(&player_oid)?;
    [refs.servitor, refs.pet]
        .into_iter()
        .flatten()
        .find_map(|oid| {
            let npc = world
                .objects
                .get_component::<crate::model::npc::Npc>(&oid)?;
            // `summon.getKnownSkill`, then `PetSkillData.getKnownSkill`.
            world
                .data
                .npc_data
                .get(npc.npc_id)?
                .skill_list
                .iter()
                .find(|(sid, _)| *sid == skill_id)
                .map(|(_, lvl)| *lvl)
                .or_else(|| {
                    world
                        .data
                        .pet_skills
                        .known_level(npc.npc_id, skill_id)
                        .filter(|&l| l > 0)
                })
        })
}

/// `Skill.hasNegativeEffect()` for a skill at a level.
fn has_negative_effect(world: &World, skill_id: i32, level: i32) -> bool {
    world
        .data
        .skill_data
        .get(skill_id, level)
        .is_some_and(|s| s.is_bad())
}

/// `Player.addAutoShortcut(slot, page)`: every shortcut holding the same
/// thing is switched on, each with its `ExActivateAutoShortcut`. An empty
/// slot only drops its position.
pub(crate) fn add_auto_shortcut(world: &mut World, player_oid: i32, slot: i32, page: i32) {
    let mut list = positions(world, player_oid).unwrap_or_default();
    match shortcut_at(world, player_oid, slot, page) {
        None => remove_position(&mut list, position(slot, page)),
        Some(used) => {
            for sc in all_shortcuts(world, player_oid) {
                if sc.id == used.id && sc.kind == used.kind {
                    set_auto_use(world, player_oid, &sc, true);
                    send_to_player(
                        world,
                        player_oid,
                        server_packets::ex_activate_auto_shortcut(sc.client_slot(), true),
                    );
                    if !list.contains(&sc.client_slot()) {
                        list.push(sc.client_slot());
                    }
                }
            }
        }
    }
    store_positions(world, player_oid, &list);
}

/// `Player.removeAutoShortcut(slot, page)`.
pub(crate) fn remove_auto_shortcut(world: &mut World, player_oid: i32, slot: i32, page: i32) {
    let Some(mut list) = positions(world, player_oid) else {
        return;
    };
    match shortcut_at(world, player_oid, slot, page) {
        None => remove_position(&mut list, position(slot, page)),
        Some(used) => {
            for sc in all_shortcuts(world, player_oid) {
                if sc.id == used.id && sc.kind == used.kind {
                    set_auto_use(world, player_oid, &sc, false);
                    send_to_player(
                        world,
                        player_oid,
                        server_packets::ex_activate_auto_shortcut(sc.client_slot(), false),
                    );
                    remove_position(&mut list, sc.client_slot());
                }
            }
        }
    }
    store_positions(world, player_oid, &list);
}

/// `Player.restoreAutoShortcutVisual()`: flag the remembered positions again
/// — a skill shortcut while the skill is known, an action always, anything
/// else while its item is in the bag. Nothing is switched off.
pub(crate) fn restore_auto_shortcut_visual(world: &mut World, player_oid: i32) {
    let Some(mut shortcuts) = world
        .objects
        .get_component::<Shortcuts>(&player_oid)
        .cloned()
    else {
        return;
    };
    let (Some(vars), Some(skills), Some(inventory)) = (
        world.objects.get_component::<PlayerVariables>(&player_oid),
        world.objects.get_component::<SkillBook>(&player_oid),
        world.objects.get_component::<Inventory>(&player_oid),
    ) else {
        return;
    };
    apply_auto_shortcut_visual(&mut shortcuts, vars, skills, inventory);
    world.objects.add_components(&player_oid, shortcuts);
}

/// [`restore_auto_shortcut_visual`] on the parts themselves, for the login
/// bundle whose `ShortcutInit` goes out before the player is spawned.
pub(crate) fn apply_auto_shortcut_visual(
    shortcuts: &mut Shortcuts,
    vars: &PlayerVariables,
    skills: &SkillBook,
    inventory: &Inventory,
) {
    if !vars.0.contains_key(AUTO_USE_SHORTCUTS) {
        return;
    }
    let list = vars.get_int_list(AUTO_USE_SHORTCUTS);
    for sc in shortcuts.0.values_mut() {
        if !list.contains(&sc.client_slot()) {
            continue;
        }
        let on = match sc.kind {
            ShortcutType::Skill => skills.0.contains_key(&sc.id),
            ShortcutType::Action => true,
            _ => inventory.by_object_id(sc.id).is_some(),
        };
        if on {
            sc.auto_use = true;
        }
    }
}

/// `Player.restoreAutoShortcuts()` at enter world: the remembered positions
/// switch their contents back on. Java asks for a known skill by the
/// shortcut's id before it looks for an item.
pub(crate) fn restore_auto_shortcuts(world: &mut World, player_oid: i32) {
    let Some(list) = positions(world, player_oid) else {
        return;
    };
    for sc in all_shortcuts(world, player_oid) {
        if !list.contains(&sc.client_slot()) {
            continue;
        }
        if sc.kind == ShortcutType::Action {
            set_auto_use(world, player_oid, &sc, true);
            use_items::add_auto_action(world, player_oid, sc.id);
            continue;
        }
        if let Some(level) = known_level(world, player_oid, sc.id) {
            set_auto_use(world, player_oid, &sc, true);
            if has_negative_effect(world, sc.id, level) {
                use_items::add_auto_skill(world, player_oid, sc.id);
            } else {
                use_items::add_auto_buff(world, player_oid, sc.id);
            }
        } else if let Some((item_id, potion)) = item_by_object_id(world, player_oid, sc.id) {
            set_auto_use(world, player_oid, &sc, true);
            if potion {
                use_items::set_auto_potion_item(world, player_oid, item_id);
            } else {
                use_items::add_auto_supply_item(world, player_oid, item_id);
            }
        }
    }
}

/// `ExRequestActivateAutoShortcut`: `h position` (`slot + page * 12`, -1 for
/// "every supply item") and `c active`.
pub(crate) fn handle_activate_auto_shortcut(world: &mut World, client_id: u32, ex_body: &[u8]) {
    let mut r = PacketReader::new(ex_body);
    let (Some(position), Some(active)) = (r.read_i16(), r.read_u8()) else {
        return;
    };
    let position = i32::from(position);
    let (slot, page, active) = (
        position % MAX_SHORTCUTS_PER_BAR,
        position / MAX_SHORTCUTS_PER_BAR,
        active == 1,
    );
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if active {
        add_auto_shortcut(world, player, slot, page);
    } else {
        remove_auto_shortcut(world, player, slot, page);
    }

    if slot == -1 && page == 0 {
        // The supply pages' own switch: every item on them, both ways.
        for i in 0..MAX_SHORTCUTS_PER_BAR {
            for supply_page in SUPPLY_PAGES {
                let Some(sc) = shortcut_at(world, player, i, supply_page) else {
                    continue;
                };
                let Some((item_id, _)) = item_by_object_id(world, player, sc.id) else {
                    continue;
                };
                if active {
                    add_auto_shortcut(world, player, i, supply_page);
                    use_items::add_auto_supply_item(world, player, item_id);
                } else {
                    remove_auto_shortcut(world, player, i, supply_page);
                    use_items::remove_auto_supply_item(world, player, item_id);
                }
            }
        }
        return;
    }

    let Some(sc) = shortcut_at(world, player, slot, page) else {
        return;
    };
    let mut item = None;
    let mut skill = None;
    if sc.kind == ShortcutType::Skill {
        let skill_id = crate::game_loop::skills::replace::replacement_skill(world, player, sc.id);
        skill = known_level(world, player, skill_id)
            .or_else(|| summon_known_level(world, player, skill_id))
            .map(|level| (skill_id, has_negative_effect(world, skill_id, level)));
    } else {
        item = item_by_object_id(world, player, sc.id);
    }

    if !active {
        if let Some((item_id, potion)) = item {
            if potion {
                use_items::remove_auto_potion_item(world, player);
                use_items::remove_auto_pet_potion_item(world, player);
            } else {
                use_items::remove_auto_supply_item(world, player, item_id);
            }
        }
        match skill {
            Some((skill_id, true)) => use_items::remove_auto_skill(world, player, skill_id),
            Some((skill_id, false)) => use_items::remove_auto_buff(world, player, skill_id),
            // Java's `else` belongs to the skill test, so an item's object id
            // is dropped from the actions too.
            None => use_items::remove_auto_action(world, player, sc.id),
        }
        return;
    }

    let cfg = world.cfg.auto_play.clone();
    if let Some((item_id, false)) = item {
        if cfg.item {
            use_items::add_auto_supply_item(world, player, item_id);
        }
        return;
    }
    if page == POTION_PAGE
        && let Some((item_id, true)) = item
    {
        if slot == 1 && cfg.potion {
            use_items::set_auto_potion_item(world, player, item_id);
            return;
        }
        if slot == 2 && cfg.pet_potion {
            use_items::set_auto_pet_potion_item(world, player, item_id);
            return;
        }
    }
    if cfg.skill
        && let Some((skill_id, negative)) = skill
    {
        if negative {
            use_items::add_auto_skill(world, player, skill_id);
        } else {
            use_items::add_auto_buff(world, player, skill_id);
        }
        return;
    }
    use_items::add_auto_action(world, player, sc.id);
}
