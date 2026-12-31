use super::SkillHit;
use super::apply_skill_damage;
use super::apply_skill_effects;
use super::broadcast_vitals;
use super::buffs_snapshot;
use super::dot_interval_ticks;
use super::dot_tick_damage;
use super::fear_action;
use super::recompute_max_vitals;
use super::refresh_abnormal_visuals;
use super::remove_attack_traits;
use super::remove_defence_traits;
use super::remove_skill_rates;
use super::set_collision_grown;
use super::stop_bot_report_punishment;
use super::stop_fake_death;
use crate::game_loop::moderation::bot_report;
use crate::game_loop::skills::abnormal::buff_from;
use crate::game_loop::skills::has_effect;
use crate::game_loop::{helpers, skills};
use commons::number::ToNumber;

use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::components::skills::Buffs;
use data::model::components::stats::StatModifiers;
use data::model::components::stats::Vitals;
use data::model::punishment::PunishmentType;
use data::model::skill::Skill;
use data::model::skill::active_buff::ActiveBuff;
use data::model::skill::effects::SkillEffect;
use network::server_packets;

pub(crate) fn handle_dam_over_time_tick(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill_id: i32,
    skill_level: i32,
    chain: u64,
) {
    // The chain names its caster's buff: another caster's copy of the same
    // poison ticks on a chain of its own.
    let Some(effector) = super::damage::tick_chain_owner(world, target_oid, skill_id, chain) else {
        return;
    };
    if helpers::is_dead(world, target_oid) {
        return;
    }
    let Some(skill) = skills::skill_by_id(world, skill_id, skill_level) else {
        return;
    };
    // A buff hidden by an herb or an irreplaceable buff does nothing on its
    // ticks, but the ticking goes on.
    let in_use = buff_from(world, target_oid, skill_id, effector).is_none_or(|b| b.in_use);
    if !in_use {
        super::schedule_dam_over_time(world, caster_oid, target_oid, &skill, chain);
        return;
    }

    let ratio_ms = world.cfg.character.effect_tick_ratio_ms;
    let mut interval = 0;
    let mut deactivate_toggle = false;
    let is_toggle = skill.operate_type == data::model::skill::target::OperateType::Toggle;

    let item_potion =
        buff_from(world, target_oid, skill_id, effector).is_some_and(|b| b.item_potion);
    for effect in &skill.effects {
        match effect {
            SkillEffect::HealOverTime { power, ticks } if *ticks > 0 => {
                interval = dot_interval_ticks(*ticks, ratio_ms);
                deactivate_toggle |= heal_over_time_tick(
                    world,
                    target_oid,
                    *power,
                    *ticks,
                    ratio_ms,
                    item_potion,
                    is_toggle,
                );
            }
            // No effector is passed, so each repeat keeps the victim running
            // the way it already faces.
            SkillEffect::Fear { ticks } if *ticks > 0 => {
                interval = dot_interval_ticks(*ticks, ratio_ms);
                fear_action(world, None, target_oid);
            }
            SkillEffect::ChameleonRest { power, ticks } if *ticks > 0 => {
                interval = dot_interval_ticks(*ticks, ratio_ms);
                deactivate_toggle |=
                    chameleon_rest_tick(world, target_oid, *power, *ticks, ratio_ms, is_toggle);
            }
            SkillEffect::CallSkillOnActionTime {
                skill_id,
                skill_level,
                skill_sub_level,
                ticks,
            } if *ticks > 0 => {
                interval = dot_interval_ticks(*ticks, ratio_ms);
                if helpers::is_dead(world, caster_oid) {
                    deactivate_toggle |= is_toggle;
                    continue;
                }
                super::triggers::call_skill::call_skill_on_action_time(
                    world,
                    caster_oid,
                    *skill_id,
                    *skill_level,
                    *skill_sub_level,
                );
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
                let keep = super::triggers::call_skill::synergy_tick(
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
            SkillEffect::SkillTurningOverTime {
                chance,
                static_chance,
                ticks,
            } if *ticks > 0 => {
                interval = dot_interval_ticks(*ticks, ratio_ms);
                super::control::skill_turning(
                    world,
                    caster_oid,
                    target_oid,
                    &skill,
                    *chance,
                    *static_chance,
                );
                deactivate_toggle |= is_toggle;
            }
            SkillEffect::RecoverVitalityInPeaceZone { amount, ticks } if *ticks > 0 => {
                interval = dot_interval_ticks(*ticks, ratio_ms);
                recover_vitality_tick(world, target_oid, *amount);
            }
            SkillEffect::ManaHealOverTime { power, ticks } if *ticks > 0 => {
                interval = dot_interval_ticks(*ticks, ratio_ms);
                mana_heal_over_time_tick(world, target_oid, *power, *ticks, ratio_ms, item_potion);
            }
            SkillEffect::Relax { power, ticks } if *ticks > 0 => {
                interval = dot_interval_ticks(*ticks, ratio_ms);
                deactivate_toggle |=
                    relax_tick(world, target_oid, *power, *ticks, ratio_ms, is_toggle);
            }
            // `MpConsumePerLevel` is computed like `ManaDamOverTime`, which is
            // right only for skills without an `abnormalTime`.
            SkillEffect::ManaDamOverTime { power, ticks }
            | SkillEffect::MpConsumePerLevel { power, ticks }
            | SkillEffect::FakeDeath { power, ticks }
                if *ticks > 0 =>
            {
                interval = dot_interval_ticks(*ticks, ratio_ms);
                let Some(v) = world.objects.get_component::<Vitals>(&target_oid).copied() else {
                    continue;
                };
                let drain = dot_tick_damage(*power, *ticks, ratio_ms);
                if drain > v.cur_mp && is_toggle {
                    helpers::send_sm_bare_to_player(
                        world,
                        target_oid,
                        server_packets::sm_ids::YOUR_SKILL_WAS_DEACTIVATED_DUE_TO_LACK_OF_MP,
                    );
                    deactivate_toggle = true;
                    continue;
                }
                helpers::spend_mp(world, target_oid, drain);
                broadcast_vitals(world, target_oid);
            }
            _ => {}
        }

        let (power, ticks, can_kill, kind) = match effect {
            SkillEffect::DamOverTime {
                power,
                ticks,
                can_kill,
            } => (*power, *ticks, *can_kill, Tick::Flat),
            SkillEffect::DamOverTimePercent {
                power,
                ticks,
                can_kill,
            } => (*power, *ticks, *can_kill, Tick::Percent),
            SkillEffect::MagicalDamageOverTime {
                power,
                ticks,
                can_kill,
            } => (*power, *ticks, *can_kill, Tick::Magic),
            _ => continue,
        };
        if ticks <= 0 {
            continue;
        }
        interval = dot_interval_ticks(ticks, ratio_ms);
        match dot_tick(
            world, caster_oid, target_oid, &skill, power, ticks, can_kill, kind, ratio_ms,
            is_toggle,
        ) {
            DotTickEnd::Next => {}
            DotTickEnd::DeactivateToggle => deactivate_toggle = true,
            DotTickEnd::TargetDied => return,
        }
    }
    if deactivate_toggle {
        handle_buff_finish_of(
            world,
            target_oid,
            skill_id,
            Some(effector),
            FinishType::Removed,
        );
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
                chain,
            },
        );
    }
}

