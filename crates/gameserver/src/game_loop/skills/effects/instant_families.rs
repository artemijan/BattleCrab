use super::aggro::{self, HateOf, add_hate, delete_hate, randomize_hate, target_me};
use super::control::{
    self, blink, bluff, confuse_chance_passes, knock_back, pull_back, random_bystander,
    retarget_onto, skill_turning,
};
use super::damage::{self, PhysicalSkill, has_any_abnormal, physical_attack};
use super::dispel::{self, dispel_by_category, dispel_by_slot_myself};
use super::escape::escape_to;
use super::gathering::{
    self, apply_consume_body, apply_harvesting, apply_sow, apply_spoil, apply_sweeper,
};
use super::souls;
use super::summoning::{self, call_party, call_pc, call_pc_player, summon_npc, teleport_to_target};
use super::support::{
    change_appearance, focus_max_momentum, focus_momentum, give_item, give_item_random, give_sp,
    give_xp, karma_count, open_recipe_book, pk_count, reset_instance_entry,
    send_system_message_to_clan, vitality_point_up,
};
use super::triggers;
use super::vitals::{
    self, ManaHealKind, cp, hp_by_level, mana_heal, mp_restore, rebalance_party_hp,
    rebalance_summon_hp,
};
use crate::game_loop::admin::refresh_skill_list;
use crate::game_loop::skills::instant::{self, CastCtx};
use crate::game_loop::world::World;
use data::model::components::stats::StatModifiers;
use data::model::skill::Skill;
use data::model::skill::effects::SkillEffect;

