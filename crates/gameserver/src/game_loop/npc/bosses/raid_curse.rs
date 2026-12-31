//! Anti-farming rule: a player more than 8 levels above a raid boss who attacks
//! it, or casts near it while it fights, is cursed.

use crate::game_loop::npc::lvl_of_npc;
use crate::game_loop::skills::skill_by_id;
use crate::game_loop::world::World;
use data::model::Player;

pub(crate) const RAID_CURSE: i32 = 4215;
pub(crate) const RAID_CURSE2: i32 = 4515;

/// Strictly more than 8: nine levels above and up.
pub(crate) const LEVEL_GAP: i32 = 8;

/// True for a raid or grand boss, and for a raid minion, which takes its
/// master's answer.
pub(crate) fn gives_raid_curse(world: &World, npc_oid: i32) -> bool {
    let Some(npc) = world
        .objects
        .get_component::<data::model::npc::Npc>(&npc_oid)
    else {
        return false;
    };
    if is_raid_template(world, npc.npc_id) {
        return true;
    }
    world
        .objects
        .get_component::<crate::game_loop::npc::minions::MinionOf>(&npc_oid)
        .and_then(|m| world.objects.get_component::<data::model::npc::Npc>(&m.0))
        .is_some_and(|master| is_raid_template(world, master.npc_id))
}

fn is_raid_template(world: &World, npc_id: i32) -> bool {
    world
        .data
        .npc_data
        .get(npc_id)
        .is_some_and(|t| matches!(t.type_name.as_str(), "RaidBoss" | "GrandBoss"))
}

/// The attacker may be a pet, servitor or monster, judged by its own level.
fn should_curse(world: &World, npc_oid: i32, actor_oid: i32) -> bool {
    if world.cfg.npc.disable_raid_curse {
        return false;
    }
    if !gives_raid_curse(world, npc_oid) {
        return false;
    }
    let level = if let Some(p) = world.objects.get_component::<Player>(&actor_oid) {
        p.level
    } else if let Some(pet) = world
        .objects
        .get_component::<data::model::components::summons::PetOf>(&actor_oid)
    {
        pet.level
    } else if let Some(level) = lvl_of_npc(world, actor_oid) {
        level
    } else {
        return false;
    };
    let boss_level = lvl_of_npc(world, npc_oid).unwrap_or(0);
    level > boss_level + LEVEL_GAP
}

fn curse_overlevelled(world: &mut World, npc_oid: i32, attacker_oid: i32, harmful: bool) -> bool {
    let due = should_curse(world, npc_oid, attacker_oid);
    if due {
        let curse = if harmful { RAID_CURSE2 } else { RAID_CURSE };
        apply_curse(world, npc_oid, attacker_oid, curse);
    }
    due
}

/// Called after the damage lands, so the hit that triggers the curse still
/// counts.
pub(crate) fn on_raid_attacked(world: &mut World, npc_oid: i32, attacker_oid: i32) {
    curse_overlevelled(world, npc_oid, attacker_oid, true);
}

/// Checked once the skill has landed, so a cast that never finished is not
/// punished. Casting near an idle boss is free.
pub(crate) fn on_skill_cast_near_raid(world: &mut World, caster_oid: i32, skill_is_bad: bool) {
    if world.cfg.npc.disable_raid_curse {
        return;
    }
    if world.objects.get_component::<Player>(&caster_oid).is_none() {
        return;
    }
    let nearby = crate::game_loop::space::visibility::visible_creatures(world, caster_oid);
    for npc_oid in nearby {
        if !crate::game_loop::space::distance::within_2d(
            world,
            caster_oid,
            npc_oid,
            SKILL_SEE_RANGE,
        ) {
            continue;
        }
        if super::common::in_combat(world, npc_oid)
            && curse_overlevelled(world, npc_oid, caster_oid, skill_is_bad)
        {
            return;
        }
    }
}

const SKILL_SEE_RANGE: f64 = 1000.0;

/// Also covers a boss that is fighting the caster, which the nearby-cast scan
/// leaves out.
pub(crate) fn on_skill_target(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill_is_bad: bool,
) {
    let is_raid = world
        .objects
        .get_component::<data::model::npc::Npc>(&target_oid)
        .is_some_and(|n| is_raid_template(world, n.npc_id));
    if !is_raid {
        return;
    }
    let fighting_caster = world
        .objects
        .get_component::<data::model::npc::AggroList>(&target_oid)
        .is_some_and(|a| a.most_hated() == Some(caster_oid));
    if skill_is_bad || fighting_caster {
        curse_overlevelled(world, target_oid, caster_oid, skill_is_bad);
    }
}

/// The boss is the caster, so the landing rate reads the boss's level.
pub(crate) fn apply_curse(world: &mut World, npc_oid: i32, player_oid: i32, skill_id: i32) {
    let Some(skill) = skill_by_id(world, skill_id, 1) else {
        return;
    };
    crate::game_loop::skills::effects::apply_continuous_effects(
        world, npc_oid, player_oid, &skill, None,
    );
}