fn vitals_and_heal_cap(world: &World, target_oid: i32) -> Option<(Vitals, f64)> {
    let vitals = *world.comp_opt::<Vitals>(target_oid)?;
    let cap = super::max_recoverable_hp(world, target_oid, vitals.max_hp);
    Some((vitals, cap))
}

fn heal_over_time_tick(
    world: &mut World,
    target_oid: i32,
    power: f64,
    ticks: i32,
    ratio_ms: i64,
    item_potion: bool,
    is_toggle: bool,
) -> bool {
    let Some((v, max_hp)) = vitals_and_heal_cap(world, target_oid) else {
        return false;
    };
    if power > 0.0 {
        if v.cur_hp >= max_hp {
            return is_toggle;
        }
    } else if v.cur_hp - power <= 0.0 {
        return is_toggle;
    }
    let tick_power = power
        + super::potion_bonus(
            world,
            target_oid,
            data::model::stats::Stat::AdditionalPotionHp,
            item_potion,
        ) / f64::from(ticks);
    let mut hp = v.cur_hp + dot_tick_damage(tick_power, ticks, ratio_ms);
    hp = if power > 0.0 {
        hp.min(max_hp)
    } else {
        hp.max(1.0)
    };
    if let Some(vit) = world.objects.get_component_mut::<Vitals>(&target_oid) {
        vit.cur_hp = hp;
    }
    broadcast_vitals(world, target_oid);
    false
}

fn stood_up(world: &World, target_oid: i32) -> bool {
    world.has::<data::model::Player>(target_oid)
        && !crate::game_loop::character::sit_stand::is_sitting(world, target_oid)
}

/// Unlike Relax there is no full-HP stop: this rest is to hide, not to heal.
fn chameleon_rest_tick(
    world: &mut World,
    target_oid: i32,
    power: f64,
    ticks: i32,
    ratio_ms: i64,
    is_toggle: bool,
) -> bool {
    if stood_up(world, target_oid) {
        return is_toggle;
    }
    let Some(v) = world.objects.get_component::<Vitals>(&target_oid).copied() else {
        return false;
    };
    let drain = dot_tick_damage(power, ticks, ratio_ms);
    if drain > v.cur_mp {
        helpers::send_sm_bare_to_player(
            world,
            target_oid,
            server_packets::sm_ids::YOUR_SKILL_WAS_DEACTIVATED_DUE_TO_LACK_OF_MP,
        );
        return is_toggle;
    }
    helpers::spend_mp(world, target_oid, drain);
    broadcast_vitals(world, target_oid);
    false
}