pub(super) fn instant_damage(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    effect: &SkillEffect,
) {
    let CastCtx {
        caster_oid,
        target_oid,
        ss,
        ..
    } = *ctx;
    match effect {
        SkillEffect::MagicalDamage {
            power,
            debuff_modifier,
            races,
            race_modifier,
        } => instant::magic::magical_attack(
            world,
            ctx,
            skill,
            *power,
            *debuff_modifier,
            races,
            *race_modifier,
        ),
        SkillEffect::MagicalSoulDamage { power } => {
            instant::magic::magical_soul_attack(world, ctx, skill, *power);
        }
        SkillEffect::MagicalDamageByAbnormal { power } => {
            instant::magic::magical_attack_by_abnormal(world, ctx, skill, *power);
        }
        SkillEffect::MagicalDamageByAbnormalSlot { power, abnormals } => {
            if damage::has_any_abnormal(world, target_oid, abnormals) {
                instant::magic::magical_attack_by_abnormal_slot(world, ctx, skill, *power);
            }
        }
        SkillEffect::RealDamage { power, per } => {
            damage::real_damage(world, caster_oid, target_oid, skill, *power, *per);
        }
        SkillEffect::MagicalDamageRange {
            power,
            shield_def_percent,
        } => instant::magic::magical_attack_range(world, ctx, skill, *power, *shield_def_percent),
        SkillEffect::MagicalDamageMp {
            power,
            critical,
            critical_limit,
        } => {
            instant::magic::magical_attack_mp(
                world,
                ctx,
                skill,
                *power,
                *critical,
                *critical_limit,
            );
        }
        SkillEffect::PhysicalDamage {
            power,
            p_atk_mod,
            p_def_mod,
            critical_chance,
            ignore_shield_defence,
            abnormals,
            abnormal_damage_mod,
            abnormal_power_mod,
            races,
            race_modifier,
        } => physical_attack(
            world,
            caster_oid,
            target_oid,
            skill,
            ss,
            *power,
            *p_atk_mod,
            *p_def_mod,
            *critical_chance,
            *ignore_shield_defence,
            PhysicalSkill::Damage {
                abnormals,
                abnormal_damage_mod: *abnormal_damage_mod,
                abnormal_power_mod: *abnormal_power_mod,
                races,
                race_modifier: *race_modifier,
            },
        ),
        SkillEffect::PhysicalDamageHpLink {
            power,
            p_atk_mod,
            p_def_mod,
            critical_chance,
            ignore_shield_defence,
        } => physical_attack(
            world,
            caster_oid,
            target_oid,
            skill,
            ss,
            *power,
            *p_atk_mod,
            *p_def_mod,
            *critical_chance,
            *ignore_shield_defence,
            PhysicalSkill::HpLink,
        ),
        SkillEffect::PhysicalDamageWeaponBonus {
            power,
            p_def_mod,
            critical_chance,
            ignore_shield_defence,
            weapon_bonus,
        } => {
            let attack_type = crate::game_loop::combat::ranged::attack_type(world, caster_oid);
            let bonus = weapon_bonus
                .iter()
                .find(|(w, _)| *w == attack_type)
                .map_or(1.0, |&(_, b)| b);
            physical_attack(
                world,
                caster_oid,
                target_oid,
                skill,
                ss,
                *power,
                1.0,
                *p_def_mod,
                *critical_chance,
                *ignore_shield_defence,
                PhysicalSkill::WeaponBonus { bonus },
            );
        }
        SkillEffect::PhysicalDamageSaveHp {
            power,
            critical_chance,
            ignore_shield_defence,
            save_hp,
        } => physical_attack(
            world,
            caster_oid,
            target_oid,
            skill,
            ss,
            *power,
            1.0,
            1.0,
            *critical_chance,
            *ignore_shield_defence,
            PhysicalSkill::SaveHp { save_hp: *save_hp },
        ),
        // The souls come out of the charges pool, and a refused
        // `decrease_charges` lands nothing.
        SkillEffect::PhysicalSoulDamage {
            power,
            critical_chance,
            ignore_shield_defence,
        } => {
            if let Some(souls) = instant::magic::spend_soul_charges(world, caster_oid, skill) {
                physical_attack(
                    world,
                    caster_oid,
                    target_oid,
                    skill,
                    ss,
                    *power,
                    1.0,
                    1.0,
                    *critical_chance,
                    *ignore_shield_defence,
                    PhysicalSkill::Soul { souls },
                );
            }
        }
        SkillEffect::Blow {
            power,
            chance_boost,
            critical_chance,
            backstab,
            abnormals,
            abnormal_power,
        } => {
            let power = if has_any_abnormal(world, target_oid, abnormals) {
                *power + *abnormal_power
            } else {
                *power
            };
            instant::physical::blow(
                world,
                ctx,
                skill,
                power,
                *chance_boost,
                *critical_chance,
                *backstab,
            );
        }
        SkillEffect::Lethal {
            full_lethal,
            half_lethal,
        } => instant::physical::lethal(world, ctx, skill, *full_lethal, *half_lethal),
        SkillEffect::HpDrain { power, percentage } => {
            instant::heal::hp_drain(world, ctx, skill, *power, *percentage);
        }
        SkillEffect::DeathLink { power } => instant::magic::death_link(world, ctx, skill, *power),
        SkillEffect::EnergyDamage {
            power,
            critical_chance,
            p_def_mod,
            charge_consume,
            ignore_shield_defence,
        } => instant::physical::energy_attack(
            world,
            ctx,
            skill,
            *power,
            *critical_chance,
            *p_def_mod,
            *charge_consume,
            *ignore_shield_defence,
        ),
        SkillEffect::MagicalAbnormalDispelDamage {
            power,
            abnormal_type,
        } => {
            instant::magic::magical_abnormal_dispel_attack(
                world,
                ctx,
                skill,
                *power,
                abnormal_type,
            );
        }
        _ => unreachable!("not an instant_damage effect"),
    }
}

