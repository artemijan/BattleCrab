//! Sub- and dual-class certification skills (Trandon, `RequestAcquireSkill`
//! SUBCLASS / DUALCLASS). Java learns them with `addSkill(skill, false)`, so
//! no class's skill rows hold them; it records each in `SubSkillList` /
//! `DualSkillList` (`"id-level;id-level"`) and grants them again at login and
//! on every class switch (Trandon's `onLogin` / `onSubChange`). The save path
//! skips them ([`data::skill_tree::SkillTreeData::is_certification_skill`]).

use crate::game_loop::world::World;
use data::model::components::player::PlayerVariables;

pub(crate) const SUB_SKILL_LIST: &str = "SubSkillList";
pub(crate) const DUAL_SKILL_LIST: &str = "DualSkillList";

/// The `"id-level;…"` list stored under `var`.
pub(crate) fn skill_list(world: &World, player_oid: i32, var: &str) -> Vec<(i32, i32)> {
    let Some(raw) = crate::game_loop::helpers::player_var(world, player_oid, var) else {
        return Vec::new();
    };
    data::config::common::parse_pairs(raw, '-')
}

/// The learn's list update: the skill's previous level is replaced in place,
/// or the new entry is appended.
pub(crate) fn record(
    world: &mut World,
    player_oid: i32,
    var: &str,
    id: i32,
    prev: i32,
    level: i32,
) {
    let mut list = skill_list(world, player_oid, var);
    match list.iter_mut().find(|e| prev > 0 && **e == (id, prev)) {
        Some(e) => e.1 = level,
        None => list.push((id, level)),
    }
    let raw: Vec<String> = list.iter().map(|(i, l)| format!("{i}-{l}")).collect();
    crate::game_loop::helpers::set_player_var(world, player_oid, var, raw.join(";"));
}

/// Trandon's `giveSkills(player, type)`.
fn give_skills(world: &mut World, player_oid: i32, var: &str) -> bool {
    let list = skill_list(world, player_oid, var);
    super::subclass::put_in_book(world, player_oid, list)
}

/// Trandon's `takeSkills(player, type)`: the listed skills come off, the
/// list goes, and the skill list is sent.
pub(crate) fn take_skills(world: &mut World, player_oid: i32, var: &str) {
    let list = skill_list(world, player_oid, var);
    if list.is_empty() {
        return;
    }
    // `player.removeSkill(SkillData.getSkill(id, level))` removes the skill
    // by id at whatever level is known, and stops its passive effects (the
    // port used to drop only an exact-level book entry and leave the stats).
    for (id, level) in &list {
        if world.data.skill_data.get(*id, *level).is_none() {
            continue;
        }
        let known = crate::game_loop::skills::known_level(world, player_oid, *id).is_some();
        if known {
            crate::game_loop::skills::remove_player_skill(world, player_oid, *id);
            crate::game_loop::client::shortcuts::remove_skill_shortcuts(world, player_oid, *id);
        }
    }
    if let Some(vars) = world
        .objects
        .get_component_mut::<PlayerVariables>(&player_oid)
    {
        vars.remove(var);
    }
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, player_oid);
    // `sendSkillList()`: the skill list, then `AcquireSkillList`.
    crate::game_loop::admin::refresh_skill_list(world, player_oid);
}

/// Trandon's `onLogin` / `onSubChange`: the dual-class list on the base or
/// dual class, the subclass list always. Returns whether the book changed.
pub(crate) fn restore(world: &mut World, player_oid: i32) -> bool {
    let Some(p) = world
        .objects
        .get_component::<data::model::Player>(&player_oid)
    else {
        return false;
    };
    let dual = p.is_dual_class_active() || !p.is_subclass_active();
    let mut changed = false;
    if dual {
        changed |= give_skills(world, player_oid, DUAL_SKILL_LIST);
    }
    changed |= give_skills(world, player_oid, SUB_SKILL_LIST);
    if changed {
        crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, player_oid);
    }
    changed
}
