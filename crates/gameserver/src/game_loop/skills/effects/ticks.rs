use super::SkillHit;
use super::apply_skill_damage;
use super::apply_skill_effects;
use super::broadcast_target_buffs;
use super::broadcast_vitals;
use super::buff_level;
use super::buffs_snapshot;
use super::dot_interval_ticks;
use super::dot_tick_damage;
use super::fear_action;
use super::maybe_buff_level;
use super::recompute_max_vitals;
use super::recompute_npc_buffed_stats;
use super::refresh_abnormal_visuals;
use super::refresh_summon_info;
use super::remove_attack_traits;
use super::remove_defence_traits;
use super::remove_skill_rates;
use super::set_collision_grown;
use super::stop_bot_report_punishment;
use super::stop_fake_death;
use crate::game_loop::abnormal::has_buff;
use crate::game_loop::moderation::bot_report;
use crate::game_loop::{helpers, skills};

use crate::model::components::skills::Buffs;
use crate::model::components::stats::StatModifiers;
use crate::model::components::stats::Vitals;
use crate::model::punishment::PunishmentType;
use crate::model::skill::Skill;
use crate::model::skill::active_buff::ActiveBuff;
use crate::model::skill::effects::SkillEffect;
use crate::model::skill::target::OperateType;
use crate::network::server_packets;
use crate::network::server_packets::{SmParam, sm_ids};
use crate::scheduler::ScheduledTask;
use crate::world::World;