fn recover_vitality_tick(world: &mut World, target_oid: i32, amount: f64) {
    if world
        .objects
        .has_component::<data::model::Player>(&target_oid)
        && !helpers::is_dead(world, target_oid)
        && crate::game_loop::space::zones::in_peace_zone(world, target_oid)
    {
        gain_vitality(world, target_oid, amount);
    }
}

fn gain_vitality(world: &mut World, player_oid: i32, amount: f64) {
    use crate::game_loop::character::vitality;
    let points = (f64::from(vitality::vitality_points(world, player_oid)) + amount)
        .min(f64::from(data::model::MAX_VITALITY_POINTS));
    vitality::set_vitality_points(world, player_oid, points.to_i32(), true);
}

fn mana_heal_over_time_tick(
    world: &mut World,
    target_oid: i32,
    power: f64,
    ticks: i32,
    ratio_ms: i64,
    item_potion: bool,
) {
    let Some(v) = world.objects.get_component::<Vitals>(&target_oid).copied() else {
        return;
    };
    if v.dead {
        return;
    }
    let ceiling = crate::game_loop::helpers::stat_value(
        world,
        target_oid,
        data::model::stats::Stat::MaxRecoverableMp,
        f64::from(v.max_mp),
    );
    if power > 0.0 {
        if v.cur_mp >= ceiling {
            return;
        }
    } else if v.cur_mp - power <= 0.0 {
        return;
    }
    let tick_power = power
        + super::potion_bonus(
            world,
            target_oid,
            data::model::stats::Stat::AdditionalPotionMp,
            item_potion,
        ) / f64::from(ticks);
    let delta = dot_tick_damage(tick_power, ticks, ratio_ms);
    let restored = if power > 0.0 {
        (v.cur_mp + delta).min(ceiling)
    } else {
        (v.cur_mp + delta).max(1.0)
    };
    if let Some(vit) = world.objects.get_component_mut::<Vitals>(&target_oid) {
        vit.cur_mp = restored;
    }
    broadcast_vitals(world, target_oid);
}

fn relax_tick(
    world: &mut World,
    target_oid: i32,
    power: f64,
    ticks: i32,
    ratio_ms: i64,
    is_toggle: bool,
) -> bool {
    if stood_up(world, target_oid) {
        return is_toggle;
    }
    let Some((v, recoverable_hp)) = vitals_and_heal_cap(world, target_oid) else {
        return false;
    };
    if v.cur_hp + 1.0 > recoverable_hp && is_toggle {
        helpers::send_sm_bare_to_player(
            world,
            target_oid,
            server_packets::sm_ids::THAT_SKILL_HAS_BEEN_DE_ACTIVATED_AS_HP_WAS_FULLY_RECOVERED,
        );
        return true;
    }
    let drain = dot_tick_damage(power, ticks, ratio_ms);
    if drain > v.cur_mp && is_toggle {
        helpers::send_sm_bare_to_player(
            world,
            target_oid,
            server_packets::sm_ids::YOUR_SKILL_WAS_DEACTIVATED_DUE_TO_LACK_OF_MP,
        );
        return true;
    }
    helpers::spend_mp(world, target_oid, drain);
    broadcast_vitals(world, target_oid);
    false
}

#[derive(Clone, Copy)]
enum Tick {
    Flat,
    Percent,
    Magic,
}

enum DotTickEnd {
    Next,
    DeactivateToggle,
    TargetDied,
}

fn dot_tick(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    power: f64,
    ticks: i32,
    can_kill: bool,
    kind: Tick,
    ratio_ms: i64,
    is_toggle: bool,
) -> DotTickEnd {
    let cur_hp = world
        .objects
        .get_component::<Vitals>(&target_oid)
        .map_or(0.0, |v| v.cur_hp);
    let mut damage = match kind {
        Tick::Flat => dot_tick_damage(power, ticks, ratio_ms),
        Tick::Percent => dot_tick_damage(cur_hp * power, ticks, ratio_ms),
        Tick::Magic => {
            let hit = crate::game_loop::skills::instant::magic::magical_dot_damage(
                world, caster_oid, target_oid, skill, power,
            );
            dot_tick_damage(hit, ticks, ratio_ms)
        }
    };
    if damage >= cur_hp - 1.0 {
        if is_toggle {
            helpers::send_sm_bare_to_player(
                world,
                target_oid,
                server_packets::sm_ids::YOUR_SKILL_HAS_BEEN_CANCELED_DUE_TO_LACK_OF_HP,
            );
            return DotTickEnd::DeactivateToggle;
        }
        if !can_kill {
            if cur_hp <= 1.0 {
                return DotTickEnd::Next;
            }
            damage = cur_hp - 1.0;
        }
    }
    if damage > 0.0 {
        apply_skill_damage(
            world,
            caster_oid,
            target_oid,
            SkillHit {
                damage,
                is_magic: skill.magic_type == 1,
                is_dot: true,
                skill_id: skill.id,
                cast_range: skill.cast_range,
                ..Default::default()
            },
        );
        if helpers::is_dead(world, target_oid) {
            return DotTickEnd::TargetDied;
        }
    }
    DotTickEnd::Next
}

