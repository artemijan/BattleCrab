use super::apply_skill_effects;
use crate::game_loop::combat::DamageHit;
use crate::game_loop::skills::skill_by_id;
use crate::model::Player;
use crate::model::components::skills::Buffs;
use crate::model::components::stats::Vitals;
use crate::model::skill::Skill;
use crate::model::skill::effects::{AttackerType, DamageTrigger, SkillEffect};
use crate::model::skill::target::TargetType;
use crate::world::World;

fn known_buffs(buffs: &Buffs) -> Vec<(i32, i32)> {
    buffs
        .0
        .iter()
        .filter(|a| !a.passive)
        .map(|a| (a.skill_id, a.skill_level))
        .collect()
}
/// Java's `CommonSkill` enum — the ids `TriggerSkillByMagicType` refuses to
/// react to: system casts (curses, grade penalties, crafting, transforms…)
/// that are not the bearer *acting*.
const COMMON_SKILL_IDS: [i32; 42] = [
    4215, 4515, 246, 247, 4289, 325, 5965, 2025, 5182, 3630, 3631, 5074, 5075, 2139, 6209, 6213,
    172, 194, 239, 248, 617, 1320, 1405, 2341, 14571, 19034, 19035, 32117, 32119, 32120, 32122,
    19009, 17192, 17943, 17966, 6054, 4270, 6201, 6202, 6203, 18103, 5103,
];

/// `OnCreatureSkillFinishCast` — every `TriggerSkillByMagicType` started on the
/// caster hears the finished cast (`TriggerSkillByMagicType.onSkillUseEvent`).
/// `target` is the event's target: the cast's own target for a real cast, the
/// trigger's target for a `triggerCast`.
pub(crate) fn fire_magic_type_triggers(
    world: &mut World,
    caster: i32,
    target: i32,
    cast_skill: &Skill,
) {
    fire_assist_owner_cast(world, caster, Some(target), cast_skill);
    let listeners: Vec<SkillEffect> = started_skills(world, caster)
        .into_iter()
        .flat_map(|s| s.effects)
        .filter(|e| {
            matches!(
                e,
                SkillEffect::TriggerSkillByMagicType { .. }
                    | SkillEffect::TriggerSkillBySkill { .. }
            )
        })
        .collect();
    for effect in listeners {
        if let SkillEffect::TriggerSkillBySkill { .. } = effect {
            fire_by_skill(world, caster, target, cast_skill, &effect);
            continue;
        }
        let SkillEffect::TriggerSkillByMagicType {
            magic_types,
            chance,
            skill_id,
            skill_level,
            skill_level_scale_to,
            target_type,
            replace,
        } = effect
        else {
            continue;
        };
        // `onStart` never subscribes such an effect.
        if chance == 0 || skill_id == 0 || skill_level == 0 || magic_types.is_empty() {
            continue;
        }
        // `target == null || !target.isCreature()`.
        if crate::game_loop::skills::cast::target_state(world, target).is_none() {
            continue;
        }
        if !magic_types.contains(&cast_skill.magic_type) {
            continue;
        }
        if chance < 100 && world.roll(100) > chance {
            continue;
        }
        let Some(base) = skill_by_id(world, skill_id, skill_level) else {
            continue;
        };
        let Some(resolved) = crate::game_loop::skills::cast::resolve_handler_target(
            world,
            caster,
            target,
            target_type,
            &base,
            false,
        ) else {
            continue;
        };
        // Checked after the roll and the target, as Java orders it.
        if COMMON_SKILL_IDS.contains(&cast_skill.id) {
            continue;
        }
        let held = (skill_level_scale_to > 0)
            .then(|| crate::game_loop::skills::cast::buff_level(world, resolved, skill_id))
            .flatten();
        let fired = match held {
            None => base,
            Some(have) => {
                let Some(stepped) =
                    skill_by_id(world, skill_id, skill_level_scale_to.min(have + 1))
                else {
                    continue;
                };
                let held_disabled = skill_by_id(world, skill_id, have).is_some_and(|h| {
                    crate::game_loop::skills::cast::is_skill_disabled(world, caster, &h)
                });
                if held_disabled {
                    // At the cap and still cooling: the topped-out copy is
                    // taken off rather than left to run.
                    if replace && have == skill_level_scale_to {
                        super::expire_buffs_where(world, resolved, |_, b| b.skill_id == skill_id);
                    }
                    continue;
                }
                stepped
            }
        };
        // `replace`: the target's copy comes off silently first, so the cast
        // below restarts it instead of being refused as a non-upgrade.
        if replace && !crate::game_loop::skills::cast::is_skill_disabled(world, caster, &fired) {
            super::expire_buffs_where(world, resolved, |_, b| b.skill_id == skill_id);
        }
        crate::game_loop::skills::cast::trigger_cast(world, caster, resolved, fired);
    }
}

/// `AssistOwnerCast.onSkillUseEvent`, for both of its events: the cast's
/// start (`ON_CREATURE_SKILL_USE`, `event_target` `None`: the caster's own
/// target) and its finish (`ON_CREATURE_SKILL_FINISH_CAST`, the event's
/// target). Only a player's casts count.
pub(crate) fn fire_assist_owner_cast(
    world: &mut World,
    caster: i32,
    event_target: Option<i32>,
    cast_skill: &Skill,
) {
    if !world.objects.has_component::<Player>(&caster) {
        return;
    }
    let on_finish = event_target.is_some();
    let listeners: Vec<(i32, Vec<(i32, i32)>)> = started_skills(world, caster)
        .into_iter()
        .flat_map(|s| s.effects)
        .filter_map(|e| match e {
            // `onStart` subscribes nothing without skills or a cast skill id.
            SkillEffect::AssistOwnerCast {
                summon_id,
                cast_skill_id,
                skills,
                on_finish_cast,
            } if on_finish_cast == on_finish
                && !skills.is_empty()
                && cast_skill_id != 0
                && cast_skill_id == cast_skill.id =>
            {
                Some((summon_id, skills))
            }
            _ => None,
        })
        .collect();
    if listeners.is_empty() {
        return;
    }
    let target = event_target.or_else(|| {
        world
            .objects
            .get_component::<crate::model::components::combat::TargetRef>(&caster)
            .and_then(|t| t.0)
    });
    let Some(target) = target.filter(|&t| crate::game_loop::npc::is_creature(world, t)) else {
        return;
    };
    for (summon_id, skills) in listeners {
        crate::game_loop::skills::guardian::assist_cast(world, caster, target, summon_id, &skills);
    }
}

/// `AssistOwnerAttack.onAttackEvent` (`ON_CREATURE_ATTACK`, each landed
/// swing). Java never takes the listener off, so it outlives its effect
/// and stacks with each restart; here it lasts as long as the effect.
pub(crate) fn fire_assist_owner_attack(world: &mut World, attacker: i32, target: i32) {
    if !world.objects.has_component::<Player>(&attacker)
        || !crate::game_loop::npc::is_creature(world, target)
    {
        return;
    }
    let listeners: Vec<Vec<i32>> = started_skills(world, attacker)
        .into_iter()
        .flat_map(|s| s.effects)
        .filter_map(|e| match e {
            SkillEffect::AssistOwnerAttack { summon_ids } => Some(summon_ids),
            _ => None,
        })
        .collect();
    for summon_ids in listeners {
        crate::game_loop::skills::guardian::assist_attack(world, attacker, target, &summon_ids);
    }
}

