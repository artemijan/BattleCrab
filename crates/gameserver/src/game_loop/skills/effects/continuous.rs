use super::apply_buff_to_npc;
use super::attribute_mod;
use super::buffs_snapshot;
use super::calc_general_trait_bonus;
use super::casting_resists_abnormal;
use super::creature_level;
use super::creature_name;
use super::expire_buffs_where;
use super::merge_attack_traits;
use super::merge_defence_traits;
use super::merge_skill_rates;
use super::recompute_max_vitals;
use super::rolls::calc_skill_mastery;
use super::schedule_dam_over_time;
use crate::game_loop::net::broadcast;
use crate::game_loop::{helpers, skills};
use commons::number::ToNumber;

use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::components::skills::Buffs;
use data::model::formulas;
use data::model::skill::Skill;
use data::model::skill::abnormal::abnormal_type_client_id;
use data::model::skill::active_buff::ActiveBuff;
use data::model::skill::effects::SkillEffect;
use network::server_packets;

pub(crate) fn set_collision_grown(world: &mut World, npc_oid: i32, grown: bool) {
    let Some(size) = world
        .objects
        .get_component::<data::model::npc::Npc>(&npc_oid)
        .and_then(|n| world.data.npc_data.get(n.npc_id))
        .map(|t| {
            if grown {
                (t.collision_radius_grown, t.collision_height_grown)
            } else {
                (t.collision_radius, t.collision_height)
            }
        })
        .filter(|(r, h)| *r > 0.0 && *h > 0.0)
    else {
        return;
    };
    if let Some(c) = world
        .objects
        .get_component_mut::<data::model::components::space::Collision>(&npc_oid)
    {
        c.radius = size.0;
        c.height = size.1;
    }
}