/// `DamOverTime.onActionTime` — one poison/bleed tick. Deals
/// `power * getTicksMultiplier()` from `caster` to `target` for each of the
/// skill's DoT effects, then reschedules itself. The chain stops (Java's
/// fixed-rate task cancelled by `BuffFinishTask`) when the buff is no longer
/// present — its `BuffExpire` removes it at `abnormalTime` — or the target is
/// dead. `can_kill == false` clamps each tick to leave the target at 1 HP
/// (Java: "Fix for players dying by DOTs"). A non-toggle DoT never
/// self-cancels on the tick's own return value (`BuffInfo.onTick` only cancels
/// toggles), so the reschedule is unconditional while the buff lives.
pub(crate) fn handle_dam_over_time_tick(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill_id: i32,
    skill_level: i32,
) {
    // Buff gone (expired / removed / dispelled) → end the tick chain.
    // A subordinated skill can sit twice (one copy per caster): the chain
    // belongs to the copy its caster landed.
    let buff_present = world
        .objects
        .get_component::<Buffs>(&target_oid)
        .is_some_and(|b| {
            b.0.iter()
                .any(|x| x.skill_id == skill_id && (x.effector == 0 || x.effector == caster_oid))
        });
    if !buff_present {
        return;
    }
    // Dead target → stop (Java `onActionTime`: `isDead()` bails).
    if helpers::is_dead(world, target_oid) {
        return;
    }
    let Some(skill) = skills::skill_by_id(world, skill_id, skill_level) else {
        return;
    };
    // Effector name for the damage message (`Player.sendDamageMessage`); empty
    // for an NPC effector (no client to message — the base no-op).

    let ratio_ms = world.cfg.character.effect_tick_ratio_ms;
    let mut interval = 0;
    // Set when a tick returns Java's `false` for a *toggle*, which cancels it
    // (`BuffInfo.onTick` only honours the return value for toggles).
    let mut deactivate_toggle = false;
    let is_toggle = skill.operate_type == crate::model::skill::target::OperateType::Toggle;

    // `BuffInfo._item` — whether a potion or elixir landed this buff, for the
    // over-time heals' `ADDITIONAL_POTION_*` bonus.
    let item_potion = world
        .objects
        .get_component::<Buffs>(&target_oid)
        .and_then(|b| b.0.iter().find(|x| x.skill_id == skill_id))
        .is_some_and(|b| b.item_potion);
    for effect in &skill.effects {
        match effect {
            // `HealOverTime.onActionTime`. `power` is negative for the upkeep
            // toggles, so this both heals and drains.
            SkillEffect::HealOverTime { power, ticks } if *ticks > 0 => {
                interval = dot_interval_ticks(*ticks, ratio_ms);
                let Some(v) = world.objects.get_component::<Vitals>(&target_oid).copied() else { continue };
                // Java's ceiling is **`getMaxRecoverableHp()`**, not `getMaxHp()`
                // — `getValue(MAX_RECOVERABLE_HP, getMaxHp())`. `LimitHp`'s two
                // carriers, Noblesse Harmony (1326) and Noblesse Symphony
                // (1327), are both learnable, so a regeneration running on a
                // capped target has to stop at the cap like an instant heal
                // does.
                let max_hp = crate::game_loop::skills::effects::max_recoverable(
                    world,
                    target_oid,
                    crate::model::stats::Stat::MaxRecoverableHp,
                    v.max_hp as f64,
                );
                // Java's early bails: at full HP a healing tick is skipped, and
                // a draining one is skipped when it would take the target to 0.
                // (With a negative power the second test is `hp + |power| <= 0`,
                // which never fires — ported as written rather than "fixed".)
                if *power > 0.0 {
                    if v.cur_hp >= max_hp {
                        deactivate_toggle |= is_toggle;
                        continue;
                    }
                } else if v.cur_hp - *power <= 0.0 {
                    deactivate_toggle |= is_toggle;
                    continue;
                }
                // A potion's `ADDITIONAL_POTION_HP / ticks` and Potion Mastery.
                let mut tick_power = *power;
                if item_potion {
                    tick_power += super::potion_bonus(
                        world,
                        target_oid,
                        crate::model::stats::Stat::AdditionalPotionHp,
                        true,
                    ) / f64::from(*ticks);
                    tick_power *= super::potion_mastery_mul(world, target_oid);
                }
                let mut hp = v.cur_hp + dot_tick_damage(tick_power, *ticks, ratio_ms);
                // Cap at max when healing, floor at 1 when draining — a HoT
                // upkeep never kills its owner.
                hp = if *power > 0.0 { hp.min(max_hp) } else { hp.max(1.0) };
                if let Some(vit) = world.objects.get_component_mut::<Vitals>(&target_oid) {
                    vit.cur_hp = hp;
                }
                broadcast_vitals(world, target_oid);
            }
            // `ManaDamOverTime.onActionTime` — MP upkeep. Shares this arm with
            // `MpConsumePerLevel` (the fighter-toggle upkeep effect): Java's
            // formula for the latter is `power * getTicksMultiplier()` whenever
            // the skill has no `abnormalTime`, which is every instance in this
            // datapack (all 19 are toggles/`AU` skills), so the two are
            // computed identically here. Split them out if a skill ever pairs
            // `MpConsumePerLevel` with an `abnormalTime` (the level-scaled
            // `((level-1)/7.5) * base * abnormalTime` branch) — no skill in
            // this datapack does, so that branch is unreachable rather than
            // pending.
            // `Fear.onActionTime` — keep running. Java passes `null` for the
            // effector here (not the caster it had at `onStart`), so every
            // repeat steers by the victim's current heading: they keep going
            // the way the first shove threw them instead of being re-aimed
            // away from a caster who may be dead, gone or long out of range.
            SkillEffect::Fear { ticks } if *ticks > 0 => {
                interval = dot_interval_ticks(*ticks, ratio_ms);
                fear_action(world, None, target_oid);
            }
            // `ChameleonRest.onActionTime` — Relax's stand-up and out-of-MP
            // stops, **without** its HP-full stop: you are resting to hide,
            // not to heal, so a full HP bar does not retire it.
            SkillEffect::ChameleonRest { power, ticks } if *ticks > 0 => {
                interval = dot_interval_ticks(*ticks, ratio_ms);
                if world.objects.has_component::<crate::model::Player>(&target_oid)
                    && !crate::game_loop::character::sit_stand::is_sitting(world, target_oid)
                {
                    deactivate_toggle |= is_toggle;
                    continue;
                }
                let Some(v) = world.objects.get_component::<Vitals>(&target_oid).copied() else {
                    continue;
                };
                let drain = dot_tick_damage(*power, *ticks, ratio_ms);
                // Java compares before spending and bails on `>`, so a tick that
                // costs exactly the remaining MP still runs.
                if drain > v.cur_mp {
                    helpers::send_sm_bare_to_player(world, target_oid, server_packets::sm_ids::YOUR_SKILL_WAS_DEACTIVATED_DUE_TO_LACK_OF_MP);
                    deactivate_toggle = true;
                    continue;
                }
                helpers::spend_mp(world, target_oid, drain);
                broadcast_vitals(world, target_oid);
            }
            // `CallSkillOnActionTime.onActionTime` — the aura pulse. A dead
            // effector returns `false`, which retires the toggle.
            SkillEffect::CallSkillOnActionTime { skill_id, skill_level, ticks } if *ticks > 0 => {
                interval = dot_interval_ticks(*ticks, ratio_ms);
                if helpers::is_dead(world, caster_oid) {
                    deactivate_toggle |= is_toggle;
                    continue;
                }
                super::triggers::call_skill_on_action_time(world, caster_oid, *skill_id, *skill_level);
            }
            SkillEffect::Synergy {
                required_slots,
                optional_slots,
                party_buff_skill_id,
                skill_level_scale_to,
                min_slot,
                ticks,
            } if *ticks > 0 => {
                interval = dot_interval_ticks(*ticks, ratio_ms);
                let keep = super::triggers::synergy_tick(
                    world,
                    caster_oid,
                    target_oid,
                    required_slots,
                    optional_slots,
                    *party_buff_skill_id,
                    *skill_level_scale_to,
                    *min_slot,
                );
                deactivate_toggle |= is_toggle && !keep;
            }
            // `SkillTurningOverTime.onActionTime` returns `false` every tick,
            // which retires a toggle carrier after its first pulse — Java's
            // shape, kept (no toggle carries it on this dist).
            SkillEffect::SkillTurningOverTime {
                chance,
                static_chance,
                ticks,
            } if *ticks > 0 => {
                interval = dot_interval_ticks(*ticks, ratio_ms);
                super::control::skill_turning_tick(
                    world,
                    caster_oid,
                    target_oid,
                    &skill,
                    *chance,
                    *static_chance,
                );
                deactivate_toggle |= is_toggle;
            }
            // `ManaHealOverTime.onActionTime` — the mirror of the drain arm
            // below. Java's two early-outs are asymmetric: a **positive** power
            // stops once MP is already full, a negative one stops when the tick
            // would take MP to zero or below, and the write floors at 1 rather
            // than 0 — a drain wearing this handler can never empty the pool.
            SkillEffect::ManaHealOverTime { power, ticks } if *ticks > 0 => {
                interval = dot_interval_ticks(*ticks, ratio_ms);
                let Some(v) = world.objects.get_component::<Vitals>(&target_oid).copied() else {
                    continue;
                };
                if v.dead {
                    continue;
                }
                // `getMaxRecoverableMp()` — `MAX_RECOVERABLE_MP` over `maxMp`.
                let ceiling = crate::game_loop::skills::effects::max_recoverable(
                    world,
                    target_oid,
                    crate::model::stats::Stat::MaxRecoverableMp,
                    v.max_mp as f64,
                );
                if *power > 0.0 {
                    if v.cur_mp >= ceiling {
                        continue;
                    }
                } else if v.cur_mp - *power <= 0.0 {
                    continue;
                }
                let tick_power = *power
                    + super::potion_bonus(
                        world,
                        target_oid,
                        crate::model::stats::Stat::AdditionalPotionMp,
                        item_potion,
                    ) / f64::from(*ticks);
                let delta = dot_tick_damage(tick_power, *ticks, ratio_ms);
                let restored = if *power > 0.0 {
                    (v.cur_mp + delta).min(ceiling)
                } else {
                    (v.cur_mp + delta).max(1.0)
                };
                if let Some(vit) = world.objects.get_component_mut::<Vitals>(&target_oid) {
                    vit.cur_mp = restored;
                }
                broadcast_vitals(world, target_oid);
            }
            // `CpHealOverTime.onActionTime`: the HP arm's bails and clamps on
            // CP, up to `getMaxRecoverableCp()`.
            SkillEffect::CpHealOverTime { power, ticks } if *ticks > 0 => {
                interval = dot_interval_ticks(*ticks, ratio_ms);
                if helpers::is_dead(world, target_oid) {
                    continue;
                }
                let Some(pv) = world
                    .objects
                    .get_component::<crate::model::components::stats::PlayerVitals>(&target_oid)
                    .copied()
                else {
                    continue;
                };
                let ceiling = crate::game_loop::skills::effects::max_recoverable(
                    world,
                    target_oid,
                    crate::model::stats::Stat::MaxRecoverableCp,
                    pv.max_cp as f64,
                );
                if *power > 0.0 {
                    if pv.cur_cp >= ceiling {
                        continue;
                    }
                } else if pv.cur_cp - *power <= 0.0 {
                    continue;
                }
                let tick_power = *power
                    + super::potion_bonus(
                        world,
                        target_oid,
                        crate::model::stats::Stat::AdditionalPotionCp,
                        item_potion,
                    ) / f64::from(*ticks);
                let cp = pv.cur_cp + dot_tick_damage(tick_power, *ticks, ratio_ms);
                let cp = if *power > 0.0 { cp.min(ceiling) } else { cp.max(1.0) };
                if let Some(v) = world
                    .objects
                    .get_component_mut::<crate::model::components::stats::PlayerVitals>(&target_oid)
                {
                    v.cur_cp = cp;
                }
                helpers::send_to_player(
                    world,
                    target_oid,
                    server_packets::status_update(
                        target_oid,
                        &[(server_packets::status_update_type::CUR_CP, cp as i32)],
                    ),
                );
                crate::game_loop::party::notify_party_vitals(world, target_oid);
            }
            // `Relax.onActionTime` — the MP upkeep above, plus the two extra
            // stop conditions the plain upkeep effects do not have.
            SkillEffect::Relax { power, ticks } if *ticks > 0 => {
                interval = dot_interval_ticks(*ticks, ratio_ms);
                // "the holder stood up" — Java returns `false` outright, which
                // cancels the toggle. Standing is how a player turns Relax off.
                if world.objects.has_component::<crate::model::Player>(&target_oid)
                    && !crate::game_loop::character::sit_stand::is_sitting(world, target_oid)
                {
                    deactivate_toggle |= is_toggle;
                    continue;
                }
                let Some(v) = world.objects.get_component::<Vitals>(&target_oid).copied() else {
                    continue;
                };
                // Java's `(curHp + 1) > maxRecoverableHp`: the point of Relax is
                // to regenerate, so it retires itself once there is nothing left
                // to heal — with its own message, distinct from running dry.
                // The ceiling is the **recoverable** one, so a Relax under
                // Noblesse Harmony retires at 70 % rather than grinding on to a
                // full bar it can never reach.
                let recoverable_hp = crate::game_loop::skills::effects::max_recoverable(
                    world,
                    target_oid,
                    crate::model::stats::Stat::MaxRecoverableHp,
                    v.max_hp as f64,
                );
                if v.cur_hp + 1.0 > recoverable_hp && is_toggle {
                    helpers::send_sm_bare_to_player(world, target_oid, server_packets::sm_ids::THAT_SKILL_HAS_BEEN_DE_ACTIVATED_AS_HP_WAS_FULLY_RECOVERED);
                    deactivate_toggle = true;
                    continue;
                }
                let drain = dot_tick_damage(*power, *ticks, ratio_ms);
                if drain > v.cur_mp && is_toggle {
                    helpers::send_sm_bare_to_player(world, target_oid, server_packets::sm_ids::YOUR_SKILL_WAS_DEACTIVATED_DUE_TO_LACK_OF_MP);
                    deactivate_toggle = true;
                    continue;
                }
                helpers::spend_mp(world, target_oid, drain);
                broadcast_vitals(world, target_oid);
            }
            SkillEffect::ManaDamOverTime { power, ticks }
            | SkillEffect::MpConsumePerLevel { power, ticks }
            // `FakeDeath.onActionTime` is the same `power * getTicksMultiplier()`
            // MP drain, with the same toggle self-deactivate on empty MP.
            | SkillEffect::FakeDeath { power, ticks }
                if *ticks > 0 =>
            {
                interval = dot_interval_ticks(*ticks, ratio_ms);
                let Some(v) = world.objects.get_component::<Vitals>(&target_oid).copied() else { continue };
                let drain = dot_tick_damage(*power, *ticks, ratio_ms);
                if drain > v.cur_mp && is_toggle {
                    // Out of MP: the toggle switches itself off.
                    helpers::send_sm_bare_to_player(world, target_oid, server_packets::sm_ids::YOUR_SKILL_WAS_DEACTIVATED_DUE_TO_LACK_OF_MP);
                    deactivate_toggle = true;
                    continue;
                }
                helpers::spend_mp(world, target_oid, drain);
                broadcast_vitals(world, target_oid);
            }
            _ => {}
        }

        // `DamOverTime` / `DamOverTimePercent.onActionTime`: the second
        // takes its tick as a share of the current HP.
        let (power, ticks, can_kill, percent) = match effect {
            SkillEffect::DamOverTime {
                power,
                ticks,
                can_kill,
            } => (*power, *ticks, *can_kill, false),
            SkillEffect::DamOverTimePercent {
                power,
                ticks,
                can_kill,
            } => (*power, *ticks, *can_kill, true),
            _ => continue,
        };
        if ticks <= 0 {
            continue;
        }
        interval = dot_interval_ticks(ticks, ratio_ms);
        let cur_hp = world
            .objects
            .get_component::<Vitals>(&target_oid)
            .map(|v| v.cur_hp)
            .unwrap_or(0.0);
        let mut damage = if percent {
            dot_tick_damage(cur_hp * power, ticks, ratio_ms)
        } else {
            dot_tick_damage(power, ticks, ratio_ms)
        };
        if damage >= cur_hp - 1.0 {
            // A toggle that would bleed its user out switches off instead.
            if is_toggle {
                helpers::send_sm_bare_to_player(
                    world,
                    target_oid,
                    server_packets::sm_ids::YOUR_SKILL_HAS_BEEN_CANCELLED_DUE_TO_LACK_OF_HP,
                );
                deactivate_toggle = true;
                continue;
            }
            // `!canKill`: a tick may never drop the target below 1 HP.
            if !can_kill {
                if cur_hp <= 1.0 {
                    continue;
                }
                damage = cur_hp - 1.0;
            }
        }
        if damage > 0.0 {
            // Java `effector.doAttack(damage, effected, skill, isDOT=true, …,
            // critical=false, …)`: no crit line; reuses the shared victim-side
            // path (CP soak / NPC hate / AI wake / death).
            apply_skill_damage(
                world,
                caster_oid,
                target_oid,
                SkillHit {
                    damage,
                    physical: skill.magic_type == 0,
                    is_magic: skill.magic_type == 1,
                    is_dot: true,
                    skill_id: skill.id,
                    skill_level: skill.level,
                    skill_sub_level: skill.sub_level,
                    cast_range: skill.cast_range,
                    ..Default::default()
                },
            );
            // A `canKill` tick can kill outright — stop then.
            if helpers::is_dead(world, target_oid) {
                return;
            }
        }
    }
    if deactivate_toggle {
        // Java's `false` return cancels a toggle's effect outright; the tick
        // chain then ends with the buff.
        handle_buff_expire(world, target_oid, skill_id);
        return;
    }
    if interval > 0 {
        world.scheduler.schedule(
            world.tick + interval,
            ScheduledTask::DamOverTimeTick {
                caster: caster_oid,
                target: target_oid,
                skill_id,
                skill_level,
            },
        );
    }
}