/// `TriggerSkillBySkill.onSkillUseEvent`.
fn fire_by_skill(
    world: &mut World,
    caster: i32,
    target: i32,
    cast_skill: &Skill,
    effect: &SkillEffect,
) {
    let &SkillEffect::TriggerSkillBySkill {
        cast_skill_id,
        cast_skill_level,
        chance,
        skill_id,
        skill_level,
        skill_level_scale_to,
        target_type,
        replace,
    } = effect
    else {
        return;
    };
    // `onStart` never subscribes such an effect.
    if chance == 0 || skill_id == 0 || skill_level == 0 || cast_skill_id == 0 {
        return;
    }
    if cast_skill_id != cast_skill.id
        || (cast_skill_level > 0 && cast_skill_level != cast_skill.level)
    {
        return;
    }
    if crate::game_loop::skills::cast::target_state(world, target).is_none() {
        return;
    }
    if chance < 100 && world.roll(100) > chance {
        return;
    }
    let Some(base) = skill_by_id(world, skill_id, skill_level) else {
        return;
    };
    let Some(resolved) = crate::game_loop::skills::cast::resolve_handler_target(
        world,
        caster,
        target,
        target_type,
        &base,
        false,
    ) else {
        return;
    };
    let held = (skill_level_scale_to > 0)
        .then(|| crate::game_loop::skills::cast::buff_level(world, resolved, skill_id))
        .flatten();
    let fired = match held {
        None => base,
        Some(have) => {
            let Some(stepped) = skill_by_id(world, skill_id, skill_level_scale_to.min(have + 1))
            else {
                return;
            };
            let held_disabled = skill_by_id(world, skill_id, have).is_some_and(|h| {
                crate::game_loop::skills::cast::is_skill_disabled(world, caster, &h)
            });
            if held_disabled {
                if replace && have == skill_level_scale_to {
                    super::expire_buffs_where(world, resolved, |_, b| b.skill_id == skill_id);
                }
                return;
            }
            stepped
        }
    };
    // "Remove existing effect, otherwise time will not be renewed at max
    // level." Unlike `TriggerSkillByMagicType`, unconditionally.
    if replace {
        super::expire_buffs_where(world, resolved, |_, b| b.skill_id == skill_id);
    }
    crate::game_loop::skills::cast::trigger_cast(world, caster, resolved, fired);
}

/// The skills whose effects are *started* on `oid`, in a stable order. Java
/// subscribes a damage trigger in its effect's `onStart`, so these are the
/// carriers: every live non-passive buff (toggles included), and every
/// passive skill the creature holds whose `<passiveConditions>` pass —
/// `Creature.addSkill` starts a passive's effects through `applyEffects(…,
/// passive = true)`, which checks `PASSIVE` conditions first.
///
/// A player's passives come from the book plus the transient clan and augment
/// grants; an NPC's (servitors and pets included) from its template's skill
/// list, with no inventory to satisfy an equipment condition.
pub(crate) fn started_skills(world: &World, oid: i32) -> Vec<Skill> {
    use crate::model::components::skills::{ClanSkills, OptionSkills, SkillBook};
    use crate::model::skill::target::OperateType;

    let mut out: Vec<Skill> = world
        .objects
        .get_component::<Buffs>(&oid)
        .map(known_buffs)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(id, level)| skill_by_id(world, id, level))
        .collect();

    let mut held: Vec<(i32, i32)> = Vec::new();
    if let Some(book) = world.objects.get_component::<SkillBook>(&oid) {
        held.extend(book.0.iter().map(|(&id, &lvl)| (id, lvl)));
        if let Some(c) = world.objects.get_component::<ClanSkills>(&oid) {
            held.extend(c.0.iter().map(|(&id, &lvl)| (id, lvl)));
        }
        if let Some(o) = world.objects.get_component::<OptionSkills>(&oid) {
            held.extend(o.0.iter().map(|(&id, &lvl)| (id, lvl)));
        }
    } else if let Some(t) = crate::game_loop::npc::npc_template(world, oid) {
        held.extend(t.skill_list.iter().copied());
    }
    held.sort_unstable();
    let no_items = crate::model::inventory::Inventory::default();
    let inventory = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&oid)
        .unwrap_or(&no_items);
    out.extend(held.into_iter().filter_map(|(id, level)| {
        world
            .data
            .skill_data
            .get(id, level)
            .filter(|s| s.operate_type == OperateType::Passive)
            .filter(|s| {
                crate::game_loop::skills::conditions::passive_stat_gate(
                    s,
                    inventory,
                    &world.data.item_data,
                )
            })
            .cloned()
    }));
    out
}

/// `OnCreatureKilled` — every `TriggerSkillByKill` started on the killer hears
/// the kill (`TriggerSkillByKill.onCreatureKilled`). Java notifies it from
/// `Creature.doDie` right after the victim's `OnCreatureDeath` listeners.
pub(crate) fn fire_kill_triggers(world: &mut World, killer: i32, victim: i32) {
    let listeners: Vec<SkillEffect> = started_skills(world, killer)
        .into_iter()
        .flat_map(|s| s.effects)
        .filter(|e| {
            matches!(
                e,
                SkillEffect::TriggerSkillByKill { .. } | SkillEffect::CallSkillOnEnemyDeath { .. }
            )
        })
        .collect();
    for effect in listeners {
        // `CallSkillOnEnemyDeath.onCreatureKilled`: a player killer only; the
        // roll comes before the last-skill check, and a killer with no
        // recorded skill (Java's null would throw) gets nothing.
        if let SkillEffect::CallSkillOnEnemyDeath {
            chance,
            skill: (skill_id, skill_level),
            attack_skill: (attack_skill_id, _),
        } = effect
        {
            if !world.objects.has_component::<Player>(&killer)
                || chance == 0
                || skill_id == 0
                || skill_level == 0
                || world.roll(100) >= chance
            {
                continue;
            }
            let last = world
                .objects
                .get_component::<crate::model::components::skills::LastSkillUsed>(&killer)
                .map(|l| l.0);
            if last != Some(attack_skill_id) {
                continue;
            }
            if let Some(skill) = skill_by_id(world, skill_id, skill_level) {
                crate::game_loop::skills::cast::trigger_cast(world, killer, killer, skill);
            }
            continue;
        }
        let SkillEffect::TriggerSkillByKill {
            chance,
            skill_id,
            skill_level,
            victim_type,
            to_target,
        } = effect
        else {
            continue;
        };
        if chance == 0 || skill_id == 0 || skill_level == 0 {
            continue;
        }
        // Rolled even at 100.
        if world.roll(100) > chance {
            continue;
        }
        if !attacker_type_matches(world, victim, victim_type) {
            continue;
        }
        let Some(skill) = skill_by_id(world, skill_id, skill_level) else {
            continue;
        };
        let target = if to_target { victim } else { killer };
        crate::game_loop::skills::cast::trigger_cast(world, killer, target, skill);
    }
}

/// The delayed pumps `CreatureStat.recalculateStats` runs after the others:
/// every `TriggerSkillByStat` started on the creature, and — checked here on
/// every recompute rather than once, 100 ms after its `onStart` —
/// `TriggerSkillByMaxHp`. Reached through [`ScheduledTask::StatPump`].
///
/// [`ScheduledTask::StatPump`]: crate::scheduler::ScheduledTask::StatPump
pub(crate) fn pump_stat_triggers(world: &mut World, oid: i32) {
    use crate::game_loop::abnormal::has_buff;
    let pumps: Vec<SkillEffect> = started_skills(world, oid)
        .into_iter()
        .flat_map(|s| s.effects)
        .filter(|e| {
            matches!(
                e,
                SkillEffect::TriggerSkillByStat { .. }
                    | SkillEffect::TriggerSkillByCombatPower { .. }
                    | SkillEffect::TriggerSkillByMaxHp { .. }
            )
        })
        .collect();
    for effect in pumps {
        match effect {
            SkillEffect::TriggerSkillByStat {
                stat,
                skill: (id, level, sub_level),
                min,
                max,
            } => {
                let Some(value) = pumped_stat_value(world, oid, stat) else {
                    continue;
                };
                if value < min || value > max {
                    continue;
                }
                let held = crate::game_loop::skills::cast::buff_level(world, oid, id).unwrap_or(0);
                if held == level {
                    continue;
                }
                if let Some(fired) = skill_variant(world, id, level, sub_level) {
                    crate::game_loop::skills::cast::trigger_cast(world, oid, oid, fired);
                }
            }
            SkillEffect::TriggerSkillByCombatPower {
                skill: (id, level, sub_level),
                min,
                max,
            } => {
                if !world.objects.has_component::<crate::model::Player>(&oid) {
                    continue;
                }
                let value = crate::game_loop::character::combat_power::total(world, oid);
                if value < min || value > max {
                    continue;
                }
                let held = crate::game_loop::skills::cast::buff_level(world, oid, id).unwrap_or(0);
                if held == level {
                    continue;
                }
                if let Some(fired) = skill_variant(world, id, level, sub_level) {
                    crate::game_loop::skills::cast::trigger_cast(world, oid, oid, fired);
                }
            }
            SkillEffect::TriggerSkillByMaxHp {
                skill: (id, level),
                from,
                to,
            } => {
                let Some(max_hp) = world
                    .objects
                    .get_component::<Vitals>(&oid)
                    .map(|v| i64::from(v.max_hp))
                else {
                    continue;
                };
                if max_hp >= from && max_hp <= to {
                    if !has_buff(world, oid, id)
                        && let Some(fired) = skill_variant(world, id, level, 0)
                    {
                        crate::game_loop::skills::cast::trigger_cast(world, oid, oid, fired);
                    }
                } else {
                    super::expire_buffs_where(world, oid, |_, b| b.skill_id == id);
                }
            }
            _ => {}
        }
    }
}