/// `abnormal_time_override` replaces the skill's `abnormalTime`. Separate from
/// the instant half, so a restored buff does not re-fire damage or heal.
pub(crate) fn apply_continuous_effects(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    abnormal_time_override: Option<i32>,
) -> bool {
    let buff_effects = skill.stat_modifier_effects();
    if buff_effects.is_empty() && !lands_without_modifiers(skill) {
        return false;
    }

    if resists_outright(world, caster_oid, target_oid, skill) {
        return false;
    }
    if land_roll_resists(world, caster_oid, target_oid, skill) {
        return false;
    }
    if landing_refused(world, caster_oid, target_oid, skill) {
        return false;
    }

    let pulsed_abnormals = strip_pulsed_abnormals(world, target_oid, skill);

    // A Skill Mastery proc doubles the duration, rolled separately from the
    // cooldown one and for any non-static skill.
    let mastered = skill.magic_type != 2 && calc_skill_mastery(world, caster_oid);
    let base_abnormal_time = if mastered {
        skill.abnormal_time * 2
    } else {
        skill.abnormal_time
    };
    // Only a positive override counts, and it beats the doubling.
    let abnormal_time = abnormal_time_override
        .filter(|&t| t > 0)
        .unwrap_or(base_abnormal_time);
    // 0 or less means permanent: no `BuffExpire` is scheduled, or the buff
    // would vanish the tick it lands.
    let permanent = abnormal_time <= 0;
    let expires_at_tick = if permanent {
        u64::MAX
    } else {
        world.tick + abnormal_time.to_u64() * 10
    };
    let buff = ActiveBuff {
        skill_id: skill.id,
        skill_level: skill.level,
        abnormal_type_client_id: abnormal_type_client_id(&skill.abnormal_type),
        abnormal_type: skill.abnormal_type.clone(),
        abnormal_level: skill.abnormal_level,
        slot: skill.buff_slot(),
        expires_at_tick,
        abnormal_time: if permanent { 0 } else { abnormal_time },
        displayed: !skill.self_continuous
            || caster_oid == target_oid
            || skill.self_effects.is_empty(),
        passive: false,
        effect_flags: if world
            .objects
            .has_component::<data::model::Player>(&target_oid)
        {
            skill.effect_flags()
        } else {
            skill.effect_flags()
                & !(data::model::skill::effect_flag::FACEOFF
                    | data::model::skill::effect_flag::DUELIST_FURY
                    | data::model::skill::effect_flag::DISARMED)
        },
        item_potion: world.skill_item_potion,
        blocked_abnormals: [skill.blocked_abnormals(), pulsed_abnormals].concat(),
        abnormal_visuals: skill.abnormal_visuals.clone(),
        effector_oid: caster_oid,
        in_use: true,
        hide_start_message: abnormal_time_override.is_some(),
        sub_level: skill.sub_level,
        aura: skill.is_aura(),
        effects: buff_effects,
    };
    // A re-cast must not be a way around a suppression.
    if super::suppress::joins_suppressed(world, target_oid, skill, &buff) {
        return false;
    }
    // On the landed path only, so a resisted debuff builds no resistance.
    if skill.is_debuff
        && (skill.is_continuous
            || skill.operate_type == data::model::skill::target::OperateType::Toggle)
    {
        crate::game_loop::stats::basic_property::increase_resist_level(
            world,
            target_oid,
            skill.basic_property,
        );
    }

    if reset_aura_clock(
        world,
        target_oid,
        skill,
        abnormal_time,
        permanent,
        expires_at_tick,
    ) {
        return true;
    }

    // Stacking is asked first: a refused buff starts nothing.
    if world
        .objects
        .get_component::<Buffs>(&target_oid)
        .is_some_and(|b| {
            data::model::player_buffs::stacking_verdict(
                &world.data,
                b,
                skill.id,
                skill.level,
                &skill.abnormal_type,
                skill.abnormal_level,
                caster_oid,
            )
            .is_none()
        })
    {
        return false;
    }
    let stats_before = crate::game_loop::character::player_info::stat_snapshot(world, target_oid);
    let chain = super::damage::new_tick_chain(world, target_oid, skill.id, caster_oid);
    schedule_dam_over_time(world, caster_oid, target_oid, skill, chain);
    super::schedule_get_momentum(world, target_oid, skill, chain);

    let knocked_down = knocked_down_by_other(world, target_oid, skill);

    continuous_instant_starts(world, caster_oid, target_oid, skill, knocked_down);
    merge_skill_rates(world, target_oid, skill);

    if crate::game_loop::combat::is_npc_oid(target_oid) {
        land_on_npc(
            world,
            caster_oid,
            target_oid,
            skill,
            buff,
            abnormal_time_override,
            permanent,
            expires_at_tick,
        );
        return true;
    }
    land_on_player(
        world,
        caster_oid,
        target_oid,
        skill,
        buff,
        abnormal_time_override,
        permanent,
        expires_at_tick,
        stats_before,
    )
}