pub(crate) fn schedule_get_momentum(world: &mut World, target_oid: i32, skill: &Skill, chain: u64) {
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
            chain,
        },
    );
}

pub(crate) fn handle_get_momentum_tick(
    world: &mut World,
    target_oid: i32,
    skill_id: i32,
    skill_level: i32,
    chain: u64,
) {
    if !super::damage::tick_chain_live(world, target_oid, skill_id, chain) {
        return;
    }
    let Some(skill) = skills::skill_by_id(world, skill_id, skill_level) else {
        return;
    };
    super::get_momentum(world, target_oid);
    schedule_get_momentum(world, target_oid, &skill, chain);
}

pub(crate) fn expire_buffs_where(
    world: &mut World,
    object_id: i32,
    matches: impl Fn(&World, &ActiveBuff) -> bool,
) -> usize {
    // Removed by key, so the copy the predicate chose goes and not another
    // caster's copy of the same skill.
    let keys: Vec<(i32, i32)> = buffs_snapshot(world, object_id, |buff| {
        matches(world, buff).then_some((buff.skill_id, buff.effector_oid))
    });
    let count = keys.len();
    for (skill_id, effector) in keys {
        handle_buff_finish_of(
            world,
            object_id,
            skill_id,
            Some(effector),
            FinishType::Removed,
        );
    }
    count
}

/// Passives are kept: they carry grade penalties and clan and residence
/// bonuses.
pub(crate) fn expire_active_buffs(world: &mut World, object_id: i32) -> usize {
    super::suppress::forget(world, object_id, |_| true);
    expire_buffs_where(world, object_id, |_, buff| !buff.passive)
}