/// `(int) effected.getStat().getValue(stat)` for the stats
/// `TriggerSkillByStat` names; `None` for a creature without them.
fn pumped_stat_value(world: &World, oid: i32, stat: crate::model::stats::Stat) -> Option<i32> {
    crate::game_loop::helpers::get_value(world, oid, stat).map(|v| v as i32)
}

/// `TriggerSkillByStat.onExit` — `stopSkillEffects(REMOVED, skillId)`, for a
/// carrier skill leaving the bearer (a passive unlearned, a buff ending).
pub(crate) fn stop_stat_trigger(world: &mut World, oid: i32, carrier: &Skill) {
    let ids: Vec<i32> = carrier
        .effects
        .iter()
        .filter_map(|e| match e {
            SkillEffect::TriggerSkillByStat {
                skill: (id, ..), ..
            }
            | SkillEffect::TriggerSkillByCombatPower {
                skill: (id, ..), ..
            } => Some(*id),
            _ => None,
        })
        .collect();
    for id in ids {
        super::expire_buffs_where(world, oid, |_, b| b.skill_id == id);
    }
}

/// `OnCreatureHpChange` — every `TriggerSkillByHpPercent` started on the
/// creature hears it (`TriggerSkillByHpPercent.onHpChange`).
///
/// Java checks the `isAffectedBySkillId` / `isNotAffectedBySkillId` gates once,
/// in `onStart`, and only subscribes when they pass. Passives here have no
/// start event to check them at, so they are checked on each change instead.
/// The second gate keeps Java's typo: it loops over the *affected* list.
pub(crate) fn fire_hp_change_triggers(world: &mut World, oid: i32) {
    use crate::game_loop::abnormal::has_buff;
    // The common case, cheaply: nothing on the creature carries one.
    let carries = |id: i32, level: i32| {
        world.data.skill_data.get(id, level).is_some_and(|s| {
            s.effects
                .iter()
                .any(|e| matches!(e, SkillEffect::TriggerSkillByHpPercent { .. }))
        })
    };
    let in_book = world
        .objects
        .get_component::<crate::model::components::skills::SkillBook>(&oid)
        .is_some_and(|b| b.0.iter().any(|(&id, &level)| carries(id, level)));
    let in_buffs = world
        .objects
        .get_component::<Buffs>(&oid)
        .is_some_and(|b| b.0.iter().any(|x| carries(x.skill_id, x.skill_level)));
    if !in_book && !in_buffs {
        return;
    }
    let listeners: Vec<SkillEffect> = started_skills(world, oid)
        .into_iter()
        .flat_map(|s| s.effects)
        .filter(|e| matches!(e, SkillEffect::TriggerSkillByHpPercent { .. }))
        .collect();
    for effect in listeners {
        let SkillEffect::TriggerSkillByHpPercent {
            skill: (skill_id, skill_level),
            percent_from,
            percent_to,
            affected_by,
            not_affected_by,
        } = effect
        else {
            continue;
        };
        if affected_by.iter().any(|&id| !has_buff(world, oid, id)) {
            continue;
        }
        if !not_affected_by.is_empty() && affected_by.iter().any(|&id| has_buff(world, oid, id)) {
            continue;
        }
        let Some(hp_percent) = world
            .objects
            .get_component::<Vitals>(&oid)
            .map(|v| crate::model::max_vitals::hp_percent_of(v.cur_hp, v.max_hp))
        else {
            continue;
        };
        if hp_percent >= percent_from && hp_percent <= percent_to {
            if !has_buff(world, oid, skill_id)
                && let Some(fired) = skill_variant(world, skill_id, skill_level, 0)
            {
                crate::game_loop::skills::cast::trigger_cast(world, oid, oid, fired);
            }
        } else {
            super::expire_buffs_where(world, oid, |_, b| b.skill_id == skill_id);
        }
    }
}

/// The carrier's `TriggerSkillByDualRange`, if it has one — Java's
/// `EffectType.DUAL_RANGE` scan in `SkillCaster.startCasting`.
pub(crate) fn dual_range_effect(skill: &Skill) -> Option<&SkillEffect> {
    skill
        .effects
        .iter()
        .find(|e| matches!(e, SkillEffect::TriggerSkillByDualRange { .. }))
}

/// `TriggerSkillByDualRange.instant`: pick the close or range skill by the
/// 3D distance to `target` and have the player `useMagic` it, forced, without
/// moving when its cast range is past 600.
pub(crate) fn dual_range(
    world: &mut World,
    caster: i32,
    target: i32,
    skill: &Skill,
    effect: &SkillEffect,
) {
    let &SkillEffect::TriggerSkillByDualRange {
        close_skill,
        range_skill,
        distance,
        adjust_level,
    } = effect
    else {
        return;
    };
    if !world.objects.has_component::<Player>(&caster) {
        return;
    }
    let Some(between) = crate::geo::distance::distance_3d(world, caster, target) else {
        return;
    };
    let (id, level) = if between < f64::from(distance) {
        close_skill
    } else {
        range_skill
    };
    let picked = if adjust_level {
        skill_variant(world, id, skill.level, skill.sub_level)
    } else {
        skill_variant(world, id, level, 0)
    };
    let Some(picked) = picked else {
        return;
    };
    if target != caster
        && crate::game_loop::helpers::is_playable(world, target)
        && !crate::game_loop::combat::target::is_auto_attackable(world, caster, target)
    {
        crate::game_loop::combat::pvp::update_pvp_status(world, caster);
    }
    let Some(client_id) = crate::game_loop::helpers::client_for_player(world, caster) else {
        return;
    };
    let dont_move = picked.cast_range > 600;
    crate::game_loop::skills::cast::use_magic_skill(
        world, client_id, caster, picked, true, dont_move, None,
    );
}

/// `SkillData.getSkill(id, level, subLevel)` — `SkillHolder.getSkill` is the
/// sub-level 0 form: that exact variant, else the skill's highest plain level
/// when `level` is past it.
fn skill_variant(world: &World, id: i32, level: i32, sub_level: i32) -> Option<Skill> {
    let data = &world.data.skill_data;
    if let Some(s) = data.get_enchanted(id, level, sub_level) {
        return Some(s.clone());
    }
    let max = data.max_level(id);
    (max > 0 && level > max)
        .then(|| data.get(id, max).cloned())
        .flatten()
}

/// `OnCreatureAttackAvoid` — every `TriggerSkillByAvoid` started on the
/// dodger hears the miss (`TriggerSkillByAvoid.onAvoidEvent`). Java's only
/// callers are the auto-attack hit timers, none of them a DOT.
pub(crate) fn fire_avoid_triggers(world: &mut World, attacker: i32, dodger: i32) {
    let listeners: Vec<SkillEffect> = started_skills(world, dodger)
        .into_iter()
        .flat_map(|s| s.effects)
        .filter(|e| matches!(e, SkillEffect::TriggerSkillByAvoid { .. }))
        .collect();
    for effect in listeners {
        let SkillEffect::TriggerSkillByAvoid {
            chance,
            skill_id,
            skill_level,
            target_type,
            skill_level_scale_to,
        } = effect
        else {
            continue;
        };
        if chance == 0 || skill_id == 0 || skill_level == 0 {
            continue;
        }
        if chance < 100 && world.roll(100) > chance {
            continue;
        }
        let Some(base) = skill_by_id(world, skill_id, skill_level) else {
            continue;
        };
        let Some(resolved) = crate::game_loop::skills::cast::resolve_handler_target(
            world,
            dodger,
            attacker,
            target_type,
            &base,
            false,
        ) else {
            continue;
        };
        // No disabled check and no replace: the held copy only steps the
        // level up.
        let held = (skill_level_scale_to > 0)
            .then(|| crate::game_loop::skills::cast::buff_level(world, resolved, skill_id))
            .flatten();
        let fired = match held {
            None => base,
            Some(have) => match skill_by_id(world, skill_id, skill_level_scale_to.min(have + 1)) {
                Some(stepped) => stepped,
                None => continue,
            },
        };
        crate::game_loop::skills::cast::trigger_cast(world, attacker, resolved, fired);
    }
}

