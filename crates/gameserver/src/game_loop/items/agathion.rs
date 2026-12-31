//! Agathion charm skills — the `AgathionData` blocks of Java's
//! `Inventory.setPaperdollItem`, `Item.setEnchantLevel` and
//! `PlayerInventory.applyItemSkills`.
//!
//! A charm in any of the five agathion slots grants its sub skills for its
//! enchant level; only the one in the first slot also grants its main skills.
//! Java adds them with `addSkill(skill, false)` (`store = false`), so here they
//! go into the transient [`OptionSkills`] next to the augment and soul crystal
//! grants. A passive whose PASSIVE-scope conditions fail is skipped.
//!
//! These grants are not part of `ItemSkillsListener`, so unlike the augment and
//! soul crystal ones they have no expertise gate.
//!
//! Taking a charm off removes both its main and its sub skills at its enchant
//! level, whatever slot it was in, and by skill id: when two worn charms grant
//! the same skill, removing either takes it away (Java's quirk, kept).

use crate::game_loop::admin::refresh_skill_list;
use crate::game_loop::world::World;
use data::model::components::skills::OptionSkills;
use data::model::inventory::{Inventory, ItemInstance, PaperdollSlot};
use data::model::skill::target::OperateType;

/// The `(skill_id, level)` pairs a charm at `enchant` grants: its main skills
/// when `main` (first slot), then its sub skills. Empty when the item is not in
/// `AgathionData`.
fn granted(world: &World, item_id: i32, enchant: i32, main: bool) -> Vec<(i32, i32)> {
    let Some(skills) = world.data.agathions.skills(item_id) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if main {
        out.extend_from_slice(skills.main_skills(enchant));
    }
    out.extend_from_slice(skills.sub_skills(enchant));
    out
}

/// The paperdoll index of `item_oid` when it sits in an agathion slot, and
/// whether that is the first one.
fn agathion_slot(inv: &Inventory, item_oid: i32) -> Option<bool> {
    let slot = inv.paperdoll_slot_of(item_oid)?;
    let first = PaperdollSlot::Agathion1 as usize;
    (first..=PaperdollSlot::Agathion5 as usize)
        .contains(&slot)
        .then_some(slot == first)
}

/// Grant `item_oid`'s skills if it is worn in an agathion slot: the add half
/// of `setPaperdollItem`. Returns whether anything was granted (Java's
/// `update`, which decides the `SkillList` send).
fn grant(world: &mut World, player_oid: i32, item_oid: i32) -> bool {
    let Some(inv) = world.objects.get_component::<Inventory>(&player_oid) else {
        return false;
    };
    let Some(main) = agathion_slot(inv, item_oid) else {
        return false;
    };
    let Some(item) = inv.by_object_id(item_oid) else {
        return false;
    };
    let skills: Vec<(i32, i32)> = granted(world, item.item_id, item.enchant_level, main)
        .into_iter()
        .filter(|&(id, level)| {
            world.data.skill_data.get(id, level).is_some_and(|skill| {
                skill.operate_type != OperateType::Passive
                    // `Inventory`'s grant: `checkConditions(PASSIVE, player, player)`.
                    || crate::game_loop::skills::conditions::passive_stat_gate(
                        world, player_oid, player_oid, skill,
                    )
            })
        })
        .collect();
    if skills.is_empty() {
        return false;
    }
    if let Some(o) = world.objects.get_component_mut::<OptionSkills>(&player_oid) {
        o.0.extend(skills);
    }
    true
}

/// `removeSkill(skill, false, …)` for every skill a charm of `item_id` grants
/// at `enchant`, main and sub alike. Returns Java's `update`: true whenever the
/// item has any skills at that level, removed or not.
///
/// The pump buff goes too: the passive pump only manages buffs whose skill is
/// still known, so once the skill leaves [`OptionSkills`] it would never take
/// the buff off.
fn revoke(world: &mut World, player_oid: i32, item_id: i32, enchant: i32) -> bool {
    let skill_ids: Vec<i32> = granted(world, item_id, enchant, true)
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    if skill_ids.is_empty() {
        return false;
    }
    if let Some(o) = world.objects.get_component_mut::<OptionSkills>(&player_oid) {
        for id in &skill_ids {
            o.0.remove(id);
        }
    }
    crate::game_loop::stats::context::with_stat_ctx(world, player_oid, |ctx| {
        for &id in &skill_ids {
            ctx.remove(id);
        }
    });
    crate::game_loop::skills::effects::recompute_max_vitals(world, player_oid);
    true
}

/// `setPaperdollItem(slot, item)`'s agathion block for an item that has just
/// been put on. Stats follow on the caller's passive pump.
pub(crate) fn on_equip(world: &mut World, player_oid: i32, item_oid: i32) {
    let changed = grant(world, player_oid, item_oid);
    show_skills_if(changed, world, player_oid);
}

/// `setPaperdollItem(slot, null)`'s agathion block for an item that has just
/// come off — or left the bag while worn, so it takes the instance.
pub(crate) fn on_unequip(world: &mut World, player_oid: i32, item: &ItemInstance) {
    let changed = revoke(world, player_oid, item.item_id, item.enchant_level);
    show_skills_if(changed, world, player_oid);
}

/// `Item.setEnchantLevel`'s agathion block: a worn charm swaps the skills of
/// its old level for those of the new one. Call with the item already at
/// `new_level`; a level that did not change is Java's early return.
pub(crate) fn on_enchant_change(world: &mut World, player_oid: i32, item_oid: i32, old_level: i32) {
    let Some(item_id) = world
        .objects
        .get_component::<Inventory>(&player_oid)
        .filter(|inv| agathion_slot(inv, item_oid).is_some())
        .and_then(|inv| inv.by_object_id(item_oid))
        .filter(|it| it.enchant_level != old_level)
        .map(|it| it.item_id)
    else {
        return;
    };
    let removed = revoke(world, player_oid, item_id, old_level);
    let added = grant(world, player_oid, item_oid);
    show_skills_if(removed || added, world, player_oid);
}

/// Java's `if (update) player.sendSkillList()`.
fn show_skills_if(changed: bool, world: &mut World, player_oid: i32) {
    if changed {
        refresh_skill_list(world, player_oid);
    }
}

/// `applyItemSkills`' agathion block at enter-world: each worn charm's skills,
/// removed and granted again. Sends no `SkillList`, as in Java.
pub(crate) fn apply_equipped(world: &mut World, player_oid: i32) {
    let worn: Vec<(i32, i32, i32)> = world
        .objects
        .get_component::<Inventory>(&player_oid)
        .map(|inv| {
            inv.equipped_object_ids()
                .into_iter()
                .filter(|&oid| agathion_slot(inv, oid).is_some())
                .filter_map(|oid| inv.by_object_id(oid))
                .map(|it| (it.object_id, it.item_id, it.enchant_level))
                .collect()
        })
        .unwrap_or_default();
    for (item_oid, item_id, enchant) in worn {
        revoke(world, player_oid, item_id, enchant);
        grant(world, player_oid, item_oid);
    }
}
