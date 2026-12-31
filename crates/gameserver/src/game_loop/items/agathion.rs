//! Only the first agathion slot grants main skills, with no expertise gate.
//! Removal is by skill id, so removing one of two charms with the same skill
//! takes it away (kept on purpose).

use crate::game_loop::admin::refresh_skill_list;
use crate::game_loop::world::World;
use data::model::components::skills::OptionSkills;
use data::model::inventory::{Inventory, ItemInstance, PaperdollSlot};
use data::model::skill::target::OperateType;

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

fn agathion_slot(inv: &Inventory, item_oid: i32) -> Option<bool> {
    let slot = inv.paperdoll_slot_of(item_oid)?;
    let first = PaperdollSlot::Agathion1 as usize;
    (first..=PaperdollSlot::Agathion5 as usize)
        .contains(&slot)
        .then_some(slot == first)
}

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

/// The pump buff is removed too: once the skill leaves [`OptionSkills`] the
/// passive pump would never take it off.
fn revoke(world: &mut World, player_oid: i32, item_id: i32, enchant: i32) -> bool {
    let skill_ids: Vec<i32> = granted(world, item_id, enchant, true)
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    if skill_ids.is_empty() {
        return false;
    }
    super::item_skills::forget_option_skills(world, player_oid, &skill_ids);
    super::item_skills::drop_skill_buffs(world, player_oid, &skill_ids);
    true
}

/// Stats follow on the caller's passive pump.
pub(crate) fn on_equip(world: &mut World, player_oid: i32, item_oid: i32) {
    let changed = grant(world, player_oid, item_oid);
    show_skills_if(changed, world, player_oid);
}

pub(crate) fn on_unequip(world: &mut World, player_oid: i32, item: &ItemInstance) {
    let changed = revoke(world, player_oid, item.item_id, item.enchant_level);
    show_skills_if(changed, world, player_oid);
}

/// Call with the item already at `new_level`.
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

fn show_skills_if(changed: bool, world: &mut World, player_oid: i32) {
    if changed {
        refresh_skill_list(world, player_oid);
    }
}

pub(crate) fn apply_equipped(world: &mut World, player_oid: i32) {
    let worn: Vec<(i32, i32, i32)> = world
        .objects
        .get_component::<Inventory>(&player_oid)
        .map_or_default(|inv| {
            inv.equipped_object_ids()
                .into_iter()
                .filter(|&oid| agathion_slot(inv, oid).is_some())
                .filter_map(|oid| inv.by_object_id(oid))
                .map(|it| (it.object_id, it.item_id, it.enchant_level))
                .collect()
        });
    for (item_oid, item_id, enchant) in worn {
        revoke(world, player_oid, item_id, enchant);
        grant(world, player_oid, item_oid);
    }
}