fn lands_without_modifiers(skill: &Skill) -> bool {
    let has_periodic = skill.effects.iter().any(|e| {
        matches!(
            e,
            SkillEffect::DamOverTime { .. }
                | SkillEffect::DamOverTimePercent { .. }
                | SkillEffect::MagicalDamageOverTime { .. }
                | SkillEffect::HealOverTime { .. }
                | SkillEffect::ManaDamOverTime { .. }
                | SkillEffect::ManaHealOverTime { .. }
                | SkillEffect::RecoverVitalityInPeaceZone { .. }
                | SkillEffect::MpConsumePerLevel { .. }
                | SkillEffect::Relax { .. }
                | SkillEffect::ChameleonRest { .. }
                | SkillEffect::Fear { .. }
                | SkillEffect::FakeDeath { .. }
                | SkillEffect::CallSkillOnActionTime { .. }
                | SkillEffect::Synergy { .. }
                | SkillEffect::SkillTurningOverTime { .. }
        )
    });
    // A buff with no stat modifier must pass one of these checks, or it is
    // dropped whole: it never expires through `handle_buff_expire` and its
    // effect never ends or never starts.
    let has_state_flag = skill.effect_flags() != 0 || !skill.blocked_abnormals().is_empty();
    let has_iconless_buff = skill.effects.iter().any(|e| {
        matches!(
            e,
            SkillEffect::ProtectionBlessing
                | SkillEffect::DefenceTrait { .. }
                | SkillEffect::VampiricAttack { .. }
                | SkillEffect::MagicMpCost { .. }
                | SkillEffect::Reuse { .. }
                | SkillEffect::DamageShield { .. }
                | SkillEffect::Transform { .. }
                | SkillEffect::ChangeBody { .. }
                | SkillEffect::ServitorShare { .. }
                | SkillEffect::AttackTrait { .. }
                | SkillEffect::TargetMe
                | SkillEffect::SkillEvasion { .. }
                | SkillEffect::Lucky
                | SkillEffect::Grow
                | SkillEffect::Distrust
                | SkillEffect::AirBind
                | SkillEffect::NightStatModify { .. }
                | SkillEffect::TriggerSkillByDamageDealt { .. }
                | SkillEffect::TriggerSkillByDamageReceived { .. }
                | SkillEffect::TriggerSkillByMagicType { .. }
                | SkillEffect::TriggerSkillBySkill { .. }
                | SkillEffect::TriggerSkillBySkillDamage { .. }
                | SkillEffect::TriggerSkillByKill { .. }
                | SkillEffect::TriggerSkillByAvoid { .. }
                | SkillEffect::TriggerSkillByDeathBlow { .. }
                | SkillEffect::GiveItemByExp { .. }
                | SkillEffect::Hide
                | SkillEffect::AbsorbDamage { .. }
                | SkillEffect::CheatDeath { .. }
                | SkillEffect::BlockSkill { .. }
                | SkillEffect::ResistSkill { .. }
                | SkillEffect::TriggerSkillByHpPercent { .. }
                | SkillEffect::EnableCloak
                | SkillEffect::IgnoreDeath
                | SkillEffect::BlockLifeDrain
                | SkillEffect::CrystalGradeModify { .. }
                | SkillEffect::Disarmor { .. }
                | SkillEffect::Compelling
                | SkillEffect::ReplaceSkillBySkill { .. }
                | SkillEffect::LimitSkill
                | SkillEffect::TrackLimitedSkill
                | SkillEffect::DisableSkill { .. }
                | SkillEffect::BlockParty
                | SkillEffect::BlockAction { .. }
                | SkillEffect::PvpFlag
                | SkillEffect::AttackBehind
                | SkillEffect::ChangeFishingMastery
        )
    });
    let bare_abnormal = skill.effects.is_empty()
        && !skill.abnormal_type.is_empty()
        && skill.abnormal_type != "NONE";
    has_periodic || has_iconless_buff || has_state_flag || bare_abnormal
}

fn resists_outright(world: &mut World, caster_oid: i32, target_oid: i32, skill: &Skill) -> bool {
    if skill.is_debuff
        && caster_oid != target_oid
        && (casting_resists_abnormal(world, target_oid, &skill.abnormal_type)
            || super::control::consume_abnormal_shield(world, target_oid)
            || {
                let range = crate::game_loop::helpers::stat_value(
                    world,
                    target_oid,
                    data::model::stats::Stat::SphericBarrierRange,
                    0.0,
                );
                range > 0.0
                    && crate::game_loop::space::distance::distance_3d(world, caster_oid, target_oid)
                        .is_some_and(|d| d > range)
            })
    {
        use network::server_packets::{self, SmParam, sm_ids};
        let target_name = super::creature_name(world, target_oid);
        crate::game_loop::helpers::send_sm_to_player(
            world,
            caster_oid,
            sm_ids::C1_HAS_RESISTED_YOUR_S2,
            &[SmParam::Text(target_name), skill.name_param()],
        );
        crate::game_loop::helpers::send_to_player(
            world,
            caster_oid,
            server_packets::ex_magic_attack_info(
                caster_oid,
                target_oid,
                server_packets::magic_attack_info::RESISTED,
            ),
        );
        return true;
    }
    false
}