pub(super) fn instant_vitals(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    effect: &SkillEffect,
) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    match effect {
        SkillEffect::ModifyVital { mode, hp, mp, cp } => {
            if !crate::game_loop::skills::abnormal::duelist_fury_shields(
                world, caster_oid, target_oid,
            ) {
                vitals::modify_vital(world, target_oid, *mode, *hp, *mp, *cp);
            }
        }
        SkillEffect::ManaHeal { .. }
        | SkillEffect::ManaHealByLevel { .. }
        | SkillEffect::HpCpHeal { .. }
        | SkillEffect::Heal { .. }
            if faced_off(world, caster_oid, target_oid) => {}
        SkillEffect::ManaHeal { power } => {
            mana_heal(
                world,
                caster_oid,
                target_oid,
                skill,
                *power,
                ManaHealKind::Flat,
            );
        }
        SkillEffect::ManaHealByLevel { power } => {
            mana_heal(
                world,
                caster_oid,
                target_oid,
                skill,
                *power,
                ManaHealKind::ByLevel,
            );
        }
        SkillEffect::ManaHealPercent { power } => {
            mana_heal(
                world,
                caster_oid,
                target_oid,
                skill,
                *power,
                ManaHealKind::Percent,
            );
        }
        SkillEffect::MpRestore { amount, percent } => {
            mp_restore(world, caster_oid, target_oid, *amount, *percent);
        }
        // This only proposes a revive; the revive happens in
        // `death::handle_revive_answer`.
        SkillEffect::Resurrection {
            power,
            hp_percent,
            mp_percent,
            cp_percent,
        } => {
            crate::game_loop::death::revive_request(
                world,
                caster_oid,
                target_oid,
                *power,
                *hp_percent,
                *mp_percent,
                *cp_percent,
                skill.id,
                skill.affect_range,
            );
        }
        // The CP heal is refused by the HP block flag too.
        SkillEffect::CpHealPercent { power } => instant::heal::cp_heal_percent(world, ctx, *power),
        SkillEffect::CpHeal { power } => instant::heal::cp_heal(world, ctx, *power),
        SkillEffect::HpByLevel { power } => hp_by_level(world, caster_oid, *power),
        SkillEffect::HpCpHeal { power } => instant::heal::hp_cp_heal(world, ctx, skill, *power),
        SkillEffect::Heal { power } => instant::heal::heal(world, ctx, skill, *power),
        SkillEffect::HealPercent { power } => {
            instant::heal::heal_percent(world, ctx, skill, *power);
        }
        SkillEffect::Recovery => {
            if world
                .objects
                .has_component::<data::model::Player>(&target_oid)
            {
                crate::game_loop::combat::death::shilens_breath::decrease(world, target_oid);
            }
        }
        SkillEffect::Hp { amount, percent } => {
            instant::heal::hp(world, ctx, skill, *amount, *percent);
        }
        SkillEffect::RebalanceHp => {
            rebalance_party_hp(world, caster_oid, skill);
        }
        SkillEffect::RebalanceHpSummon => {
            rebalance_summon_hp(world, caster_oid, skill);
        }
        SkillEffect::Cp { amount, percent } => cp(world, caster_oid, target_oid, *amount, *percent),
        _ => unreachable!("not an instant_vitals effect"),
    }
}