/// `event.getAttacker().getInstanceType().isType(_attackerType)`.
fn attacker_type_matches(world: &World, oid: i32, wanted: AttackerType) -> bool {
    match wanted {
        AttackerType::Creature => true,
        AttackerType::Playable => crate::game_loop::helpers::is_playable(world, oid),
        AttackerType::Player => world
            .objects
            .get_component::<crate::model::Player>(&oid)
            .is_some(),
        AttackerType::Attackable => {
            crate::game_loop::npc::npc_template(world, oid)
            .is_some_and(|t| t.is_attackable_class())
            // A summon is an NPC entity here but `Summon`, not `Attackable`,
            // in Java's hierarchy.
            && !crate::game_loop::helpers::is_playable(world, oid)
        }
    }
}

/// `getAttacker().getLevel()` against the `min`/`maxAttackerLevel` window.
fn attacker_level_fits(world: &World, oid: i32, trigger: &DamageTrigger) -> bool {
    let level = super::creature_level(world, oid);
    level >= trigger.min_attacker_level && level <= trigger.max_attacker_level
}

/// The skill both handlers hand to `TargetHandler.getTarget`: the plain
/// `skillId`, or the ladder's first rung.
fn targeting_skill(world: &World, trigger: &DamageTrigger) -> Option<Skill> {
    let (id, level) = trigger
        .trigger_skills
        .first()
        .copied()
        .unwrap_or((trigger.skill_id, trigger.skill_level));
    skill_by_id(world, id, level)
}

/// The shared tail of both handlers once the target is resolved: pick the
/// skill to fire and `triggerCast` it. `caster_of` is the one difference —
/// the dealt side always casts as the attacker, the received side as the
/// target when the fired skill is `SELF`-targeted.
///
/// Without `triggerSkills`: the target's existing copy of the skill decides —
/// it is re-cast only at a higher level, and `skillLevelScaleTo` steps that
/// level up one per fire. With a ladder: the target's current rung is removed
/// silently and the next one cast; standing on the top rung fires nothing.
fn fire_trigger(
    world: &mut World,
    trigger: &DamageTrigger,
    target: i32,
    // `Some(attacker)` on the dealt side: Java checks the attacker's
    // `isSkillDisabled(buffInfo.getSkill())` before scaling there only.
    scale_gate: Option<i32>,
    caster_of: impl Fn(&Skill) -> i32,
) {
    let skill = if trigger.trigger_skills.is_empty() {
        let buff_level =
            crate::game_loop::skills::cast::buff_level(world, target, trigger.skill_id);
        let skill = match buff_level {
            Some(have) if trigger.skill_level_scale_to > 0 => {
                if let Some(attacker) = scale_gate
                    && skill_by_id(world, trigger.skill_id, have).is_some_and(|held| {
                        crate::game_loop::skills::cast::is_skill_disabled(world, attacker, &held)
                    })
                {
                    return;
                }
                skill_by_id(
                    world,
                    trigger.skill_id,
                    trigger.skill_level_scale_to.min(have + 1),
                )
            }
            _ => skill_by_id(world, trigger.skill_id, trigger.skill_level),
        };
        let Some(skill) = skill else {
            return;
        };
        if buff_level.is_some_and(|have| have >= skill.level) {
            return;
        }
        skill
    } else {
        let ladder = &trigger.trigger_skills;
        let mut next = ladder[0];
        for (i, &(id, _)) in ladder.iter().enumerate() {
            if crate::game_loop::skills::cast::buff_level(world, target, id).is_none() {
                continue;
            }
            let Some(&up) = ladder.get(i + 1) else {
                return;
            };
            // `stopSkillEffects(SkillFinishType.SILENT, id)`.
            super::expire_buffs_where(world, target, |_, b| b.skill_id == id);
            next = up;
            break;
        }
        let Some(skill) = skill_by_id(world, next.0, next.1) else {
            return;
        };
        skill
    };
    let caster = caster_of(&skill);
    crate::game_loop::skills::cast::trigger_cast(world, caster, target, skill);
}

/// `OnCreatureDamageDealt` — every `TriggerSkillByDamageDealt` started on the
/// attacker hears the hit (`TriggerSkillByDamageDealt.onAttackEvent`).
pub(crate) fn fire_damage_dealt_triggers(
    world: &mut World,
    attacker: i32,
    target: i32,
    damage: f64,
    hit: DamageHit,
) {
    let listeners: Vec<SkillEffect> = started_skills(world, attacker)
        .into_iter()
        .flat_map(|s| s.effects)
        .filter(|e| {
            matches!(
                e,
                SkillEffect::TriggerSkillByDamageDealt { .. }
                    | SkillEffect::TriggerSkillBySkillDamage { .. }
            )
        })
        .collect();
    for effect in listeners {
        if let SkillEffect::TriggerSkillBySkillDamage {
            attack_skill_id,
            trigger,
        } = &effect
        {
            fire_by_skill_damage(
                world,
                attacker,
                target,
                damage,
                hit,
                *attack_skill_id,
                trigger,
            );
            continue;
        }
        let SkillEffect::TriggerSkillByDamageDealt {
            trigger,
            is_critical,
            allow_normal_attack,
            allow_skill_attack,
            allow_reflect,
            allow_weapons,
        } = effect
        else {
            continue;
        };
        if hit.dot
            || trigger.chance == 0
            || (trigger.trigger_skills.is_empty()
                && (trigger.skill_id == 0 || trigger.skill_level == 0))
            || (!allow_normal_attack && !allow_skill_attack)
        {
            continue;
        }
        // Equality, not "crits allowed": `isCritical=false` fires on
        // non-crits only.
        if is_critical != hit.critical {
            continue;
        }
        if (!allow_skill_attack && hit.skill) || (!allow_normal_attack && !hit.skill) {
            continue;
        }
        if !allow_reflect && hit.reflect {
            continue;
        }
        if attacker == target || !attacker_level_fits(world, attacker, &trigger) {
            continue;
        }
        // One short-circuiting condition in Java, so the roll is spent only
        // when the damage floor passes — and `Rnd.get(100) > chance` lets
        // `chance` itself through.
        if damage < f64::from(trigger.min_damage)
            || world.roll(100) > trigger.chance
            || !attacker_type_matches(world, attacker, trigger.attacker_type)
        {
            continue;
        }
        // `getActiveWeaponItem()` is null for an NPC, so a weapon-gated
        // trigger never fires from one.
        if allow_weapons > 0 && !attacker_weapon_allowed(world, attacker, allow_weapons) {
            continue;
        }
        let Some(skill) = targeting_skill(world, &trigger) else {
            continue;
        };
        let Some(resolved) = crate::game_loop::skills::cast::resolve_handler_target(
            world,
            attacker,
            target,
            trigger.target_type,
            &skill,
            false,
        ) else {
            continue;
        };
        fire_trigger(world, &trigger, resolved, Some(attacker), |_| attacker);
    }
}