/// Rolls for every continuous skill with an `activateRate` other than -1 (which
/// consumes no roll), not only bad ones; self-casts never resist.
fn land_roll_resists(world: &mut World, caster_oid: i32, target_oid: i32, skill: &Skill) -> bool {
    if caster_oid != target_oid && skill.activate_rate != -1 {
        let target_level = creature_level(world, target_oid);
        let debuff_resist_mod = if skill.is_debuff {
            helpers::stat_mul(
                world,
                target_oid,
                data::model::stats::Stat::ResistAbnormalDebuff,
            )
        } else {
            1.0
        };
        let rate = formulas::land_rate::calc_effect_land_rate(
            skill.magic_level,
            skill.activate_rate,
            skill.lvl_bonus_rate,
            target_level,
            debuff_resist_mod,
            attribute_mod(world, caster_oid, target_oid, skill),
            calc_general_trait_bonus(world, caster_oid, target_oid, skill.trait_type, false),
            crate::game_loop::stats::basic_property::abnormal_resist(
                world,
                target_oid,
                skill.basic_property,
            ),
            crate::game_loop::stats::basic_property::resist_bonus(
                world,
                target_oid,
                skill.basic_property,
            ),
            formulas::land_rate::LandRateBounds::of(&world.cfg.character),
        );
        // Rolled before the message to keep the roll order stable.
        let resisted = rate <= f64::from(world.roll(100));
        if skill.affect_scope == data::model::skill::target::AffectScope::Single {
            // Messages 9000/9001 are this server's own and need a client whose
            // SystemMsg table has them.
            use commons::system_messages::SmValue;
            use commons::system_messages::generated::{
                C1_HAS_RESISTED_S2_CHANCE_WAS_S3, S1_LANDED_ON_C2_CHANCE_WAS_S3,
            };
            let target_name = creature_name(world, target_oid);
            let spell = SmValue::Skill {
                id: skill.id,
                level: skill.level,
            };
            let chance = rate.to_i32();
            let message = if resisted {
                C1_HAS_RESISTED_S2_CHANCE_WAS_S3::new(target_name, spell, chance)
            } else {
                S1_LANDED_ON_C2_CHANCE_WAS_S3::new(spell, target_name, chance)
            };
            helpers::send_to_player(world, caster_oid, server_packets::system_message(&message));
        }
        if resisted {
            return true;
        }
    }
    false
}

pub(super) fn landing_refused(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
) -> bool {
    if !skill.stay_after_death && helpers::is_dead(world, target_oid) {
        return true;
    }
    if skill.is_debuff
        && caster_oid != target_oid
        && (crate::game_loop::skills::abnormal::is_debuff_blocked(world, target_oid)
            || world
                .objects
                .get_component::<data::model::Player>(&caster_oid)
                .is_some_and(|p| {
                    p.is_gm(&world.data) && !p.access_level_def(&world.data).give_damage
                }))
    {
        return true;
    }
    if skill.is_debuff
        && caster_oid != target_oid
        && crate::game_loop::skills::abnormal::duelist_fury_shields(world, caster_oid, target_oid)
    {
        return true;
    }
    // Keys on `is_bad`, not `is_debuff`, with no self-cast exemption.
    if !skill.is_bad() && crate::game_loop::skills::abnormal::is_buff_blocked(world, target_oid) {
        return true;
    }

    if skill.abnormal_type != "NONE" {
        let blocked = world
            .objects
            .get_component::<Buffs>(&target_oid)
            .is_some_and(|b| {
                b.0.iter()
                    .any(|x| x.blocked_abnormals.contains(&skill.abnormal_type))
            });
        if blocked {
            return true;
        }
    }
    false
}

/// A synergy pulse is exempt: it is meant to land on the holder too.
fn strip_pulsed_abnormals(world: &mut World, target_oid: i32, skill: &Skill) -> Vec<String> {
    let pulsed_abnormals: Vec<String> = skill
        .effects
        .iter()
        .filter_map(|e| match e {
            SkillEffect::CallSkillOnActionTime {
                skill_id,
                skill_level,
                ..
            } => world
                .data
                .skill_data
                .get(*skill_id, *skill_level)
                .filter(|s| !s.synergy)
                .map(|s| s.abnormal_type.clone()),
            _ => None,
        })
        .collect();
    if !pulsed_abnormals.is_empty() {
        expire_buffs_where(world, target_oid, |_, b| {
            pulsed_abnormals.contains(&b.abnormal_type)
        });
    }
    pulsed_abnormals
}