pub(super) fn instant_summon(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    effect: &SkillEffect,
) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    match effect {
        // Only a mounted player gets here: a pet's own food goes through
        // `servitor::apply_food_skill`.
        SkillEffect::Feed { ride, wyvern, .. } => {
            let mount_type = world
                .objects
                .get_component::<data::model::Player>(&target_oid)
                .map_or(0, |p| p.mount_type);
            if mount_type != 0 {
                // Mount type 2 is the wyvern.
                let amount = if mount_type == 2 { *wyvern } else { *ride };
                let current = world
                    .objects
                    .get_component::<data::model::Player>(&target_oid)
                    .map_or(0, |p| p.mount_feed);
                crate::game_loop::admin::mounts::set_current_feed(
                    world,
                    target_oid,
                    current + amount,
                );
            }
        }
        SkillEffect::SummonAgathion { npc_id } => {
            crate::game_loop::skills::cubic::summon_agathion(world, target_oid, *npc_id);
        }
        SkillEffect::UnsummonAgathion => {
            crate::game_loop::skills::cubic::unsummon_agathion(world, caster_oid);
        }
        SkillEffect::SummonCubic {
            cubic_id,
            cubic_level,
        } => {
            crate::game_loop::skills::cubic::summon_cubic(
                world,
                caster_oid,
                target_oid,
                *cubic_id,
                *cubic_level,
            );
        }
        SkillEffect::SummonHallucination {
            npc_id,
            npc_count,
            despawn_ms,
        } => {
            crate::game_loop::npc::doppelganger::summon(
                world,
                caster_oid,
                target_oid,
                *npc_id,
                *npc_count,
                *despawn_ms,
            );
        }
        SkillEffect::SummonTrap { npc_id, despawn_ms } => {
            crate::game_loop::skills::trap::summon(world, target_oid, *npc_id, *despawn_ms);
        }
        SkillEffect::TrapDetect { power } => {
            crate::game_loop::skills::trap::detect(world, caster_oid, target_oid, *power);
        }
        SkillEffect::TrapRemove { power } => {
            crate::game_loop::skills::trap::remove(world, caster_oid, target_oid, *power);
        }
        SkillEffect::SummonNpc {
            npc_id,
            npc_count,
            despawn_delay,
            single_instance,
            summon_spawn,
        } => {
            summon_npc(
                world,
                target_oid,
                skill,
                *npc_id,
                *npc_count,
                *despawn_delay,
                *single_instance,
                *summon_spawn,
            );
        }
        SkillEffect::UnsummonServitors => {
            for servitor in crate::game_loop::servitor::servitors_of(world, caster_oid) {
                crate::game_loop::servitor::unsummon(world, servitor);
            }
        }
        SkillEffect::Ride { npc_id } => {
            if world
                .objects
                .has_component::<data::model::Player>(&target_oid)
            {
                let mount_type =
                    crate::game_loop::admin::mounts::mount_type_of(world, *npc_id).unwrap_or(0);
                crate::game_loop::admin::mounts::mount(
                    world, target_oid, *npc_id, mount_type, false,
                );
            }
        }
        SkillEffect::SummonPet => {
            crate::game_loop::servitor::summon_pet(world, target_oid);
        }
        SkillEffect::SummonMulti {
            npc_id,
            life_time,
            consume_item_id,
            consume_item_count,
            summon_points,
        } => {
            crate::game_loop::servitor::summon_multi(
                world,
                target_oid,
                *npc_id,
                skill.id,
                *life_time,
                (*consume_item_id, *consume_item_count),
                *summon_points,
            );
        }
        SkillEffect::Summon {
            npc_id,
            life_time,
            consume_item_id,
            consume_item_count,
        } => {
            crate::game_loop::servitor::summon_servitor(
                world,
                target_oid,
                *npc_id,
                skill.id,
                *life_time,
                *consume_item_id,
                *consume_item_count,
            );
        }
        // A chance of -1 means always.
        SkillEffect::Unsummon { chance } => instant::unsummon(world, ctx, skill, *chance),
        SkillEffect::SacrificeSummon => {
            if crate::game_loop::servitor::owner_of(world, target_oid).is_none() {
                return;
            }
            for servitor in crate::game_loop::servitor::servitors_of(world, caster_oid) {
                crate::game_loop::npc::death::npc_do_die(world, servitor, servitor);
            }
            crate::game_loop::helpers::send_sm_bare_to_player(
                world,
                caster_oid,
                network::server_packets::sm_ids::YOUR_SERVITOR_HAS_VANISHED_YOU_LL_NEED_TO_SUMMON_A_NEW_ONE,
            );
        }
        _ => unreachable!("not an instant_summon effect"),
    }
}