/// `TriggerSkillBySkillDamage.onAttackEvent`. `hit.skill_id` is the event's
/// skill (0 for a plain swing).
fn fire_by_skill_damage(
    world: &mut World,
    attacker: i32,
    target: i32,
    damage: f64,
    hit: DamageHit,
    attack_skill_id: i32,
    trigger: &DamageTrigger,
) {
    if hit.dot
        || trigger.chance == 0
        || trigger.skill_id == 0
        || trigger.skill_level == 0
        || attack_skill_id == 0
    {
        return;
    }
    if !hit.skill || hit.skill_id != attack_skill_id {
        return;
    }
    if attacker == target || !attacker_level_fits(world, attacker, trigger) {
        return;
    }
    if damage < f64::from(trigger.min_damage)
        || (trigger.chance < 100 && world.roll(100) > trigger.chance)
        || !attacker_type_matches(world, attacker, trigger.attacker_type)
    {
        return;
    }
    let Some(base) = skill_by_id(world, trigger.skill_id, trigger.skill_level) else {
        return;
    };
    let Some(resolved) = crate::game_loop::skills::cast::resolve_handler_target(
        world,
        attacker,
        target,
        trigger.target_type,
        &base,
        false,
    ) else {
        return;
    };
    // A scale past the last level leaves no skill to trigger.
    let fired = if trigger.skill_level_scale_to > 0
        && let Some(have) =
            crate::game_loop::skills::cast::buff_level(world, resolved, trigger.skill_id)
    {
        match skill_by_id(
            world,
            trigger.skill_id,
            trigger.skill_level_scale_to.min(have + 1),
        ) {
            Some(s) => s,
            None => return,
        }
    } else {
        base
    };
    crate::game_loop::skills::cast::trigger_cast(world, attacker, resolved, fired);
}

/// `OnCreatureDamageReceived` — every `TriggerSkillByDamageReceived` started
/// on the victim hears the hit (`onDamageReceivedEvent`). The target handler
/// runs from the *victim's* side with the attacker as the selection, so `SELF`
/// is the bearer and `ENEMY` whoever hit them.
pub(crate) fn fire_damage_received_triggers(
    world: &mut World,
    victim: i32,
    attacker: i32,
    damage: f64,
    hit: DamageHit,
) {
    let listeners: Vec<SkillEffect> = started_skills(world, victim)
        .into_iter()
        .flat_map(|s| s.effects)
        .filter(|e| matches!(e, SkillEffect::TriggerSkillByDamageReceived { .. }))
        .collect();
    for effect in listeners {
        let SkillEffect::TriggerSkillByDamageReceived {
            trigger,
            hp_percent,
        } = effect
        else {
            continue;
        };
        if hit.dot
            || trigger.chance == 0
            || (trigger.trigger_skills.is_empty()
                && (trigger.skill_id == 0 || trigger.skill_level == 0))
        {
            continue;
        }
        if attacker == victim || !attacker_level_fits(world, attacker, &trigger) {
            continue;
        }
        if damage < f64::from(trigger.min_damage) {
            continue;
        }
        // Unlike the dealt side, a certain trigger spends no roll.
        if trigger.chance < 100 && world.roll(100) > trigger.chance {
            continue;
        }
        // `hpPercent` is an *upper* bound: the bearer must be at or below it.
        if hp_percent < 100 {
            let share = world
                .objects
                .get_component::<Vitals>(&victim)
                .filter(|v| v.max_hp > 0)
                .map(|v| v.cur_hp * 100.0 / v.max_hp as f64)
                .unwrap_or(100.0);
            if share > f64::from(hp_percent) {
                continue;
            }
        }
        if !attacker_type_matches(world, attacker, trigger.attacker_type) {
            continue;
        }
        let Some(skill) = targeting_skill(world, &trigger) else {
            continue;
        };
        let Some(resolved) = crate::game_loop::skills::cast::resolve_handler_target(
            world,
            victim,
            attacker,
            trigger.target_type,
            &skill,
            false,
        ) else {
            continue;
        };
        // `triggerCast(triggerSkill.getTargetType() == SELF ? target :
        // event.getAttacker(), target, triggerSkill)`.
        fire_trigger(world, &trigger, resolved, None, |fired| {
            if fired.target_type == TargetType::Self_ {
                resolved
            } else {
                attacker
            }
        });
    }
}

/// `event.getAttacker().getActiveWeaponItem().getItemType().mask() & _allowWeapons`.
fn attacker_weapon_allowed(world: &World, attacker_oid: i32, mask: u32) -> bool {
    let Some(inv) = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&attacker_oid)
    else {
        return false;
    };
    crate::model::equip_conditions::weapon_condition_passes(mask, inv, &world.data.item_data)
}

/// The augment **activation** skills — Java's `_triggerSkills` map, checked at
/// its two firing sites.
///
/// Java writes the same loop twice with different predicates, so this takes the
/// predicate as `want`:
///
/// - `Creature.onHitTarget` (auto-attack): `ATTACK` on a **non-critical** hit,
///   `CRITICAL` on a critical one — so the two are mutually exclusive there and
///   a crit never fires an `ATTACK` proc.
/// - `SkillCaster` (a finished cast, `!skill.isStatic()`): `MAGIC` when the cast
///   skill is magic, `ATTACK` when it is physical.
///
/// `ATTACK` therefore fires from both sites, which is Java's shape and not a
/// duplicate: a physical *skill* and a plain swing are different events.
///
/// The roll is Java's `Rnd.get(100) < chance` — an integer roll against a
/// `double` chance, so a `chance` of 1.0 is a 1-in-100 proc, not 1-in-1.
///
/// Each proc is `SkillCaster.triggerCast(caster, target, skill, null, false)`:
/// it waits in the hit target's queue, and the fired skill resolves its own
/// `targetType` against the bearer's selection — a self-buff proc lands on
/// the bearer, a debuff proc on whoever they have selected.
fn fire_option_triggers(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    want: impl Fn(crate::data::option_data::OptionSkillType) -> bool,
) {
    let Some(reg) = world
        .objects
        .get_component::<crate::model::components::skills::OptionTriggers>(&caster_oid)
    else {
        return;
    };
    if reg.0.is_empty() {
        return;
    }
    let candidates: Vec<crate::data::option_data::OptionTrigger> =
        reg.0.values().filter(|t| want(t.kind)).copied().collect();

    for t in candidates {
        if t.skill_id == 0 || t.skill_level == 0 {
            continue;
        }
        if (world.roll(100) as f64) >= t.chance {
            continue;
        }
        let Some(skill) = skill_by_id(world, t.skill_id, t.skill_level) else {
            continue;
        };
        crate::game_loop::skills::cast::trigger_cast_at_own_target(
            world, caster_oid, target_oid, skill,
        );
    }
}

/// `Creature.onHitTarget`'s trigger loop — the auto-attack half.
pub(crate) fn fire_option_attack_triggers(
    world: &mut World,
    attacker_oid: i32,
    target_oid: i32,
    crit: bool,
) {
    use crate::data::option_data::OptionSkillType;
    fire_option_triggers(world, attacker_oid, target_oid, |kind| {
        if crit {
            kind == OptionSkillType::Critical
        } else {
            kind == OptionSkillType::Attack
        }
    });
}

/// `SkillCaster.callSkill`'s trigger loop — the finished-cast half, run once
/// per affected target before the skill's own effects land. `magic_type` is
/// the cast skill's, so `1` is magic and `0` physical; a **static** skill (2)
/// fires nothing, which is Java's `!skill.isStatic()` gate around the block.
pub(crate) fn fire_option_cast_triggers(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    magic_type: i32,
) {
    use crate::data::option_data::OptionSkillType;
    if magic_type == 2 {
        return;
    }
    fire_option_triggers(world, caster_oid, target_oid, |kind| match kind {
        OptionSkillType::Magic => magic_type == 1,
        OptionSkillType::Attack => magic_type == 0,
        OptionSkillType::Critical => false,
    });
}

/// `AbsorbDamage.onStart` — fill the bearer's holder for the mode and zero
/// the hits.
///
/// Java's `onExit` drops the holders again; here the listener goes with the
/// buff and the next `onStart` rewrites them, so nothing reads a stale one.
pub(super) fn absorb_damage_start(
    world: &mut World,
    effector: i32,
    effected: i32,
    damage: f64,
    per: bool,
    caster_hp_mod: f64,
) {
    use crate::model::components::skills::AbsorbDamagePools;
    let max_hp = world
        .objects
        .get_component::<crate::model::components::stats::Vitals>(&effector)
        .map_or(0.0, |v| f64::from(v.max_hp));
    let amount = damage + (max_hp * caster_hp_mod) / 100.0;
    if !world.objects.has_component::<AbsorbDamagePools>(&effected) {
        world
            .objects
            .add_components(&effected, AbsorbDamagePools::default());
    }
    if let Some(pools) = world
        .objects
        .get_component_mut::<AbsorbDamagePools>(&effected)
    {
        if per {
            pools.per = amount;
        } else {
            pools.diff = amount;
        }
        pools.hits = 0;
    }
}