/// An aura the target already holds is not re-added, only its clock restarts;
/// true ends the landing.
fn reset_aura_clock(
    world: &mut World,
    target_oid: i32,
    skill: &Skill,
    abnormal_time: i32,
    permanent: bool,
    expires_at_tick: u64,
) -> bool {
    if skill.is_aura()
        && let Some((existing_time, existing_effector)) = buffs_snapshot(world, target_oid, |b| {
            (b.skill_id == skill.id).then_some((b.abnormal_time, b.effector_oid))
        })
        .first()
        .copied()
    {
        if existing_time > 0 && !permanent {
            if let Some(b) = world
                .objects
                .get_component_mut::<Buffs>(&target_oid)
                .and_then(|b| {
                    b.0.iter_mut()
                        .find(|x| x.skill_id == skill.id && x.effector_oid == existing_effector)
                })
            {
                b.abnormal_time = abnormal_time;
                b.expires_at_tick = expires_at_tick;
            }
            world.scheduler.schedule(
                expires_at_tick,
                ScheduledTask::BuffExpire {
                    player_object_id: target_oid,
                    skill_id: skill.id,
                    effector_oid: existing_effector,
                },
            );
        }
        return true;
    }
    false
}

/// A buff this skill is about to replace does not count, and an instant push is
/// never guarded.
fn knocked_down_by_other(world: &World, target_oid: i32, skill: &Skill) -> bool {
    buffs_snapshot(world, target_oid, |b| {
        let replaced = if skill.abnormal_type == "NONE" {
            b.skill_id == skill.id
        } else {
            b.abnormal_type == skill.abnormal_type
        };
        (!replaced).then_some((b.skill_id, b.skill_level))
    })
    .into_iter()
    .any(|(id, level)| super::control::knocks_down(world, id, level))
}

fn continuous_instant_starts(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    knocked_down: bool,
) {
    for effect in &skill.effects {
        match effect {
            SkillEffect::DefenceTrait { traits } => merge_defence_traits(world, target_oid, traits),
            SkillEffect::AttackTrait { traits } => merge_attack_traits(world, target_oid, traits),
            SkillEffect::Grow => set_collision_grown(world, target_oid, true),
            SkillEffect::AirBind => super::control::air_bind_start(world, target_oid),
            SkillEffect::Disarm => crate::game_loop::items::disarm_start(world, target_oid),
            SkillEffect::Disarmor { slot } => {
                crate::game_loop::items::disarmor_start(world, target_oid, *slot);
            }
            SkillEffect::AbsorbDamage { damage, per } => {
                super::triggers::listeners::absorb_damage_start(world, target_oid, *damage, *per);
            }
            SkillEffect::KnockBack {
                distance,
                knock_down: true,
                fly_type,
                timing,
            } => {
                super::control::start_paralyze(world, target_oid);
                if !knocked_down {
                    super::knock_back(
                        world, caster_oid, target_oid, *distance, true, *fly_type, *timing,
                    );
                }
            }
            _ => {}
        }
    }
}

fn land_on_npc(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    buff: ActiveBuff,
    abnormal_time_override: Option<i32>,
    permanent: bool,
    expires_at_tick: u64,
) {
    apply_buff_to_npc(world, target_oid, buff, skill.id);
    if abnormal_time_override.is_none() {
        super::vitals::max_vital_heal(world, target_oid, skill);
    }
    super::control::start_effects(world, caster_oid, target_oid, skill);
    if !permanent {
        world.scheduler.schedule(
            expires_at_tick,
            ScheduledTask::BuffExpire {
                player_object_id: target_oid,
                skill_id: skill.id,
                effector_oid: caster_oid,
            },
        );
    }
    crate::game_loop::skills::limits::on_landed(world, target_oid, skill);
}