pub(super) fn instant_control(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    effect: &SkillEffect,
) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    match effect {
        // The NPC AI picks its target from the most hated on each think, so
        // confusing it means making the bystander's hate dominant.
        SkillEffect::Confuse { chance } => {
            if !confuse_chance_passes(world, caster_oid, target_oid, skill, *chance) {
                return;
            }
            let Some(victim) = random_bystander(world, target_oid, caster_oid, false) else {
                return;
            };
            retarget_onto(world, target_oid, victim);
        }
        SkillEffect::RandomizeHate { chance } => {
            randomize_hate(world, caster_oid, target_oid, skill, *chance);
        }
        SkillEffect::Bluff { chance } => {
            bluff(world, caster_oid, target_oid, skill, *chance);
        }
        SkillEffect::TransferHate { chance } => {
            aggro::transfer_hate(world, caster_oid, target_oid, skill, *chance);
        }
        SkillEffect::Detection => control::detection(world, caster_oid, target_oid),
        SkillEffect::TargetCancel { chance } => {
            instant::dispel::target_cancel(world, ctx, skill, *chance);
        }
        SkillEffect::SkillTurning {
            chance,
            static_chance,
        } => {
            skill_turning(
                world,
                caster_oid,
                target_oid,
                skill,
                *chance,
                *static_chance,
            );
        }
        SkillEffect::TargetMeProbability { chance } => {
            target_me(world, caster_oid, target_oid, skill, Some(*chance));
        }
        SkillEffect::GetAgro => aggro::get_agro(world, caster_oid, target_oid),
        SkillEffect::AddHate { power } => add_hate(world, caster_oid, target_oid, *power),
        SkillEffect::DeleteHate { chance } => delete_hate(
            world,
            caster_oid,
            target_oid,
            skill,
            *chance,
            HateOf::Everyone,
        ),
        SkillEffect::DeleteHateOfMe { chance } => {
            delete_hate(
                world,
                caster_oid,
                target_oid,
                skill,
                *chance,
                HateOf::Caster,
            );
        }
        SkillEffect::DeleteTopAgro { chance } => {
            aggro::delete_top_agro(world, caster_oid, target_oid, skill, *chance);
        }
        _ => unreachable!("not an instant_control effect"),
    }
}

pub(super) fn instant_movement(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    effect: &SkillEffect,
) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    match effect {
        // The knock-down form is not instant: it fires when the skill lands.
        SkillEffect::KnockBack {
            distance,
            knock_down,
            fly_type,
            timing,
        } => {
            if !*knock_down && confuse_chance_passes(world, caster_oid, target_oid, skill, 100) {
                knock_back(
                    world, caster_oid, target_oid, *distance, false, *fly_type, *timing,
                );
            }
        }
        SkillEffect::PullBack { fly_type, timing } => {
            if confuse_chance_passes(world, caster_oid, target_oid, skill, 100) {
                pull_back(world, caster_oid, target_oid, *fly_type, *timing);
            }
        }
        SkillEffect::Blink {
            angle,
            range,
            fly_type,
            timing,
        } => {
            blink(world, target_oid, *angle, *range, *fly_type, *timing);
        }
        SkillEffect::BlinkSwap => summoning::blink_swap(world, caster_oid, target_oid),
        SkillEffect::CallParty => {
            call_party(world, caster_oid);
        }
        SkillEffect::TeleportToPlayer => summoning::teleport_to_player(world, caster_oid),
        SkillEffect::CallTargetParty => {
            summoning::call_target_party(world, caster_oid, target_oid);
        }
        SkillEffect::TeleportToNpc { npc_id, party } => {
            summoning::teleport_to_npc(world, caster_oid, target_oid, *npc_id, *party);
        }
        SkillEffect::TeleportToTarget => {
            teleport_to_target(world, caster_oid, target_oid);
        }
        SkillEffect::FlyAway { radius } => {
            control::fly_away(world, caster_oid, target_oid, *radius);
        }
        SkillEffect::TeleportToSummon { max_distance } => {
            summoning::teleport_to_summon(world, caster_oid, target_oid, *max_distance);
        }
        SkillEffect::Escape { dest } => {
            if world
                .objects
                .has_component::<data::model::Player>(&target_oid)
                && crate::game_loop::events::may_teleport_away(world, target_oid)
            {
                escape_to(world, target_oid, *dest);
            }
        }
        SkillEffect::Teleport { x, y, z } => {
            if world
                .objects
                .has_component::<data::model::Player>(&target_oid)
                && crate::game_loop::events::may_teleport_away(world, target_oid)
            {
                crate::game_loop::space::instances::leave(world, target_oid);
                crate::game_loop::death::teleport_player_scattered(world, target_oid, *x, *y, *z);
            }
        }
        SkillEffect::CallPc {
            item_id,
            item_count,
        } => {
            call_pc_player(world, caster_oid, target_oid, *item_id, *item_count);
            call_pc(world, caster_oid, target_oid, skill);
        }
        _ => unreachable!("not an instant_movement effect"),
    }
}