/// Arm `GetMomentum`'s own fixed-rate tick (`BuffInfo.scheduleEffects` gives
/// each ticking effect its own task, so it does not ride the skill's DoT
/// interval). A `ticks` of 0 never ticks.
pub(crate) fn schedule_get_momentum(world: &mut World, target_oid: i32, skill: &Skill) {
    let Some(ticks) = skill.effects.iter().find_map(|e| match e {
        SkillEffect::GetMomentum { ticks } if *ticks > 0 => Some(*ticks),
        _ => None,
    }) else {
        return;
    };
    let interval = dot_interval_ticks(ticks, world.cfg.character.effect_tick_ratio_ms);
    world.scheduler.schedule(
        world.tick + interval,
        ScheduledTask::GetMomentumTick {
            target: target_oid,
            skill_id: skill.id,
            skill_level: skill.level,
        },
    );
}

/// `GetMomentum.onActionTime`, then the next tick while the buff lives. Its
/// return value is `skill.isToggle()`, so it never cancels a toggle.
pub(crate) fn handle_get_momentum_tick(
    world: &mut World,
    target_oid: i32,
    skill_id: i32,
    skill_level: i32,
) {
    if !has_buff(world, target_oid, skill_id) {
        return;
    }
    let Some(skill) = skills::skill_by_id(world, skill_id, skill_level) else {
        return;
    };
    super::get_momentum(world, target_oid);
    schedule_get_momentum(world, target_oid, &skill);
}