/// The `AbsorbDamage`, `ReduceDamage` and `DamageEnabledByClass` listeners
/// of `OnCreatureDamageReceived`, folded the way `EventDispatcher` does: the
/// first return is kept, an overriding one replaces it, and a
/// non-overriding, aborting one stops the walk. Absorb and Reduce each see
/// the event's own damage and override, so the last of them is the damage
/// that goes on.
///
/// `DamageEnabledByClass` answers any attacker but a player of its classes
/// with `DamageReturn(false, false, true, 0)` — **not** an override, so it
/// never changes the damage: as the first return it is kept (and then
/// ignored by `reduceCurrentHp`, damage untouched, unless a later listener
/// overrides it), and after another return it only stops the listeners
/// behind it. Java's quirk, kept: the effect named for blocking damage blocks
/// none.
///
/// `None` when nothing overrides, and on a DoT tick (Absorb and Reduce
/// return nothing then, and `DamageEnabledByClass` cannot change damage).
pub(crate) fn absorb_damage(
    world: &mut World,
    victim: i32,
    attacker: i32,
    damage: f64,
    hit: DamageHit,
) -> Option<f64> {
    use crate::model::components::skills::AbsorbDamagePools;
    if hit.dot {
        return None;
    }
    let listeners: Vec<(i32, SkillEffect)> = started_skills(world, victim)
        .into_iter()
        .flat_map(|s| {
            let id = s.id;
            s.effects.into_iter().filter_map(move |e| match e {
                SkillEffect::AbsorbDamage { .. }
                | SkillEffect::ReduceDamage { .. }
                | SkillEffect::DamageEnabledByClass { .. } => Some((id, e)),
                _ => None,
            })
        })
        .collect();
    let attacker_class = world
        .objects
        .get_component::<Player>(&attacker)
        .map(|p| p.class_id);
    let mut out = None;
    let mut returned = false;
    for (skill_id, listener) in listeners {
        if let SkillEffect::DamageEnabledByClass { allowed_classes } = &listener {
            if attacker_class.is_some_and(|c| allowed_classes.contains(&c)) {
                continue;
            }
            if returned {
                break;
            }
            returned = true;
            continue;
        }
        returned = true;
        let (per, hits) = match listener {
            SkillEffect::AbsorbDamage { per, hits, .. } => (per, hits),
            // `ReduceDamage.onDamageReceivedEvent`.
            SkillEffect::ReduceDamage { amount, per } => {
                out = Some(if per {
                    damage - (damage * (amount / 100.0))
                } else {
                    let ignore = crate::game_loop::helpers::stat_add(
                        world,
                        attacker,
                        crate::model::stats::Stat::IgnoreReduceDamage,
                    );
                    damage - (amount - ignore).max(0.0)
                });
                continue;
            }
            _ => continue,
        };
        let pools = world
            .objects
            .get_component::<AbsorbDamagePools>(&victim)
            .copied()
            .unwrap_or_default();
        if per {
            out = Some(damage - (damage / 100.0) * pools.per);
            continue;
        }
        let new_left = (pools.diff - damage).max(0.0);
        out = Some((damage - pools.diff).max(0.0));
        let mut stop = false;
        let mut hits_used = pools.hits;
        if hits != -1 {
            hits_used += 1;
            stop = hits_used > hits;
        }
        if let Some(p) = world
            .objects
            .get_component_mut::<AbsorbDamagePools>(&victim)
        {
            if !stop {
                p.hits = hits_used;
            }
            if new_left > 0.0 {
                p.diff = new_left;
            }
        }
        if (stop || new_left <= 0.0)
            && crate::game_loop::abnormal::has_buff(world, victim, skill_id)
        {
            super::handle_buff_expire(world, victim, skill_id);
        }
    }
    out
}

/// The `CheatDeath` listener `PlayerStatus.reduceHp` asks for before a lethal
/// blow lands: present, and the bearer is under neither `BLOCK_RESURRECTION`
/// nor `RESIST_CHEAT_DEATH`.
pub(crate) fn can_cheat_death(world: &World, player: i32) -> bool {
    started_skills(world, player).iter().any(|s| {
        s.effects
            .iter()
            .any(|e| matches!(e, SkillEffect::CheatDeath { .. }))
    }) && !super::damage::has_any_abnormal(
        world,
        player,
        &[
            "BLOCK_RESURRECTION".to_string(),
            "RESIST_CHEAT_DEATH".to_string(),
        ],
    )
}

/// `CheatDeath.onPlayerCheatDeath` for every listener on the player. Java's
/// percent legs divide two ints (`_hpPercent / 100`), so anything under 100
/// sets the pool to 0.
pub(crate) fn cheat_death(world: &mut World, player: i32) {
    use crate::model::components::stats::Vitals;
    let listeners: Vec<(Skill, SkillEffect)> = started_skills(world, player)
        .into_iter()
        .flat_map(|s| {
            s.effects
                .clone()
                .into_iter()
                .filter(|e| matches!(e, SkillEffect::CheatDeath { .. }))
                .map(move |e| (s.clone(), e))
        })
        .collect();
    for (skill, effect) in listeners {
        let SkillEffect::CheatDeath {
            hp,
            mp,
            cp,
            hp_percent,
            mp_percent,
            cp_percent,
            removed,
            trigger_skills,
        } = effect
        else {
            continue;
        };
        let set = |world: &mut World, hp: Option<f64>, mp: Option<f64>, cp: Option<f64>| {
            if let Some(v) = world.objects.get_component_mut::<Vitals>(&player) {
                if let Some(hp) = hp {
                    v.cur_hp = hp.min(f64::from(v.max_hp));
                }
                if let Some(mp) = mp {
                    v.cur_mp = mp.min(f64::from(v.max_mp));
                }
            }
            if let Some(cp) = cp
                && let Some(p) = world
                    .objects
                    .get_component_mut::<crate::model::components::stats::PlayerVitals>(&player)
            {
                p.cur_cp = cp.min(f64::from(p.max_cp));
            }
        };
        let fixed = |v: i32, floor: i32| (v > floor).then_some(f64::from(v));
        set(world, fixed(hp, 0), fixed(mp, -1), fixed(cp, -1));
        // `getMaxRecoverable*`.
        let (max_hp, max_mp) = world
            .objects
            .get_component::<Vitals>(&player)
            .map_or((0.0, 0.0), |v| (f64::from(v.max_hp), f64::from(v.max_mp)));
        let max_cp = world
            .objects
            .get_component::<crate::model::components::stats::PlayerVitals>(&player)
            .map_or(0.0, |p| f64::from(p.max_cp));
        let max_hp = super::max_recoverable(
            world,
            player,
            crate::model::stats::Stat::MaxRecoverableHp,
            max_hp,
        );
        let max_cp = super::max_recoverable(
            world,
            player,
            crate::model::stats::Stat::MaxRecoverableCp,
            max_cp,
        );
        let max_mp = super::max_recoverable(
            world,
            player,
            crate::model::stats::Stat::MaxRecoverableMp,
            max_mp,
        );
        let share =
            |max: f64, pct: i32, floor: i32| (pct > floor).then(|| max * f64::from(pct / 100));
        set(
            world,
            share(max_hp, hp_percent, 0),
            share(max_mp, mp_percent, -1),
            share(max_cp, cp_percent, -1),
        );
        for (id, level) in trigger_skills {
            if let Some(called) = world.data.skill_data.get(id, level).cloned() {
                crate::game_loop::skills::cast::trigger_cast(world, player, player, called);
            }
        }
        if removed && skill.operate_type != crate::model::skill::target::OperateType::Passive {
            super::handle_buff_expire(world, player, skill.id);
        }
    }
    // The damage path that asked broadcasts the pools once this returns.
}

/// `isAffected(EffectFlag.CHEAPSHOT)`, over the bearer's buffs and started
/// passives (Silent Mind 946 is a passive, whose flags no buff carries).
pub(crate) fn is_cheap_shot(world: &World, oid: i32) -> bool {
    started_skills(world, oid).iter().any(|s| {
        s.effects
            .iter()
            .any(|e| matches!(e, SkillEffect::CheapShot))
    })
}