pub(super) fn instant_skill_call(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    effect: &SkillEffect,
) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    match effect {
        SkillEffect::TriggerSkill { .. } => {
            triggers::call_skill::trigger_skill(world, caster_oid, target_oid, skill, effect);
        }
        SkillEffect::CallRandomSkill { skills } => {
            let (id, level) = *world.pick(skills);
            if let Some(called) = world.data.skill_data.get(id, level).cloned() {
                crate::game_loop::skills::cast::trigger_cast(world, caster_oid, target_oid, called);
            }
        }
        SkillEffect::AbnormalTimeChange {
            slots,
            time,
            debuff,
        } => {
            dispel::abnormal_time_change(world, target_oid, slots, *time, *debuff);
        }
        SkillEffect::CallLearnedSkill { skill_id } => {
            let known =
                crate::game_loop::skills::cast::known_skill_level(world, caster_oid, *skill_id)
                    .and_then(|level| {
                        let sub = world
                            .objects
                            .get_component::<data::model::components::skills::SkillEnchants>(
                                &caster_oid,
                            )
                            .and_then(|e| e.0.get(skill_id).copied())
                            .unwrap_or(0);
                        crate::game_loop::skills::skill_as_known(world, *skill_id, level, sub)
                    });
            if let Some(known) = known {
                crate::game_loop::skills::cast::trigger_cast(world, caster_oid, target_oid, known);
            }
        }
        SkillEffect::CallSkill {
            skill_id,
            skill_level,
            skill_level_scale_to,
            chance,
        } => triggers::call_skill::call_skill(
            world,
            caster_oid,
            target_oid,
            skill,
            *skill_id,
            *skill_level,
            *skill_level_scale_to,
            *chance,
        ),
        SkillEffect::ReuseSkillById { skill_id, amount } => {
            crate::game_loop::skills::cast::reuse_skill_by_id(
                world, caster_oid, *skill_id, *amount,
            );
        }
        SkillEffect::DispelBySlotMyself { dispel } => {
            dispel_by_slot_myself(world, target_oid, dispel);
        }
        SkillEffect::DispelAll => super::suppress::suppress_all(world, target_oid),
        SkillEffect::DispelBySlot { dispel } => {
            instant::dispel::dispel_by_slot(world, ctx, skill, dispel);
        }
        SkillEffect::DispelBySlotProbability { dispel, rate } => {
            instant::dispel::dispel_by_slot_probability(world, ctx, skill, dispel, *rate);
        }
        SkillEffect::DispelByCategory { slot, rate, max } => {
            dispel_by_category(world, target_oid, skill, *slot, *rate, *max);
        }
        SkillEffect::StealAbnormal { slot, rate, max } => {
            dispel::steal_abnormal(world, caster_oid, target_oid, skill, *slot, *rate, *max);
        }
        _ => unreachable!("not an instant_skill_call effect"),
    }
}