/// Java `EffectList.stopEffects(Predicate)` — take off every buff the predicate
/// selects, and return how many were removed.
///
/// Eight call sites had open-coded the same three steps: read `Buffs`, collect
/// the matching `skill_id`s into a `Vec`, then loop [`handle_buff_expire`] over
/// it. Only the predicate ever differed, and the `Vec` is not an incidental
/// detail — it is what ends the immutable borrow of `Buffs` before the loop
/// starts mutating the world, so open-coding it invites someone to "simplify"
/// the collect away into a borrow error, or worse, to iterate a list that the
/// expiry is concurrently editing.
///
/// The predicate takes `&World` because several callers decide from the skill
/// table (`removed_on_damage`, `stay_after_death`, `operate_type`) rather than
/// from the buff row alone.
pub(crate) fn expire_buffs_where(
    world: &mut World,
    object_id: i32,
    matches: impl Fn(&World, &ActiveBuff) -> bool,
) -> usize {
    let skill_ids: Vec<i32> = buffs_snapshot(world, object_id, |buff| {
        matches(world, buff).then_some(buff.skill_id)
    });
    let count = skill_ids.len();
    for skill_id in skill_ids {
        handle_buff_expire(world, object_id, skill_id);
    }
    count
}

/// Java `Creature.stopAllEffects()` — drop every *timed* buff, keeping passives.
///
/// The passive filter is the whole point: passives carry grade penalties and
/// clan/residence pumps that Java never clears here, so a caller that forgets
/// it silently strips them.
pub(crate) fn expire_active_buffs(world: &mut World, object_id: i32) -> usize {
    expire_buffs_where(world, object_id, |_, buff| !buff.passive)
}

