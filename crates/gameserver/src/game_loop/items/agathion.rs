//! Agathion item skills — the `AgathionData` halves of Java's
//! `Inventory.setPaperdollItem` (equip and unequip),
//! `PlayerInventory.applyItemSkills` (login) and `Item.setEnchantLevel`.
//!
//! A worn agathion gives its `subSkill` list from any of the five agathion
//! slots and its `mainSkill` list from the first slot only, both at the
//! item's enchant level. They are `addSkill(skill, false)` grants, so they
//! live in [`OptionSkills`](crate::model::components::skills::OptionSkills).
//!
//! Java quirks kept:
//! - A passive whose `passiveConditions` fail at that moment is skipped, and
//!   nothing re-checks it later.
//! - Taking an agathion off removes both lists, from whatever slot, by skill
//!   id, so another worn agathion granting the same skill loses it too.

use crate::data::agathion_data::AgathionSkills;
use crate::game_loop::admin::refresh_skill_list;
use crate::model::inventory::{Inventory, PaperdollSlot};
use crate::world::World;

/// `slot >= PAPERDOLL_AGATHION1 && slot <= PAPERDOLL_AGATHION5`.
fn is_agathion_slot(slot: usize) -> bool {
    (PaperdollSlot::Agathion1 as usize..=PaperdollSlot::Agathion5 as usize).contains(&slot)
}

/// The agathion paperdoll index `item_oid` is worn in, if any.
fn agathion_slot(world: &World, oid: i32, item_oid: i32) -> Option<usize> {
    world
        .objects
        .get_component::<Inventory>(&oid)
        .and_then(|inv| inv.paperdoll_slot_of(item_oid))
        .filter(|s| is_agathion_slot(*s))
}

fn skills_of(world: &World, item_id: i32) -> Option<AgathionSkills> {
    world.data.agathions.get(item_id).cloned()
}

/// `removeSkill` for the main and sub lists at `enchant`. True when the item
/// has any (Java's `update` is set per skill, so an empty list sends nothing).
fn remove_skills(world: &mut World, oid: i32, skills: &AgathionSkills, enchant: i32) -> bool {
    let mut update = false;
    for &(skill_id, _) in skills.main_at(enchant).iter().chain(skills.sub_at(enchant)) {
        crate::game_loop::skills::remove_unstored_or_known_skill(world, oid, skill_id);
        update = true;
    }
    update
}

/// `addSkill(skill, false)` for the sub list, and the main list from the first
/// slot, skipping a passive whose passive conditions fail.
fn add_skills(
    world: &mut World,
    oid: i32,
    skills: &AgathionSkills,
    enchant: i32,
    first_slot: bool,
) -> bool {
    let main = if first_slot {
        skills.main_at(enchant)
    } else {
        &[]
    };
    let mut update = false;
    for &(skill_id, level) in main.iter().chain(skills.sub_at(enchant)) {
        let Some(skill) = world.data.skill_data.get(skill_id, level) else {
            continue;
        };
        if skill.operate_type == crate::model::skill::target::OperateType::Passive
            && !world
                .objects
                .get_component::<Inventory>(&oid)
                .is_some_and(|inv| {
                    crate::game_loop::skills::conditions::passive_stat_gate(
                        skill,
                        inv,
                        &world.data.item_data,
                    )
                })
        {
            continue;
        }
        crate::game_loop::skills::add_unstored_skill(world, oid, skill_id, level);
        update = true;
    }
    update
}

/// The equip half: an agathion now in a slot gets its skills. Removing the
/// current level's first, as `applyItemSkills` does, covers an agathion that
/// only moved between slots.
pub(crate) fn on_equip(world: &mut World, oid: i32, item_oid: i32) {
    let Some(slot) = agathion_slot(world, oid, item_oid) else {
        return;
    };
    let Some((item_id, enchant)) = world
        .objects
        .get_component::<Inventory>(&oid)
        .and_then(|inv| inv.by_object_id(item_oid))
        .map(|it| (it.item_id, it.enchant_level))
    else {
        return;
    };
    let Some(skills) = skills_of(world, item_id) else {
        return;
    };
    remove_skills(world, oid, &skills, enchant);
    if add_skills(
        world,
        oid,
        &skills,
        enchant,
        slot == PaperdollSlot::Agathion1 as usize,
    ) {
        refresh_skill_list(world, oid);
    }
}

/// The unequip half, from the item's id and enchant, so a destroyed item can
/// pass its snapshot. Only agathions have `AgathionData` rows, and they only
/// fit agathion slots, which stands in for Java's slot-range check.
pub(crate) fn on_unequip(world: &mut World, oid: i32, item_id: i32, enchant: i32) {
    let Some(skills) = skills_of(world, item_id) else {
        return;
    };
    if remove_skills(world, oid, &skills, enchant) {
        refresh_skill_list(world, oid);
    }
}

/// `applyItemSkills` at login: every worn agathion's skills, with no skill
/// list of its own (the login sends one).
pub(crate) fn apply_equipped(world: &mut World, oid: i32) {
    let worn: Vec<(usize, i32, i32)> = world
        .objects
        .get_component::<Inventory>(&oid)
        .map(|inv| {
            inv.equipped_object_ids()
                .into_iter()
                .filter_map(|item_oid| {
                    let slot = inv.paperdoll_slot_of(item_oid)?;
                    let it = inv.by_object_id(item_oid)?;
                    Some((slot, it.item_id, it.enchant_level))
                })
                .collect()
        })
        .unwrap_or_default();
    for (slot, item_id, enchant) in worn {
        if !is_agathion_slot(slot) {
            continue;
        }
        let Some(skills) = skills_of(world, item_id) else {
            continue;
        };
        remove_skills(world, oid, &skills, enchant);
        add_skills(
            world,
            oid,
            &skills,
            enchant,
            slot == PaperdollSlot::Agathion1 as usize,
        );
    }
}

/// `Item.setEnchantLevel(level)` on an item in `oid`'s bag: a worn agathion
/// swaps the old level's skills for the new one's (the skill list follows only
/// when it had any), then the level is stamped; a worn item's enchant options
/// follow the level (`clearEnchantStats`, `applyEnchantStats`). The same level
/// is a no-op.
pub(crate) fn set_item_enchant(world: &mut World, oid: i32, item_oid: i32, level: i32) {
    let level = level.max(0);
    let Some((item_id, current)) = world
        .objects
        .get_component::<Inventory>(&oid)
        .and_then(|inv| inv.by_object_id(item_oid))
        .map(|it| (it.item_id, it.enchant_level))
    else {
        return;
    };
    if current == level {
        return;
    }
    // `clearEnchantStats`: only a worn item has any applied.
    let worn = world
        .objects
        .get_component::<Inventory>(&oid)
        .is_some_and(|inv| inv.paperdoll_slot_of(item_oid).is_some());
    if worn {
        crate::game_loop::stats::options::clear_enchant_stats(world, oid, item_id, current);
    }
    if let Some(slot) = agathion_slot(world, oid, item_oid)
        && let Some(skills) = skills_of(world, item_id)
    {
        let removed = remove_skills(world, oid, &skills, current);
        let added = add_skills(
            world,
            oid,
            &skills,
            level,
            slot == PaperdollSlot::Agathion1 as usize,
        );
        if removed || added {
            crate::game_loop::stats::passive_skills::recompute_conditioned_passives(world, oid);
            refresh_skill_list(world, oid);
        }
    }
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&oid) {
        inv.set_item_enchant(item_oid, level);
    }
    crate::game_loop::stats::options::apply_enchant_stats(world, oid, item_oid);
}