pub(super) fn instant_grant(world: &mut World, ctx: &CastCtx, skill: &Skill, effect: &SkillEffect) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    match effect {
        SkillEffect::ClassChange { index } => {
            if world
                .objects
                .has_component::<data::model::Player>(&target_oid)
            {
                world.scheduler.schedule(
                    world.tick + data::model::ticks::ms_to_ticks(500),
                    crate::game_loop::scheduler::ScheduledTask::ClassChange {
                        object_id: target_oid,
                        index: *index,
                    },
                );
            }
        }
        // The fame goes to the caster, not the target.
        SkillEffect::GiveFame { fame } => {
            let is_player = |oid: i32| world.objects.has_component::<data::model::Player>(&oid);
            if is_player(caster_oid)
                && is_player(target_oid)
                && !crate::game_loop::helpers::is_alike_dead(world, target_oid)
            {
                crate::game_loop::siege::set_fame_clamped(world, caster_oid, |f| f + *fame);
                crate::game_loop::character::player_info::send_user_info(world, caster_oid);
            }
        }
        SkillEffect::ConvertItem => crate::game_loop::items::convert_weapon(world, target_oid),
        SkillEffect::HairAccessorySet => {
            crate::game_loop::character::player_info::toggle_hair_accessory(
                world, caster_oid, target_oid,
            );
        }
        SkillEffect::FocusMomentum {
            amount,
            max_charges,
        } => {
            focus_momentum(world, target_oid, skill, *amount, *max_charges);
        }
        SkillEffect::FocusMaxMomentum => focus_max_momentum(world, target_oid),
        SkillEffect::FocusSouls { charge } => souls::focus_souls(world, target_oid, *charge),
        SkillEffect::GiveItem {
            item_id,
            item_count,
            item_enchant_level,
        } => {
            give_item(
                world,
                target_oid,
                *item_id,
                *item_count,
                *item_enchant_level,
            );
        }
        SkillEffect::GiveItemRandom { groups } => {
            give_item_random(world, target_oid, groups);
        }
        SkillEffect::GiveSp { sp } => give_sp(world, caster_oid, target_oid, *sp),
        SkillEffect::VitalityPointUp { value } => vitality_point_up(world, target_oid, *value),
        SkillEffect::RefuelAirship { value } => {
            crate::game_loop::space::clan_airships::refuel(world, caster_oid, *value);
        }
        SkillEffect::PkCount { amount } => pk_count(world, target_oid, *amount),
        SkillEffect::KarmaCount { amount, reset } => {
            karma_count(world, target_oid, *amount, *reset);
        }
        SkillEffect::GiveXp {
            xp,
            level,
            percentage,
        } => give_xp(world, caster_oid, target_oid, *xp, *level, *percentage),
        SkillEffect::ResetInstanceEntry { instance_ids } => {
            reset_instance_entry(world, caster_oid, instance_ids);
        }
        SkillEffect::ChangeAppearance { part, value } => {
            change_appearance(world, target_oid, *part, *value);
        }
        SkillEffect::SendSystemMessageToClan { message_id } => {
            send_system_message_to_clan(world, target_oid, *message_id);
        }
        SkillEffect::AddTeleportBookmarkSlot { amount } => {
            crate::game_loop::character::bookmarks::add_slots(world, target_oid, *amount);
        }
        SkillEffect::AddPcCafePoints { amount } => {
            crate::game_loop::character::pc_cafe::add_points(world, target_oid, *amount);
        }
        SkillEffect::SetSkill {
            skill_id,
            skill_level,
        } => {
            set_skill(world, target_oid, *skill_id, *skill_level);
        }
        SkillEffect::GiveRecommendation { amount } => {
            crate::game_loop::character::reco::apply_give_recommendation(
                world, caster_oid, target_oid, *amount,
            );
        }
        SkillEffect::OpenRecipeBook { dwarven } => {
            open_recipe_book(world, caster_oid, *dwarven);
        }
        _ => unreachable!("not an instant_grant effect"),
    }
}

pub(super) fn instant_gathering(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    effect: &SkillEffect,
) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    match effect {
        SkillEffect::OpenDoor { chance, is_item } => {
            instant::open_door(world, ctx, skill, *chance, *is_item);
        }
        SkillEffect::OpenChest => instant::open_chest(world, ctx),
        SkillEffect::Spoil => {
            apply_spoil(world, caster_oid, target_oid, skill);
        }
        SkillEffect::Sweeper => {
            apply_sweeper(world, caster_oid, target_oid);
        }
        SkillEffect::Plunder => {
            gathering::apply_plunder(world, caster_oid, target_oid, skill);
        }
        SkillEffect::Sow => {
            apply_sow(world, caster_oid, target_oid);
        }
        SkillEffect::Harvesting => {
            apply_harvesting(world, caster_oid, target_oid);
        }
        SkillEffect::ConsumeBody => {
            apply_consume_body(world, caster_oid, target_oid);
        }
        _ => unreachable!("not an instant_gathering effect"),
    }
}