/// `CallSkillByEnemyRace.instant` — `SkillCaster.callSkill` the skill listed
/// for the effected's race, over that skill's own affected targets.
///
/// Java's `callSkill` also runs the raid curse, the raid-boss heal/buff block,
/// raid/champion flagging and the `onSkillSee` scan; none of them reach this
/// carrier's debuffs (Constraint's race legs, `castRange -1`, `SINGLE`).
pub(super) fn call_skill_by_enemy_race(
    world: &mut World,
    effector: i32,
    effected: i32,
    skills: &[(crate::enums::Race, i32)],
    skill_level: i32,
) {
    let Some(race) = crate::game_loop::skills::conditions::race_of(world, effected) else {
        return;
    };
    let Some(&(_, skill_id)) = skills.iter().find(|&&(r, _)| r == race) else {
        return;
    };
    let Some(called) = world.data.skill_data.get(skill_id, skill_level).cloned() else {
        return;
    };
    let targets =
        crate::game_loop::skills::affect::targets_affected(world, effector, effected, &called);
    // `callSkill`: a disabled caster can't finish a bad skill, and a toggle
    // already up stays as it is.
    if called.is_bad() && crate::game_loop::skills::abnormal::is_disabled(world, effector) {
        return;
    }
    if called.operate_type == crate::model::skill::target::OperateType::Toggle
        && crate::game_loop::abnormal::has_buff(world, effector, called.id)
    {
        return;
    }
    if targets.is_empty() {
        return;
    }
    crate::game_loop::skills::cast::call_skill_on_targets(world, effector, targets, &called);
    crate::game_loop::skills::cast::apply_self_effects(world, effector, &called);
}

/// `CallSkill.instant` — trigger-cast another skill at the effected.
///
/// A called skill with a `hitTime` plays its animation now and lands that long
/// after (`ThreadPool.schedule(() -> triggerCast(...), hitTime)`); one without
/// lands at once.
pub(super) fn call_skill(
    world: &mut World,
    effector: i32,
    effected: i32,
    skill: &Skill,
    effect: &SkillEffect,
) {
    use crate::game_loop::abnormal::has_buff;
    let &SkillEffect::CallSkill {
        skill_id,
        skill_level,
        skill_sub_level,
        skill_level_scale_to,
        chance,
        ref checks,
    } = effect
    else {
        return;
    };
    if let Some(abnormal) = &checks.abnormal_type
        && !crate::game_loop::skills::effects::damage::has_any_abnormal(
            world,
            effected,
            std::slice::from_ref(abnormal),
        )
    {
        return;
    }
    if chance < 100 && world.roll(100) > chance {
        return;
    }
    // `targetCheckSkillId`: a copy at `targetCheckSkillLevel` or lower stops it.
    if checks.target_check_skill_ids.iter().any(|&id| {
        crate::game_loop::skills::cast::buff_level(world, effected, id)
            .is_some_and(|have| checks.target_check_skill_level >= have)
    }) {
        return;
    }
    if !checks
        .affected_by
        .iter()
        .all(|&id| has_buff(world, effected, id))
    {
        return;
    }
    // Java's `isNotAffectedBySkillId` loop walks `_isAffectedBySkillId`.
    if !checks.not_affected_by.is_empty()
        && checks
            .affected_by
            .iter()
            .any(|&id| has_buff(world, effected, id))
    {
        return;
    }
    let with_sub = |world: &World, level: i32| {
        world
            .data
            .skill_data
            .get_enchanted(skill_id, level, skill_sub_level)
            .cloned()
    };
    let called = if skill_level_scale_to <= 0 {
        if skill_level == 0 {
            // Mobius: "Use 0 to trigger max effector learned skill level."
            let Some(known) = learned_level(world, effector, skill_id).filter(|&l| l > 0) else {
                return;
            };
            with_sub(world, known)
        } else {
            with_sub(world, skill_level)
        }
    } else {
        match crate::game_loop::skills::cast::buff_level(world, effected, skill_id) {
            Some(have) => skill_by_id(world, skill_id, skill_level_scale_to.min(have + 1)),
            None => with_sub(world, skill_level),
        }
    };
    let Some(called) = called else {
        return;
    };
    // "Prevent infinite loop."
    if skill.id == called.id && skill.level == called.level {
        return;
    }
    cast_after_hit_time(world, effector, effected, called);
}

/// The tail `CallSkill` and `ComboSkill` share: a skill with a `hitTime` is
/// shown (`MagicSkillUse`, unless it is disabled, which drops it) and
/// `triggerCast` once that has played out; anything else is cast now.
fn cast_after_hit_time(world: &mut World, effector: i32, effected: i32, called: Skill) {
    if called.hit_time > 0 {
        if crate::game_loop::skills::cast::is_skill_disabled(world, effector, &called) {
            return;
        }
        if let (Some(from), Some(to)) = (
            crate::game_loop::space::position::maybe_position(world, effector),
            crate::game_loop::space::position::maybe_position(world, effected),
        ) {
            // `new MagicSkillUse(effector, effected, displayId, level,
            // hitTime, 0)`.
            let pkt = crate::network::server_packets::magic_skill_use_raw(
                (effector, from.x, from.y, from.z),
                (effected, to.x, to.y, to.z),
                called.id,
                called.level,
                called.hit_time,
            );
            crate::game_loop::net::broadcast::broadcast_including_self(world, effector, &pkt);
        }
        world.scheduler.schedule(
            world.tick + crate::scheduler::ms_to_ticks(called.hit_time),
            crate::scheduler::ScheduledTask::CallSkillCast {
                caster: effector,
                target: effected,
                skill_id: called.id,
                skill_level: called.level,
                skill_sub_level: called.sub_level,
            },
        );
    } else {
        crate::game_loop::skills::cast::trigger_cast(world, effector, effected, called);
    }
}

/// `ComboSkill.instant`.
pub(crate) fn combo_skill(
    world: &mut World,
    effector: i32,
    effected: i32,
    skill: &Skill,
    effect: &SkillEffect,
) {
    use crate::game_loop::abnormal::has_buff;
    use crate::model::skill::effects::ComboMode;
    let &SkillEffect::ComboSkill {
        skill: (id, level, sub_level),
        check,
        check2,
        mode,
        chance,
    } = effect
    else {
        return;
    };
    let ready = match mode {
        ComboMode::Dual => has_buff(world, effected, check),
        ComboMode::Triple => has_buff(world, effected, check) && has_buff(world, effected, check2),
        ComboMode::Unchecked => true,
    };
    if !ready {
        return;
    }
    // `>=`, unlike the other triggers' `>`.
    if chance < 100 && world.roll(100) >= chance {
        return;
    }
    let Some(called) = skill_variant(world, id, level, sub_level) else {
        return;
    };
    // "Prevent infinite loop."
    if skill.id == called.id && skill.level == called.level {
        return;
    }
    cast_after_hit_time(world, effector, effected, called);
}

/// `TriggerSkillByTargetType.instant`.
pub(crate) fn trigger_by_target_type(
    world: &mut World,
    effector: i32,
    effected: i32,
    effect: &SkillEffect,
) {
    let &SkillEffect::TriggerSkillByTargetType { ally, enemy } = effect else {
        return;
    };
    if !world.objects.has_component::<Player>(&effector) {
        return;
    }
    let (id, level) =
        if crate::game_loop::combat::target::is_auto_attackable(world, effector, effected) {
            enemy
        } else {
            ally
        };
    if let Some(fired) = skill_variant(world, id, level, 0) {
        crate::game_loop::skills::cast::trigger_cast(world, effector, effected, fired);
    }
}

/// `TriggerSkillWithDelay.instant`: each skill `triggerCast` once the running
/// total of the delays has passed. Riding [`ScheduledTask::CallSkillCast`],
/// which casts the same way.
///
/// [`ScheduledTask::CallSkillCast`]: crate::scheduler::ScheduledTask::CallSkillCast
pub(crate) fn trigger_with_delay(
    world: &mut World,
    effector: i32,
    effected: i32,
    effect: &SkillEffect,
) {
    let SkillEffect::TriggerSkillWithDelay { skills, delays } = effect else {
        return;
    };
    let mut delay = 0;
    // `_delay.get(index++)` throws past the list's end, which stops the loop.
    for (&(skill_id, skill_level), &step) in skills.iter().zip(delays) {
        delay += step;
        world.scheduler.schedule(
            world.tick + crate::scheduler::ms_to_ticks(delay),
            crate::scheduler::ScheduledTask::CallSkillCast {
                caster: effector,
                target: effected,
                skill_id,
                skill_level,
                skill_sub_level: 0,
            },
        );
    }
}