/// `BuffFinishTask`, fired when a buff's `abnormalTime` elapses
/// (`ScheduledTask::BuffExpire`). A buff already gone (re-cast/replaced) is a
/// no-op, matching the scheduler's dead-id contract.
/// Java `EffectList.remove` — take the buff off and run everything that hangs
/// off its removal, ending with `applyEffectScope(EffectScope.END, …)`.
///
/// The END scope is applied *here* rather than inside the removal body because
/// that body has several early exits (the NPC path returns before the player
/// broadcasts); hanging the end-effects off the wrapper means every removal
/// route fires them exactly once, which is what Java's single call site does.
///
/// This is `stopSkillEffects(SkillFinishType.REMOVED, …)`, the finish type of
/// every removal but the timer's; [`finish_buff`] takes it explicitly.
pub(crate) fn handle_buff_expire(world: &mut World, player_object_id: i32, skill_id: i32) {
    finish_buff(world, player_object_id, skill_id, FinishType::Removed);
}

/// A `BuffExpire` for a skill that sits twice in the list (two casters' copies
/// of a subordinated DoT, `EffectList.addActive`'s subordination rule): only
/// the first elapsed copy comes off, the other keeps its own timer. `false`
/// when the skill is there at most once, which the ordinary path handles.
pub(crate) fn expire_one_of_many(world: &mut World, object_id: i32, skill_id: i32) -> bool {
    let now = world.tick;
    let Some(buffs) = world.objects.get_component::<Buffs>(&object_id) else {
        return false;
    };
    if buffs.0.iter().filter(|b| b.skill_id == skill_id).count() < 2 {
        return false;
    }
    let Some(pos) = buffs
        .0
        .iter()
        .position(|b| b.skill_id == skill_id && b.expires_at_tick <= now)
    else {
        return true; // a stale timer: nothing has elapsed
    };
    crate::game_loop::stats::context::with_stat_ctx(world, object_id, |ctx| {
        ctx.remove_entry(skill_id, pos)
    });
    super::damage::send_effect_icons(world, object_id);
    true
}

/// Java `SkillFinishType` — which message `BuffInfo.finishEffects` sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FinishType {
    /// The timer ran out (`BuffFinishTask`): "$s1 has worn off."
    Normal,
    /// Taken off by anything else: "The effect of $s1 has been removed."
    Removed,
    /// No message: a trigger re-firing its own buff.
    Silent,
}

/// [`handle_buff_expire`] with Java's finish type.
pub(crate) fn finish_buff(
    world: &mut World,
    player_object_id: i32,
    skill_id: i32,
    finish: FinishType,
) {
    // Read before the removal — the buff has to still be there to know whether
    // this call is the one that actually took it off.
    let was_active = has_buff(world, player_object_id, skill_id);
    let finishing = world
        .objects
        .get_component::<Buffs>(&player_object_id)
        .and_then(|b| b.0.iter().find(|b| b.skill_id == skill_id))
        .map(|b| (b.skill_level, b.displayed));
    let end_effects = world
        .data
        .skill_data
        .get(skill_id, 1)
        .map(|s| s.end_effects.clone())
        .unwrap_or_default();

    handle_buff_expire_inner(world, player_object_id, skill_id);
    if let Some((level, displayed)) = finishing
        && !has_buff(world, player_object_id, skill_id)
    {
        send_finish_message(world, player_object_id, skill_id, level, displayed, finish);
    }

    // Anchor (1170) is the learnable carrier: its first stage holds the body
    // rigid and this fires skill 6091 for the paralysis its own description
    // promises. Applied after the removal, so a called skill that re-buffs the
    // same target cannot race it.
    if was_active && !end_effects.is_empty() {
        let called = Skill {
            self_continuous: false,
            effects: end_effects,
            ..skills::skill_by_id(world, skill_id, 1).unwrap_or_default()
        };
        apply_skill_effects(world, player_object_id, player_object_id, &called);
    }
}