pub(super) fn instant_siege(world: &mut World, ctx: &CastCtx, skill: &Skill, effect: &SkillEffect) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    match effect {
        SkillEffect::FlipBlock => {
            crate::game_loop::events::block_checker::flip(world, caster_oid, target_oid);
        }
        SkillEffect::CreateHeadquarter { advanced } => {
            crate::game_loop::siege::place_siege_flag(world, caster_oid, *advanced);
        }
        SkillEffect::TakeCastleStart => crate::game_loop::siege::doors::announce_engraving_start(
            world, caster_oid, target_oid, skill.id,
        ),
        SkillEffect::TakeCastle { side } => {
            crate::game_loop::siege::engrave(world, caster_oid, target_oid, *side);
        }
        SkillEffect::TakeFort => {
            crate::game_loop::fort::flags::display(world, caster_oid);
        }
        SkillEffect::TakeFortStart => {
            crate::game_loop::fort::flags::announce_display(world, caster_oid);
        }
        _ => unreachable!("not an instant_siege effect"),
    }
}

pub(super) fn instant_on_start(
    world: &mut World,
    ctx: &CastCtx,
    _skill: &Skill,
    effect: &SkillEffect,
) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    match effect {
        // The night modifiers are written by `night_stats::refresh_one`, run
        // here so that a cast at night takes effect at once.
        SkillEffect::NightStatModify { .. } => {
            let night = data::model::game_time::is_night_at(commons::util::now_millis());
            crate::game_loop::stats::night_stats::refresh_one(world, target_oid, night);
        }
        SkillEffect::SkillEvasion { magic_type, amount } => {
            // An NPC may have no `StatModifiers`: insert one first, or the
            // write is silently lost.
            let mut mods = world
                .objects
                .get_component::<StatModifiers>(&target_oid)
                .cloned()
                .unwrap_or_default();
            mods.skill_evasion
                .entry(*magic_type)
                .or_default()
                .push(*amount);
            world.objects.add_components(&target_oid, mods);
        }
        SkillEffect::TransferDamageToPlayer => {
            if crate::game_loop::helpers::is_playable(world, target_oid)
                && world
                    .objects
                    .has_component::<data::model::Player>(&caster_oid)
            {
                world.objects.add_components(
                    &target_oid,
                    data::model::components::combat::TransferDamageTo(caster_oid),
                );
            }
        }
        // The holder cannot stand up while the effect runs.
        SkillEffect::Relax { .. } | SkillEffect::ChameleonRest { .. } => {
            if world
                .objects
                .has_component::<data::model::Player>(&target_oid)
                && !crate::game_loop::character::sit_stand::is_sitting(world, target_oid)
            {
                crate::game_loop::character::sit_stand::sit_down(world, target_oid);
            }
        }
        _ => unreachable!("not an instant_on_start effect"),
    }
}

fn faced_off(world: &World, caster_oid: i32, target_oid: i32) -> bool {
    caster_oid != target_oid
        && world
            .objects
            .has_component::<data::model::Player>(&target_oid)
        && crate::game_loop::skills::abnormal::flags_of(world, target_oid)
            & data::model::skill::effect_flag::FACEOFF
            != 0
}

/// The skill list is sent here, or the new skill stays invisible until relog.
fn set_skill(world: &mut World, player_oid: i32, skill_id: i32, skill_level: i32) {
    if world.data.skill_data.get(skill_id, skill_level).is_none() {
        return;
    }
    let Some(book) = world
        .objects
        .get_component_mut::<data::model::components::skills::SkillBook>(&player_oid)
    else {
        return;
    };
    if book
        .0
        .get(&skill_id)
        .is_some_and(|&have| have >= skill_level)
    {
        return;
    }
    book.0.insert(skill_id, skill_level);
    crate::game_loop::stats::passive_skills::recompute_conditioned_passives(world, player_oid);
    refresh_skill_list(world, player_oid);
}