/// `TriggerSkill.instant`.
pub(crate) fn trigger_skill(
    world: &mut World,
    effector: i32,
    effected: i32,
    skill: &Skill,
    effect: &SkillEffect,
) {
    let &SkillEffect::TriggerSkill {
        skill: (id, level),
        target_type,
        adjust_level,
    } = effect
    else {
        return;
    };
    if !world.objects.has_component::<Player>(&effector) {
        return;
    }
    let gate = if adjust_level {
        skill_variant(world, id, skill.level, skill.sub_level)
    } else {
        skill_variant(world, id, level, 0)
    };
    let Some(gate) = gate else {
        return;
    };
    if crate::game_loop::skills::cast::resolve_handler_target(
        world,
        effector,
        effected,
        target_type,
        &gate,
        false,
    )
    .is_none()
    {
        return;
    }
    // Java resolves the target and the adjusted level, then casts the plain
    // `_skill.getSkill()` on the effected regardless.
    if let Some(cast) = skill_variant(world, id, level, 0) {
        crate::game_loop::skills::cast::trigger_cast(world, effector, effected, cast);
    }
}

/// The `CallSkill` cast that waited out its `hitTime`.
pub(crate) fn handle_call_skill_cast(
    world: &mut World,
    caster: i32,
    target: i32,
    skill_id: i32,
    skill_level: i32,
    skill_sub_level: i32,
) {
    let skill = world
        .data
        .skill_data
        .get_enchanted(skill_id, skill_level, skill_sub_level)
        .cloned();
    if let Some(skill) = skill {
        crate::game_loop::skills::cast::trigger_cast(world, caster, target, skill);
    }
}

/// `Creature.getSkillLevel(id)` — a player's known level, or the level on an
/// NPC's template skill list.
fn learned_level(world: &World, oid: i32, skill_id: i32) -> Option<i32> {
    if world.objects.has_component::<Player>(&oid) {
        return crate::game_loop::skills::cast::known_skill_level(world, oid, skill_id);
    }
    crate::game_loop::npc::npc_template(world, oid)?
        .skill_list
        .iter()
        .find(|&&(id, _)| id == skill_id)
        .map(|&(_, level)| level)
}

/// `CallSkillOnActionTime.onActionTime` — one pulse of an aura toggle.
///
/// A synergy (`A6`) pulse first lands on the effector itself. Then, for every
/// creature within the pulsed skill's `affectRange` of the effector, Java
/// resolves that skill's own `targetType` against the creature
/// (`getTarget(effector, c, false, false, false)`) and `triggerCast`s at
/// whatever it yields — which expands the skill's affect scope around that
/// target. Nothing is deduplicated: a party-scope aura is re-applied once per
/// nearby creature, which is what keeps it refreshed, and a debuff aura rolls
/// to land once per attempt.
pub(crate) fn call_skill_on_action_time(
    world: &mut World,
    effector_oid: i32,
    skill_id: i32,
    skill_level: i32,
) {
    let Some(trigger) = skill_by_id(world, skill_id, skill_level) else {
        return;
    };
    if trigger.synergy {
        apply_skill_effects(world, effector_oid, effector_oid, &trigger);
    }
    let range = trigger.affect_range as f64;
    let nearby: Vec<i32> =
        crate::game_loop::space::visibility::visible_creatures(world, effector_oid)
            .into_iter()
            .filter(|&c| {
                crate::geo::distance::distance_3d(world, effector_oid, c)
                    .is_some_and(|d| d <= range)
            })
            .collect();
    for creature in nearby {
        let Some(target) = crate::game_loop::skills::cast::resolve_handler_target(
            world,
            effector_oid,
            creature,
            trigger.target_type,
            &trigger,
            false,
        ) else {
            continue;
        };
        crate::game_loop::skills::cast::trigger_cast(world, effector_oid, target, trigger.clone());
    }
}

/// `BlockSkill`'s `ON_CREATURE_SKILL_USE` listener: a cast whose magic type
/// or skill id is on any started `BlockSkill`'s lists terminates in
/// `checkUseConditions` (bare `ActionFailed`). Java only fires the event from
/// `checkUseConditions`, so trigger casts, which skip it, pass.
pub(crate) fn skill_use_blocked(world: &World, caster: i32, skill: &Skill) -> bool {
    started_skills(world, caster)
        .iter()
        .flat_map(|s| s.effects.iter())
        .any(|e| match e {
            SkillEffect::BlockSkill {
                magic_types,
                skill_ids,
            } => magic_types.contains(&skill.magic_type) || skill_ids.contains(&skill.id),
            _ => false,
        })
}

/// `Creature.isIgnoringSkillEffects(id, level)`, built from the started
/// `ResistSkill` holders: `applyEffects` lands nothing at all — instant,
/// continuous or self — from a resisted skill. Java keys the holders by skill
/// id and keeps the **first** holder's level (a second `ResistSkill` naming
/// the same id only bumps a refcount), and a level below 1 matches any level.
pub(crate) fn is_ignoring_skill_effects(world: &World, oid: i32, id: i32, level: i32) -> bool {
    started_skills(world, oid)
        .iter()
        .flat_map(|s| s.effects.iter())
        .filter_map(|e| match e {
            SkillEffect::ResistSkill { skills } => Some(skills.iter()),
            _ => None,
        })
        .flatten()
        .find(|(skill_id, _)| *skill_id == id)
        .is_some_and(|&(_, l)| l < 1 || l == level)
}

/// `Synergy.onActionTime` — the song/dance combo aura. Returns Java's
/// `onActionTime` result: `false` (which retires a toggle) only for a dead
/// effector; every other path returns `skill.isToggle()`.
///
/// Every `required_slots` abnormal must be on the effector, else nothing
/// happens this tick. Then the `optional_slots` it carries are counted: below
/// `min_slot` the party buff is stopped on the effector; otherwise the party
/// buff at level `min(count − 1, skill_level_scale_to)` is resolved against
/// its own target type, and if the effector already holds a buff of that
/// abnormal type at a **different** abnormal level than `count − 1`, the
/// party buff is stopped instead of recast — the next tick casts the new
/// level. (Java compares against `count − 1`, not the capped level, kept.)
#[allow(clippy::too_many_arguments)]
pub(crate) fn synergy_tick(
    world: &mut World,
    effector: i32,
    effected: i32,
    required_slots: &[String],
    optional_slots: &[String],
    party_buff_skill_id: i32,
    skill_level_scale_to: i32,
    min_slot: i32,
) -> bool {
    if crate::game_loop::helpers::is_dead(world, effector) {
        return false;
    }
    let has = |world: &World, slot: &String| {
        super::damage::has_any_abnormal(world, effector, std::slice::from_ref(slot))
    };
    if !required_slots.iter().all(|s| has(world, s)) {
        return true;
    }
    let count = optional_slots.iter().filter(|s| has(world, s)).count() as i32;
    if count < min_slot {
        super::handle_buff_expire(world, effector, party_buff_skill_id);
        return true;
    }
    let level = (count - 1).min(skill_level_scale_to);
    let Some(party_buff) = skill_by_id(world, party_buff_skill_id, level) else {
        return true;
    };
    let Some(target) = crate::game_loop::skills::cast::resolve_handler_target(
        world,
        effector,
        effected,
        party_buff.target_type,
        &party_buff,
        false,
    )
    .filter(|&t| crate::game_loop::npc::is_creature(world, t)) else {
        return true;
    };
    let current_level = world
        .objects
        .get_component::<Buffs>(&effector)
        .and_then(|b| {
            b.0.iter()
                .find(|x| x.abnormal_type == party_buff.abnormal_type)
                .map(|x| x.abnormal_level)
        });
    if current_level.is_some_and(|l| l != count - 1) {
        super::handle_buff_expire(world, effector, party_buff_skill_id);
    } else {
        crate::game_loop::skills::cast::trigger_cast(world, effector, target, party_buff);
    }
    true
}