fn land_on_player(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    buff: ActiveBuff,
    abnormal_time_override: Option<i32>,
    permanent: bool,
    expires_at_tick: u64,
    stats_before: Option<crate::game_loop::character::player_info::StatSnapshot>,
) -> bool {
    let before = super::buff_message_rows(world, target_oid);
    let landed =
        crate::game_loop::stats::context::with_stat_ctx(world, target_oid, |ctx| ctx.apply(buff))
            .unwrap_or(false);
    // A refused buff must not schedule its expiry: a stale `BuffExpire` would
    // drop the stronger buff of the same id early.
    if !landed {
        return false;
    }
    super::notify_buff_list_change(
        world,
        target_oid,
        &before,
        Some((skill.id, caster_oid, abnormal_time_override.is_none())),
    );
    crate::game_loop::stats::passive_skills::refresh_world_gated_passives(world, target_oid);
    for effect in &skill.effects {
        if let SkillEffect::HealOverTime { power, ticks } = effect
            && *ticks > 0
            && skill.abnormal_type == "HP_RECOVER"
        {
            let mut power = *power;
            let bonus = super::potion_bonus(
                world,
                target_oid,
                data::model::stats::Stat::AdditionalPotionHp,
                world.skill_item_potion,
            );
            if bonus > 0.0 {
                power += bonus / f64::from(*ticks);
            }
            if let Some(c) = crate::game_loop::helpers::client_for_player(world, target_oid) {
                crate::game_loop::helpers::send_to_client(
                    world,
                    c,
                    network::server_packets::ex_regen_max(skill.abnormal_time, *ticks, power),
                );
            }
        }
    }
    if !permanent {
        world.scheduler.schedule(
            expires_at_tick,
            ScheduledTask::BuffExpire {
                player_object_id: target_oid,
                skill_id: skill.id,
                effector_oid: caster_oid,
            },
        );
    }
    super::icons::update_effect_icons(world, target_oid);
    recompute_max_vitals(world, target_oid);
    // Not run for buffs restored from storage; `StealAbnormal` calls it itself.
    if abnormal_time_override.is_none() {
        super::vitals::max_vital_heal(world, target_oid, skill);
    }
    super::control::start_effects(world, caster_oid, target_oid, skill);
    let transforms = skill.effects.iter().any(|e| {
        matches!(
            e,
            SkillEffect::Transform { .. } | SkillEffect::ChangeBody { .. }
        )
    });
    if transforms {
        crate::game_loop::character::player_info::broadcast_user_info(world, target_oid);
    } else {
        crate::game_loop::character::player_info::broadcast_modified_stats(
            world,
            target_oid,
            stats_before,
        );
    }
    // Visuals are sent only for skills that have them.
    if !skill.abnormal_visuals.is_empty() {
        refresh_abnormal_visuals(world, target_oid);
    }
    if transforms {
        crate::game_loop::admin::transforms::refresh_transform_visuals(world, target_oid);
    }
    crate::game_loop::skills::limits::on_landed(world, target_oid, skill);
    true
}

/// The remaining time resumes where it stopped. Self-cast, so no resist roll.
/// Suppressed buffs go first, so they push no working buff over the slot cap.
pub(crate) fn restore_persisted_buffs(
    world: &mut World,
    object_id: i32,
    rows: &[data::model::rows::SkillBuffRow],
) {
    let (off, on) = rows
        .iter()
        .partition::<Vec<&data::model::rows::SkillBuffRow>, _>(|r| r.suppressed_secs > 0);
    for row in off.into_iter().chain(on) {
        let Some(skill) = skills::skill_by_id(world, row.skill_id, row.skill_level) else {
            continue;
        };
        let ran_out = row.remaining_time_secs == 0;
        apply_continuous_effects(
            world,
            object_id,
            object_id,
            &skill,
            Some(if ran_out { 1 } else { row.remaining_time_secs }),
        );
        if row.suppressed_secs > 0 {
            super::suppress::resume(world, object_id, skill.id, row.suppressed_secs, ran_out);
        }
    }
}

pub(crate) fn refresh_abnormal_visuals(world: &World, object_id: i32) {
    let visuals = crate::game_loop::skills::abnormal::own_visuals_packet(world, object_id);
    helpers::send_to_player(world, object_id, visuals);
}

pub(crate) fn stop_fake_death(world: &mut World, object_id: i32) {
    crate::game_loop::character::sit_stand::broadcast_wait_type(
        world,
        object_id,
        server_packets::wait_type::STOP_FAKEDEATH,
    );
    let pkt = server_packets::revive(object_id);
    broadcast::broadcast_including_self(world, object_id, &pkt);
}
