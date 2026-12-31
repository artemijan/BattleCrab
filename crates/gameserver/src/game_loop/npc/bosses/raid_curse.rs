//! The raid curse — port of the `CommonSkill.RAID_CURSE`/`RAID_CURSE2` checks
//! in `Attackable.reduceCurrentHp` and `Creature`'s post-cast block.
//!
//! An anti-farming rule, not a difficulty one: a player **more than 8 levels
//! above** a raid boss who attacks it, or casts near it while it is fighting,
//! is punished. It exists to stop a high-level character trivialising a raid
//! for a low-level party.
//!
//! Two skills, both already in the datapack with ported effects:
//!
//! | skill | effects | duration | when |
//! |---|---|---|---|
//! | 4215 `RAID_CURSE`  | `Mute` + `PhysicalMute` | 3600 s | casting a **good** skill nearby |
//! | 4515 `RAID_CURSE2` | `BlockActions`          | 120 s  | attacking it, or casting a **bad** skill nearby |

use crate::game_loop::npc::lvl_of_npc;
use crate::game_loop::skills::skill_by_id;
use crate::game_loop::world::World;
use data::model::Player;

/// `CommonSkill.RAID_CURSE` — silence, for helping from a distance.
pub(crate) const RAID_CURSE: i32 = 4215;
/// `CommonSkill.RAID_CURSE2` — petrification, for laying hands on the boss.
pub(crate) const RAID_CURSE2: i32 = 4515;

/// Java's `> 8`, i.e. nine levels above. Written as Java writes it so the
/// off-by-one is not reintroduced by "improving" it to `>= 9`.
pub(crate) const LEVEL_GAP: i32 = 8;

/// `Creature.giveRaidCurse()` — true for a raid boss or grand boss, and for a
/// **raid minion**, which inherits the answer from its master
/// (`Monster.giveRaidCurse`). An ordinary monster never curses.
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
    // A raid minion defers to its master, so a boss's adds curse too.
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

/// The shared gate: curse enabled, the NPC curses, and the actor is more
/// than 8 levels above it. `Attackable.reduceCurrentHp` reads
/// `attacker.getLevel()` of whatever hit it — a pet's own level, a
/// servitor's or a monster's template level — not only a player's; the
/// post-cast scan admits players alone before it gets here.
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

/// Curses whoever is too high for the boss: petrified for harm done to it,
/// silenced for help given. `false` when they are not.
fn curse_overlevelled(world: &mut World, npc_oid: i32, attacker_oid: i32, harmful: bool) -> bool {
    let due = should_curse(world, npc_oid, attacker_oid);
    if due {
        let curse = if harmful { RAID_CURSE2 } else { RAID_CURSE };
        apply_curse(world, npc_oid, attacker_oid, curse);
    }
    due
}

/// `Attackable.reduceCurrentHp` — an over-levelled attacker is petrified,
/// a summon as much as a player.
///
/// Java's own comment: *"In retail you deal damage to raid before curse."* So
/// this is called **after** the damage lands, and the hit that triggers the
/// curse still counts.
pub(crate) fn on_raid_attacked(world: &mut World, npc_oid: i32, attacker_oid: i32) {
    curse_overlevelled(world, npc_oid, attacker_oid, true);
}

/// The post-cast check: a player casting **near** a raid boss that is in
/// combat is cursed even without touching it — silenced for a good skill,
/// petrified for a bad one.
///
/// `SkillCaster.callSkill` scans every NPC within 1000 of the caster once the
/// skill has landed, so helping a low-level party from outside the fight is
/// caught too, and a cast that never finished is not. The boss must be
/// `isInCombat()`: casting near an idle boss is free.
pub(crate) fn on_skill_cast_near_raid(world: &mut World, caster_oid: i32, skill_is_bad: bool) {
    if world.cfg.npc.disable_raid_curse {
        return;
    }
    if world.objects.get_component::<Player>(&caster_oid).is_none() {
        return;
    }
    // `forEachVisibleObjectInRange(player, Npc.class, 1000, …)` — the helper
    // has no radius term (Java's visible-object scan is region-based), so the
    // range is applied here.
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
            return; // one curse is enough
        }
    }
}

/// The radius of `callSkill`'s skill-see scan.
const SKILL_SEE_RANGE: f64 = 1000.0;

/// `SkillCaster.callSkill`'s per-target check, ahead of the effects: a raid
/// boss (`isRaid() && giveRaidCurse()`) more than 8 levels below the caster
/// curses them for a bad skill aimed at it, and for any skill while it is
/// fighting them (`getTarget() == caster` with the caster on its aggro
/// list) — idle or not, which is what the scan above leaves out.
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

/// `curse.getSkill().applyEffects(attackable, player)` — the **boss** is the
/// caster, so the debuff cannot be resisted as if the victim had cast it on
/// themselves, and its landing rate reads the boss's level.
pub(crate) fn apply_curse(world: &mut World, npc_oid: i32, player_oid: i32, skill_id: i32) {
    let Some(skill) = skill_by_id(world, skill_id, 1) else {
        return;
    };
    crate::game_loop::skills::effects::apply_continuous_effects(
        world, npc_oid, player_oid, &skill, None,
    );
}