/// Java `BuffInfo.finishEffects`' message. Nothing for a skill that hides its
/// messages, nor for a summon whose owner no longer has it. Otherwise, unless
/// the finish is silent or the buff is not displayed to its bearer: a toggle
/// says `S1_HAS_BEEN_ABORTED`, a removal `THE_EFFECT_OF_S1_HAS_BEEN_REMOVED`,
/// and a timeout of anything but a passive `S1_HAS_WORN_OFF`. It goes to the
/// player, or a summon's owner, while online.
pub(super) fn send_finish_message(
    world: &World,
    object_id: i32,
    skill_id: i32,
    level: i32,
    displayed: bool,
    finish: FinishType,
) {
    let Some(skill) = world.data.skill_data.get(skill_id, level) else {
        return;
    };
    if skill.hiding_messages || finish == FinishType::Silent || !displayed {
        return;
    }
    let sm_id = if skill.operate_type == OperateType::Toggle {
        sm_ids::S1_HAS_BEEN_ABORTED
    } else if finish == FinishType::Removed {
        sm_ids::THE_EFFECT_OF_S1_HAS_BEEN_REMOVED
    } else if skill.operate_type != OperateType::Passive {
        sm_ids::S1_HAS_WORN_OFF
    } else {
        return;
    };
    // `effected.asPlayer()`: the player, or the summon's owner. A summon that
    // has already left its owner (`!getOwner().hasSummon()`) has no
    // `owner_of` link here, which is the same skip.
    let player = if world
        .objects
        .has_component::<crate::model::Player>(&object_id)
    {
        object_id
    } else if let Some(owner) = crate::game_loop::servitor::owner_of(world, object_id) {
        owner
    } else {
        return;
    };
    helpers::send_sm_to_player(
        world,
        player,
        sm_id,
        &[SmParam::SkillName {
            id: skill_id,
            level,
        }],
    );
}