/// While the creature holds one of the `sparing` effect flags, only the effects
/// carrying it stop; otherwise every timed effect stops except those lasting
/// through death.
pub(crate) fn stop_effects_on_death(world: &mut World, object_id: i32, sparing: u64) {
    let spared = crate::game_loop::skills::abnormal::flags_of(world, object_id) & sparing != 0;
    if !spared {
        super::suppress::forget(world, object_id, |_| true);
    }
    expire_buffs_where(world, object_id, |world, buff| {
        !buff.passive
            && if spared {
                buff.effect_flags & sparing != 0
            } else {
                !world
                    .data
                    .skill_data
                    .get(buff.skill_id, buff.skill_level)
                    .is_some_and(|s| s.stay_after_death)
            }
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FinishType {
    Normal,
    Removed,
    Silent,
    /// Reads as removed, but the skill's END scope waits for the real end.
    Suppressed,
}

/// (skill id, level, in use, displayed for the bearer, enchant sub-level,
/// effector). Skill id and effector are the buff's key; passives are left out.
pub(crate) type BuffMessageRow = (i32, i32, bool, bool, i32, i32);

pub(crate) fn buff_message_rows(world: &World, object_id: i32) -> Vec<BuffMessageRow> {
    buffs_snapshot(world, object_id, |b| {
        (!b.passive).then_some((
            b.skill_id,
            b.skill_level,
            b.in_use,
            b.displayed,
            b.sub_level,
            b.effector_oid,
        ))
    })
}

fn notify_buff_finished(
    world: &World,
    object_id: i32,
    (skill_id, skill_level, _, displayed, sub_level, _): BuffMessageRow,
    finish: FinishType,
) {
    use data::model::skill::target::OperateType;
    use network::server_packets::sm_ids;
    if finish == FinishType::Silent || !displayed {
        return;
    }
    let Some(skill) =
        crate::game_loop::skills::skill_variant(world, skill_id, skill_level, sub_level)
    else {
        return;
    };
    if skill.hiding_messages {
        return;
    }
    let sm = if skill.operate_type == OperateType::Toggle {
        sm_ids::S1_HAS_BEEN_ABORTED
    } else if matches!(finish, FinishType::Removed | FinishType::Suppressed) {
        sm_ids::THE_EFFECT_OF_S1_HAS_BEEN_REMOVED
    } else {
        sm_ids::S1_HAS_WORN_OFF
    };
    helpers::send_sm_to_player(world, object_id, sm, &[skill.name_param()]);
}

pub(crate) fn notify_buff_in_use(
    world: &World,
    object_id: i32,
    (skill_id, skill_level, _, displayed, sub_level, effector): BuffMessageRow,
    in_use: bool,
) {
    use data::model::skill::target::OperateType;
    use network::server_packets::sm_ids;
    let Some(skill) =
        crate::game_loop::skills::skill_variant(world, skill_id, skill_level, sub_level)
    else {
        return;
    };
    if skill.hiding_messages {
        return;
    }
    let sm = if in_use {
        let hidden =
            buff_from(world, object_id, skill_id, effector).is_some_and(|b| b.hide_start_message);
        if skill.is_aura() || !displayed || hidden {
            return;
        }
        sm_ids::S1_S_EFFECT_CAN_BE_FELT
    } else if skill.operate_type == OperateType::Toggle {
        sm_ids::S1_HAS_BEEN_ABORTED
    } else {
        sm_ids::THE_EFFECT_OF_S1_HAS_BEEN_REMOVED
    };
    helpers::send_sm_to_player(world, object_id, sm, &[skill.name_param()]);
}

/// `before` holds the rows read before the change; rows match by skill id and
/// effector. A `landed` buff is announced unless it landed hidden or `announce`
/// is off (restored at login).
pub(crate) fn notify_buff_list_change(
    world: &World,
    object_id: i32,
    before: &[BuffMessageRow],
    landed: Option<(i32, i32, bool)>,
) {
    let after = buff_message_rows(world, object_id);
    let now = |row: &BuffMessageRow| after.iter().find(|r| r.0 == row.0 && r.5 == row.5).copied();
    let landed_key = landed.map(|(id, effector, _)| (id, effector));
    for &row in before {
        match now(&row) {
            Some(_) if landed_key == Some((row.0, row.5)) => {
                notify_buff_finished(world, object_id, row, FinishType::Removed);
            }
            None => notify_buff_finished(world, object_id, row, FinishType::Removed),
            Some(r) if row.2 && !r.2 => notify_buff_in_use(world, object_id, r, false),
            _ => {}
        }
    }
    if let Some((id, effector, true)) = landed
        && let Some(r) = after.iter().find(|r| r.0 == id && r.5 == effector).copied()
        && r.2
    {
        notify_buff_in_use(world, object_id, r, true);
    }
    for &row in before {
        if !row.2
            && landed_key != Some((row.0, row.5))
            && let Some(r) = now(&row)
            && r.2
        {
            notify_buff_in_use(world, object_id, r, true);
        }
    }
}

pub(crate) fn handle_buff_expire(world: &mut World, player_object_id: i32, skill_id: i32) {
    handle_buff_finish(world, player_object_id, skill_id, FinishType::Removed);
}

/// A buff already gone is a no-op. The END scope is applied here, outside the
/// removal body and its early returns, so every removal route fires it once.
pub(crate) fn handle_buff_finish(
    world: &mut World,
    player_object_id: i32,
    skill_id: i32,
    finish: FinishType,
) {
    handle_buff_finish_of(world, player_object_id, skill_id, None, finish);
}

/// `effector` `None` takes the first copy of the skill.
pub(crate) fn handle_buff_finish_of(
    world: &mut World,
    player_object_id: i32,
    skill_id: i32,
    effector: Option<i32>,
    finish: FinishType,
) {
    if finish == FinishType::Removed {
        super::suppress::forget(world, player_object_id, |b| b.skill_id == skill_id);
    }
    let Some((effector, skill_level, sub_level)) = world
        .objects
        .get_component::<Buffs>(&player_object_id)
        .and_then(|b| {
            b.0.iter()
                .find(|b| b.skill_id == skill_id && effector.is_none_or(|e| e == b.effector_oid))
        })
        .map(|b| (b.effector_oid, b.skill_level, b.sub_level))
    else {
        return;
    };
    let ending = crate::game_loop::skills::skill_variant(world, skill_id, skill_level, sub_level)
        .filter(|s| !s.end_effects.is_empty())
        .cloned();
    let (finishing, others): (Vec<BuffMessageRow>, Vec<BuffMessageRow>) =
        buff_message_rows(world, player_object_id)
            .into_iter()
            .partition(|r| r.0 == skill_id && r.5 == effector);

    // The bonus is paid only when the buff ran its course, not when it was
    // dispelled or its bearer killed.
    let expiry_vitality: f64 = if finish == FinishType::Normal {
        buff_from(world, player_object_id, skill_id, effector)
            .and_then(|b| world.data.skill_data.get(skill_id, b.skill_level))
            .map_or(0.0, |s| {
                s.effects
                    .iter()
                    .filter_map(|e| match e {
                        SkillEffect::RecoverVitalityInPeaceZone { amount, .. } => {
                            Some(amount * 100.0)
                        }
                        _ => None,
                    })
                    .sum()
            })
    } else {
        0.0
    };
    handle_buff_expire_inner(world, player_object_id, skill_id, effector);
    if expiry_vitality != 0.0
        && world
            .objects
            .has_component::<data::model::Player>(&player_object_id)
    {
        gain_vitality(world, player_object_id, expiry_vitality);
    }
    {
        crate::game_loop::skills::limits::on_removed(world, player_object_id, skill_id);
        if let Some(&row) = finishing.first() {
            notify_buff_finished(world, player_object_id, row, finish);
        }
        notify_buff_list_change(world, player_object_id, &others, None);
        crate::game_loop::stats::passive_skills::refresh_world_gated_passives(
            world,
            player_object_id,
        );
    }

    // Applied after the removal, so a called skill that re-buffs the same
    // target cannot race it.
    if let Some(ending) = ending.filter(|_| finish != FinishType::Suppressed) {
        let called = Skill {
            self_continuous: false,
            effects: ending.end_effects.clone(),
            ..ending
        };
        apply_skill_effects(world, player_object_id, player_object_id, &called);
    }
}

fn handle_buff_expire_inner(
    world: &mut World,
    player_object_id: i32,
    skill_id: i32,
    effector: i32,
) {
    // Removes unconditionally; a stale `BuffExpire` from a re-cast is filtered
    // by `expires_at_tick` where the scheduler dispatches it.
    let Some(expiring) = buff_from(world, player_object_id, skill_id, effector) else {
        return;
    };
    let (expiring_level, expiring_flags) = (expiring.skill_level, expiring.effect_flags);
    let had_visuals = !expiring.abnormal_visuals.is_empty();
    if has_effect(world, skill_id, expiring_level, |e| {
        matches!(e, SkillEffect::Grow)
    }) {
        set_collision_grown(world, player_object_id, false);
    }
    if has_effect(world, skill_id, expiring_level, |e| {
        matches!(e, SkillEffect::Distrust)
    }) {
        super::control::distrust_exit(world, player_object_id);
    }
    if has_effect(world, skill_id, expiring_level, |e| {
        matches!(e, SkillEffect::AirBind)
    }) {
        world
            .objects
            .remove_component::<data::model::components::combat::AirBound>(&player_object_id);
    }
    if has_effect(world, skill_id, expiring_level, |e| {
        matches!(e, SkillEffect::AbnormalShield { .. })
    }) {
        world
            .objects
            .remove_component::<data::model::components::combat::AbnormalShieldBlocks>(
                &player_object_id,
            );
    }
    if has_effect(world, skill_id, expiring_level, |e| {
        matches!(e, SkillEffect::Betray)
    }) && crate::game_loop::servitor::owner_of(world, player_object_id).is_some()
    {
        crate::game_loop::servitor::summon_idle(world, player_object_id);
    }
    if has_effect(world, skill_id, expiring_level, |e| {
        matches!(e, SkillEffect::BlockActions { .. })
    }) {
        super::control::block_actions_summon_exit(world, player_object_id, effector);
    }

    resurrection_special_exit(world, player_object_id, skill_id, effector);
    if let Some(evasions) = world
        .data
        .skill_data
        .get(skill_id, expiring_level)
        .map(|s| {
            s.effects
                .iter()
                .filter_map(|e| match e {
                    SkillEffect::SkillEvasion { magic_type, amount } => {
                        Some((*magic_type, *amount))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        })
        && !evasions.is_empty()
        && let Some(mods) = world
            .objects
            .get_component_mut::<StatModifiers>(&player_object_id)
    {
        for (magic_type, amount) in evasions {
            if let Some(bucket) = mods.skill_evasion.get_mut(&magic_type) {
                #[expect(
                    clippy::float_cmp,
                    reason = "takes out the very number that was put in"
                )]
                let added = bucket.iter().position(|&v| v == amount);
                if let Some(i) = added {
                    bucket.remove(i);
                }
                if bucket.is_empty() {
                    mods.skill_evasion.remove(&magic_type);
                }
            }
        }
    }
    if let Some(effects) = world
        .data
        .skill_data
        .get(skill_id, 1)
        .map(|s| s.effects.clone())
    {
        for effect in &effects {
            match effect {
                SkillEffect::BlockChat => {
                    stop_bot_report_punishment(world, player_object_id, PunishmentType::ChatBan);
                }
                SkillEffect::BlockParty => {
                    stop_bot_report_punishment(world, player_object_id, PunishmentType::PartyBan);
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
                SkillEffect::PvpFlag => {
                    crate::game_loop::combat::pvp::update_pvp_flag(world, player_object_id, 0);
                }
                _ => {}
            }
        }
    }
    if has_effect(world, skill_id, 1, |e| {
        matches!(e, SkillEffect::GiveItemByExp { .. })
    }) {
        world
            .objects
            .remove_component::<data::model::components::skills::GiveItemByExpProgress>(
                &player_object_id,
            );
    }
    if has_effect(world, skill_id, 1, |e| matches!(e, SkillEffect::TargetMe)) {
        world
            .objects
            .remove_component::<data::model::components::combat::LockedTarget>(&player_object_id);
    }
    if has_effect(world, skill_id, 1, |e| {
        matches!(e, SkillEffect::TransferDamageToPlayer)
    }) {
        world
            .objects
            .remove_component::<data::model::components::combat::TransferDamageTo>(
                &player_object_id,
            );
    }
    // Unmerge before the buff row goes, while the skill is still resolvable.
    if let Some(effects) = world
        .data
        .skill_data
        .get(skill_id, expiring_level)
        .map(|s| s.effects.clone())
    {
        for effect in &effects {
            match effect {
                SkillEffect::DefenceTrait { traits } => {
                    remove_defence_traits(world, player_object_id, traits);
                }
                SkillEffect::AttackTrait { traits } => {
                    remove_attack_traits(world, player_object_id, traits);
                }
                _ => {}
            }
        }
    }
    if let Some(skill) = skills::skill_by_id(world, skill_id, expiring_level) {
        remove_skill_rates(world, player_object_id, &skill);
    }
    if crate::game_loop::combat::is_npc_oid(player_object_id) {
        expire_on_npc(
            world,
            player_object_id,
            skill_id,
            effector,
            expiring_level,
            expiring_flags,
            had_visuals,
        );
        return;
    }
    expire_on_player(
        world,
        player_object_id,
        skill_id,
        effector,
        expiring_level,
        expiring_flags,
        had_visuals,
    );
}

/// The buff does nothing while it is up: being stripped, which death does, is
/// what fires the auto-resurrect.
fn resurrection_special_exit(
    world: &mut World,
    player_object_id: i32,
    skill_id: i32,
    effector: i32,
) {
    if let Some(res) = world.data.skill_data.get(skill_id, 1).and_then(|s| {
        s.effects.iter().find_map(|e| match e {
            SkillEffect::ResurrectionSpecial {
                power,
                hp_percent,
                mp_percent,
                cp_percent,
                instance_ids,
            } => Some((
                *power,
                *hp_percent,
                *mp_percent,
                *cp_percent,
                instance_ids.clone(),
            )),
            _ => None,
        })
    }) {
        let (power, hp, mp, cp, instance_ids) = res;
        let pet_owner = if world
            .objects
            .has_component::<data::model::components::summons::PetOf>(&player_object_id)
        {
            crate::game_loop::servitor::owner_of(world, player_object_id)
        } else {
            None
        };
        let caster = Some(effector)
            .filter(|caster| world.objects.has_component::<data::model::Player>(caster))
            .unwrap_or(player_object_id);
        let in_olympiad =
            crate::game_loop::olympiad::in_match(world, pet_owner.unwrap_or(player_object_id));
        let instance_allowed = instance_ids.is_empty()
            || world
                .instances
                .get(helpers::instance_of(world, caster))
                .is_some_and(|i| instance_ids.contains(&i.template_id));
        if !in_olympiad && instance_allowed {
            let reviver = if world
                .objects
                .has_component::<data::model::components::summons::PetOf>(&player_object_id)
            {
                pet_owner.unwrap_or(player_object_id)
            } else {
                caster
            };
            crate::game_loop::death::revive_request(
                world,
                reviver,
                player_object_id,
                power,
                hp,
                mp,
                cp,
                skill_id,
                0,
            );
        }
    }
}

fn expire_on_npc(
    world: &mut World,
    player_object_id: i32,
    skill_id: i32,
    effector: i32,
    expiring_level: i32,
    expiring_flags: u64,
    had_visuals: bool,
) {
    // Read the fear flag before the buff is dropped. A feared mob is left on
    // `MOVE_TO` and needs a think, or it walks out its last leg before
    // re-engaging.
    let was_afraid = expiring_flags & data::model::skill::effect_flag::FEAR != 0
        || has_effect(world, skill_id, expiring_level, |e| {
            matches!(e, SkillEffect::Compelling)
        });
    if crate::game_loop::admin::transforms::transform_id_of(world, player_object_id) != 0
        && has_effect(world, skill_id, expiring_level, is_transform_effect)
    {
        crate::game_loop::admin::transforms::remove_transform_state(world, player_object_id);
    }
    if let Some(b) = world.objects.get_component_mut::<Buffs>(&player_object_id)
        && let Some(at) =
            b.0.iter()
                .position(|x| x.skill_id == skill_id && x.effector_oid == effector)
    {
        b.0.remove(at);
    }
    if was_afraid
        && let Some(ai) = world
            .objects
            .get_component_mut::<data::model::npc::NpcAi>(&player_object_id)
        && ai.intention == data::model::npc::NpcIntention::MoveTo
    {
        ai.intention = data::model::npc::NpcIntention::Active;
    }
    super::damage::refresh_after_npc_buff(world, player_object_id, had_visuals);
}

fn expire_on_player(
    world: &mut World,
    player_object_id: i32,
    skill_id: i32,
    effector: i32,
    expiring_level: i32,
    expiring_flags: u64,
    had_visuals: bool,
) {
    // Transformation buffs carry no stat modifier, so `remove_buff` does
    // nothing for them and the revert is here.
    let stats_before =
        crate::game_loop::character::player_info::stat_snapshot(world, player_object_id);
    let skill_level = Some(expiring_level);
    let is_transform = has_effect(world, skill_id, expiring_level, is_transform_effect);
    if is_transform {
        crate::game_loop::admin::transforms::remove_transform_state(world, player_object_id);
    }
    let hides = has_effect(world, skill_id, expiring_level, |e| {
        matches!(e, SkillEffect::Hide)
    });
    let blocked_actions = has_effect(world, skill_id, expiring_level, |e| {
        matches!(e, SkillEffect::BlockActions { .. })
    });
    let reenable: Vec<i32> = skill_level
        .and_then(|lvl| world.data.skill_data.get(skill_id, lvl))
        .map_or_default(|s| {
            s.effects
                .iter()
                .filter_map(|e| match e {
                    SkillEffect::DisableSkill { skill_ids } => Some(skill_ids.clone()),
                    _ => None,
                })
                .flatten()
                .collect()
        });
    let replacements = skill_level
        .map_or_default(|lvl| crate::game_loop::skills::replace::effects_of(world, skill_id, lvl));
    let disarmor_slots: Vec<i64> = skill_level
        .and_then(|lvl| world.data.skill_data.get(skill_id, lvl))
        .map_or_default(|s| {
            s.effects
                .iter()
                .filter_map(|e| match e {
                    SkillEffect::Disarmor { slot } => Some(*slot),
                    _ => None,
                })
                .collect()
        });
    let disarms = has_effect(world, skill_id, expiring_level, |e| {
        matches!(e, SkillEffect::Disarm)
    });
    let shares_with_servitors = has_effect(world, skill_id, expiring_level, |e| {
        matches!(e, SkillEffect::ServitorShare { .. })
    });
    // Read the flag off the expiring buff, not the skill template, so it works
    // even if the skill row can no longer be loaded.
    let was_fake_dead = expiring_flags & data::model::skill::effect_flag::FAKE_DEATH != 0;
    if was_fake_dead {
        stop_fake_death(world, player_object_id);
    }
    super::icons::reset_short_buff_on_removal(world, player_object_id, skill_id);
    crate::game_loop::stats::context::with_stat_ctx(world, player_object_id, |ctx| {
        ctx.remove_of(skill_id, effector);
    });
    recompute_max_vitals(world, player_object_id);
    // Runs once the buff and its STEALTH visual are gone.
    if hides {
        super::control::hide_exit(world, player_object_id);
    }
    if blocked_actions
        && world
            .objects
            .has_component::<data::model::Player>(&player_object_id)
    {
        // The intention goes, and with it a move clicked during the stun.
        crate::game_loop::combat::set_player_idle_intention(world, player_object_id);
    }
    if shares_with_servitors {
        crate::game_loop::servitor::recompute_servitors(world, player_object_id);
    }
    if disarms {
        crate::game_loop::items::disarm_exit(world, player_object_id);
    }
    for slot in disarmor_slots {
        crate::game_loop::items::disarmor_exit(world, player_object_id, slot);
    }
    for effect in &replacements {
        crate::game_loop::skills::replace::exit(world, player_object_id, effect);
    }
    if !reenable.is_empty() {
        crate::game_loop::skills::cast::enable_known_skills(world, player_object_id, &reenable);
    }
    if is_transform {
        crate::game_loop::character::player_info::broadcast_user_info(world, player_object_id);
    } else {
        crate::game_loop::character::player_info::broadcast_modified_stats(
            world,
            player_object_id,
            stats_before,
        );
    }
    if is_transform {
        crate::game_loop::admin::transforms::refresh_transform_visuals(world, player_object_id);
    }
    if had_visuals {
        refresh_abnormal_visuals(world, player_object_id);
    }
    super::icons::update_effect_icons(world, player_object_id);
}

fn is_transform_effect(e: &SkillEffect) -> bool {
    matches!(
        e,
        SkillEffect::Transform { .. } | SkillEffect::ChangeBody { .. }
    )
}