fn handle_buff_expire_inner(world: &mut World, player_object_id: i32, skill_id: i32) {
    // Forced/unconditional removal — also used by dispel/cure, which strip a
    // buff before its timer. The natural-timeout path gates on `expires_at_tick`
    // at the scheduler dispatch so a stale `BuffExpire` from a re-cast can't drop
    // the refreshed buff early.
    let still_active = has_buff(world, player_object_id, skill_id);
    if !still_active {
        return;
    }
    // A passive's removal tells the client through the recalculation's stat
    // broadcast and the coalesced icon update, not with a `UserInfo` of its own.
    let was_passive = world
        .objects
        .get_component::<Buffs>(&player_object_id)
        .is_some_and(|b| b.0.iter().any(|b| b.skill_id == skill_id && b.passive));
    // `Grow.onExit` — put the normal collision cylinder back. Runs on every
    // removal path (timeout, dispel, death), which is what Java's `onExit`
    // does too: the swell must not outlive the buff that caused it.
    let expiring_level = buff_level(world, player_object_id, skill_id);
    if world
        .data
        .skill_data
        .get(skill_id, expiring_level)
        .is_some_and(|s| s.effects.iter().any(|e| matches!(e, SkillEffect::Grow)))
    {
        set_collision_grown(world, player_object_id, false);
    }

    // `ResurrectionSpecial.onExit` — the auto-resurrect. The buff does nothing
    // while it is up; what fires it is being *stripped*, which is what death
    // does.
    //
    // Java refuses in an olympiad match (`isInOlympiadMode()`), which matters:
    // an auto-resurrect inside a duel-to-the-death would decide the match. The
    // `instanceId` allow-list is the other half and stays unmodelled — no
    // carrier on this dist declares one, so the list is empty everywhere.
    //
    // Only the revive is refused: the removal itself goes on (this used to
    // `return` here, which left every buff on a match participant unremovable).
    if !crate::game_loop::olympiad::in_match(world, player_object_id)
        && let Some(res) = world.data.skill_data.get(skill_id, 1).and_then(|s| {
            s.effects.iter().find_map(|e| match e {
                SkillEffect::ResurrectionSpecial {
                    power,
                    hp_percent,
                    mp_percent,
                    cp_percent,
                } => Some((*power, *hp_percent, *mp_percent, *cp_percent)),
                _ => None,
            })
        })
    {
        let (power, hp, mp, cp) = res;
        // Java's effector is the caster; these are self-buffs, so the bearer
        // proposes their own revive.
        crate::game_loop::death::revive_request(
            world,
            player_object_id,
            player_object_id,
            power,
            hp,
            mp,
            cp,
            skill_id,
            0, // no affectRange bypass — this is a self-revive, not a mass one
        );
    }
    // `SkillEvasion.onExit` — `removeSkillEvasionTypeValue(magicType, amount)`.
    // Merged onto a per-bucket map rather than a `Stat`, so it needs its own
    // unmerge; without it Ultimate Evasion's 40 % dodge would be permanent.
    if let Some(evasions) = world.data.skill_data.get(skill_id, 1).map(|s| {
        s.effects
            .iter()
            .filter_map(|e| match e {
                SkillEffect::SkillEvasion { magic_type, amount } => Some((*magic_type, *amount)),
                _ => None,
            })
            .collect::<Vec<_>>()
    }) && !evasions.is_empty()
        && let Some(mods) = world
            .objects
            .get_component_mut::<StatModifiers>(&player_object_id)
    {
        for (magic_type, amount) in evasions {
            let entry = mods.skill_evasion.entry(magic_type).or_insert(0.0);
            *entry = (*entry - amount).max(0.0);
        }
    }
    // The bot-report punishments' `onExit`: each undoes what its `onStart`
    // began. Java's handlers stop the punishment / clear the PvP flag; the buff
    // itself is the timer, so this is the only thing that ends them.
    if let Some(effects) = world
        .data
        .skill_data
        .get(skill_id, 1)
        .map(|s| s.effects.clone())
    {
        for effect in &effects {
            match effect {
                SkillEffect::BlockChat => {
                    stop_bot_report_punishment(world, player_object_id, PunishmentType::ChatBan)
                }
                SkillEffect::BlockParty => {
                    stop_bot_report_punishment(world, player_object_id, PunishmentType::PartyBan)
                }
                SkillEffect::BlockAction { blocked_actions } => {
                    if blocked_actions.contains(&bot_report::PARTY_ACTION_BLOCK_ID) {
                        stop_bot_report_punishment(
                            world,
                            player_object_id,
                            PunishmentType::PartyBan,
                        );
                    }
                    if blocked_actions.contains(&bot_report::CHAT_BLOCK_ID) {
                        stop_bot_report_punishment(
                            world,
                            player_object_id,
                            PunishmentType::ChatBan,
                        );
                    }
                }
                // `Flag.onExit` → `updatePvPFlag(0)`.
                SkillEffect::PvpFlag => {
                    crate::game_loop::combat::pvp::update_pvp_flag(world, player_object_id, 0);
                }
                _ => {}
            }
        }
    }
    // `TargetMe.onExit` — `setLockedTarget(null)`. The lock is what stops the
    // victim clicking a different NPC ("Failed to change enmity"), so it must
    // go the moment the taunt does (G34 S4).
    if world
        .data
        .skill_data
        .get(skill_id, 1)
        .is_some_and(|s| s.effects.iter().any(|e| matches!(e, SkillEffect::TargetMe)))
    {
        world
            .objects
            .remove_component::<crate::model::components::combat::LockedTarget>(&player_object_id);
    }
    // `ReplaceSkillBySkill.onExit` — swap the original back.
    for effect in crate::game_loop::skills::replace::effects_of(world, skill_id, expiring_level) {
        crate::game_loop::skills::replace::exit(world, player_object_id, &effect);
    }
    // `TriggerSkillByStat.onExit` — remove what it fired.
    if let Some(carrier) = crate::game_loop::skills::skill_by_id(world, skill_id, expiring_level) {
        super::stop_stat_trigger(world, player_object_id, &carrier);
        // `DisableSkill.onExit` — lift its locks.
        for effect in &carrier.effects {
            if let SkillEffect::DisableSkill { skill_ids } = effect {
                crate::game_loop::skills::cast::enable_known_skills(
                    world,
                    player_object_id,
                    skill_ids,
                );
            }
        }
    }
    // `TransferDamageToPlayer.onExit` — `setTransferDamageTo(null)`, whoever
    // set it.
    if world.data.skill_data.get(skill_id, 1).is_some_and(|s| {
        s.effects
            .iter()
            .any(|e| matches!(e, SkillEffect::TransferDamageToPlayer))
    }) {
        world
            .objects
            .remove_component::<crate::model::components::combat::TransferDamageTo>(
                &player_object_id,
            );
    }
    // `DefenceTrait.onExit` — unmerge before the buff row goes, while the skill
    // is still resolvable. Covers the NPC branch below as well as the player
    // one, and every removal route (timeout, dispel, death) funnels here.
    if let Some(effects) = world
        .data
        .skill_data
        .get(skill_id, buff_level(world, player_object_id, skill_id))
        .map(|s| s.effects.clone())
    {
        for effect in &effects {
            match effect {
                SkillEffect::DefenceTrait { traits } => {
                    remove_defence_traits(world, player_object_id, traits)
                }
                SkillEffect::AttackTrait { traits } => {
                    remove_attack_traits(world, player_object_id, traits)
                }
                SkillEffect::Disarmor { slot } => {
                    crate::game_loop::items::disarmor_exit(world, player_object_id, *slot)
                }
                _ => {}
            }
        }
    }
    // `MagicMpCost.onExit` / `Reuse.onExit`.
    if let Some(skill) = skills::skill_by_id(
        world,
        skill_id,
        buff_level(world, player_object_id, skill_id),
    ) {
        remove_skill_rates(world, player_object_id, &skill);
    }
    // Did the buff about to go carry a visual? If not, the set can't change and
    // no `ExUserInfoAbnormalVisualEffect` is due (Java's same rule).
    let had_visuals = world
        .objects
        .get_component::<Buffs>(&player_object_id)
        .is_some_and(|b| {
            b.0.iter()
                .any(|x| x.skill_id == skill_id && !x.abnormal_visuals.is_empty())
        });
    fn is_effect(world: &World, object_id: i32, skill_id: i32, effect: u32) -> bool {
        world
            .objects
            .get_component::<Buffs>(&object_id)
            .is_some_and(|b| {
                b.0.iter()
                    .any(|x| x.skill_id == skill_id && x.effect_flags & effect != 0)
            })
    }
    // NPC: drop the buff and recompute from the template (no icons/broadcast).
    if crate::game_loop::combat::is_npc_oid(player_object_id) {
        // `Fear.onExit`: `if (!effected.isPlayer()) notifyEvent(EVT_THINK)` —
        // a mob left mid-flight is still on `MOVE_TO`, whose think arm does
        // nothing, so without this it would keep walking out its last leg
        // before ever re-engaging. Reading the flag *before* the buff is
        // dropped is what makes this specific to fear rather than to any
        // expiring NPC buff.
        // `Compelling.onExit` makes the same `notifyActionThink` call.
        let was_afraid = is_effect(
            world,
            player_object_id,
            skill_id,
            crate::model::skill::effect_flag::FEAR,
        ) || world
            .data
            .skill_data
            .get(skill_id, buff_level(world, player_object_id, skill_id))
            .is_some_and(|s| {
                s.effects
                    .iter()
                    .any(|e| matches!(e, SkillEffect::Compelling))
            });
        let before = crate::game_loop::abnormal::visual_effects(world, player_object_id);
        if let Some(b) = world.objects.get_component_mut::<Buffs>(&player_object_id) {
            b.0.retain(|x| x.skill_id != skill_id);
        }
        if was_afraid
            && let Some(ai) = world
                .objects
                .get_component_mut::<crate::model::npc::NpcAi>(&player_object_id)
            && ai.intention == crate::model::npc::NpcIntention::MoveTo
        {
            ai.intention = crate::model::npc::NpcIntention::Active;
        }
        recompute_npc_buffed_stats(world, player_object_id);
        crate::game_loop::npc::on_effect_list_update(world, player_object_id, &before);
        broadcast_target_buffs(world, player_object_id);
        // The expiry has to reach the client too, or the summon keeps showing
        // the buffed speed after the buff is gone.
        refresh_summon_info(world, player_object_id);
        return;
    }
    // `Transformation` buffs carry no stat modifier — `remove_buff` below is a
    // no-op for them — so the revert lives here: drop the display id/collision/
    // granted skills before the generic removal, and defer the extra self
    // packets (AVE + SkillList) to piggyback on the `broadcast_user_info` call
    // a few lines down rather than sending a second `UserInfo`.
    let skill_level = maybe_buff_level(world, player_object_id, skill_id);
    let is_transform = skill_level.is_some_and(|lvl| {
        world.data.skill_data.get(skill_id, lvl).is_some_and(|s| {
            s.effects
                .iter()
                .any(|e| matches!(e, SkillEffect::Transform { .. }))
        })
    });
    if is_transform {
        crate::game_loop::admin::transforms::remove_transform_state(world, player_object_id);
    }
    let hides = skill_level.is_some_and(|lvl| {
        world
            .data
            .skill_data
            .get(skill_id, lvl)
            .is_some_and(|s| s.effects.iter().any(|e| matches!(e, SkillEffect::Hide)))
    });
    let unsummons_guardians = skill_level.is_some_and(|lvl| {
        world.data.skill_data.get(skill_id, lvl).is_some_and(|s| {
            s.effects
                .iter()
                .any(|e| matches!(e, SkillEffect::UnsummonGuardiansOnExit))
        })
    });
    let disarms = skill_level.is_some_and(|lvl| {
        world
            .data
            .skill_data
            .get(skill_id, lvl)
            .is_some_and(|s| s.effects.iter().any(|e| matches!(e, SkillEffect::Disarm)))
    });
    let shares_passives = skill_level.is_some_and(|lvl| {
        world.data.skill_data.get(skill_id, lvl).is_some_and(|s| {
            s.effects
                .iter()
                .any(|e| matches!(e, SkillEffect::ServitorShareSkills))
        })
    });
    let shares_with_servitors = skill_level.is_some_and(|lvl| {
        world.data.skill_data.get(skill_id, lvl).is_some_and(|s| {
            s.effects
                .iter()
                .any(|e| matches!(e, SkillEffect::ServitorShare { .. }))
        })
    });
    // `FakeDeath.onExit` — stand back up. Read the flag off the *expiring buff*
    // (not the skill template) so this fires only for fake death, and keeps
    // working for a buff whose skill row is no longer loadable — the same
    // source `Fear`'s own `onExit` and `break_fake_death_on_damage` use.
    let was_fake_dead = is_effect(
        world,
        player_object_id,
        skill_id,
        crate::model::skill::effect_flag::FAKE_DEATH,
    );
    if was_fake_dead {
        stop_fake_death(world, player_object_id);
    }
    crate::game_loop::stats::context::with_stat_ctx(world, player_object_id, |ctx| {
        ctx.remove(skill_id)
    });
    // Reverting a MaxHp/MaxMp/MaxCp buff shrinks the bar (and clamps current).
    recompute_max_vitals(world, player_object_id);
    // `Hide.onExit`, once the buff and its STEALTH visual are gone.
    if hides {
        super::control::hide_exit(world, player_object_id);
    }
    // `ServitorShare.onExit`: the servitors give the share back.
    if shares_with_servitors {
        crate::game_loop::servitor::recompute_servitors(world, player_object_id);
    }
    if disarms {
        crate::game_loop::items::disarm_exit(world, player_object_id);
    }
    if shares_passives {
        crate::game_loop::servitor::unshare_passives(world, player_object_id);
    }
    if unsummons_guardians {
        crate::game_loop::skills::guardian::unsummon_guardians(world, player_object_id);
    }
    // Removing the buff reverted its stat contribution: the 50 ms recalculation
    // sends the partial `UserInfo` of what moved (and `CharInfo` to the others).
    // `Transform.onUntransform` ends in a full `broadcastUserInfo()`.
    if !was_passive {
        if is_transform {
            crate::game_loop::character::player_info::broadcast_user_info(world, player_object_id);
        } else {
            crate::game_loop::stats::stat_pump::request(world, player_object_id);
        }
    }
    if is_transform {
        crate::game_loop::admin::transforms::refresh_transform_visuals(world, player_object_id);
    }
    if had_visuals {
        refresh_abnormal_visuals(world, player_object_id);
    }
    // `EffectList.remove` ends in `updateEffectIcons(false)`: 300 ms out, folded.
    super::damage::schedule_effect_icons(world, player_object_id);
}
