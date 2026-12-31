//! The instant-effect families behind [`super::apply_instant_effects`]: its
//! effect `match` routes each [`SkillEffect`] to one of these by kind, and
//! each runs that effect's arm. The arms are the original ones verbatim, with
//! the loop's `continue` (skip to the next effect) rewritten as `return`,
//! which is equivalent because the match was the last statement in the
//! effect loop.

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

/// The damage effects: the magic and physical attacks, blows, drains,
/// `Lethal` and `RealDamage`.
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
        // `MagicalAttackMp.instant()` — drain the target's **MP**, not HP.
        // Distinct from `MagicalAttack` in three ways: its own
        // `calcManaDam` formula (target max MP is a multiplier), a
        // per-skill `criticalLimit` cap on a crit, and its own
        // `calcSuccess` gate (`calcMagicAffected`).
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
        // `_weaponBonus.get(effector.getAttackType())`: a bare-handed
        // player's attack type is its fist template's NONE, an unarmed
        // NPC's its `<attack type>`.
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
        // `PhysicalSoulDamage.instant` — player casters only; the souls
        // come out of the **charges** pool (`min(soulMaxConsumeCount,
        // getCharges())`), and a refused `decreaseCharges` reports the
        // skill unusable and lands nothing.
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
            // `FatalBlow`: `power += abnormalPower` against a target
            // carrying any of its abnormal types.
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
        // `DeathLink.instant` — Curse Death Link (1159). The power scales
        // with how close the **caster** is to death:
        // `power × (2 − 2·curHp/maxHp)` — ×2 at 0 HP, ×0 at full, so
        // casting it healthy does literally nothing.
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

/// The restoring effects: the HP/MP/CP heals, the MP-restore family, the
/// revive proposal and the HP rebalances.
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
        // The MP-restore family (`ManaHeal`, `ManaHealByLevel`,
        // `ManaHealPercent`, `Mp`) — see `control::mana_heal`/`restore_mp`.
        SkillEffect::ManaHeal { .. } if faced_off(world, caster_oid, target_oid) => {}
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
        SkillEffect::ManaHealByLevel { .. } if faced_off(world, caster_oid, target_oid) => {}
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
        // `Resurrection.instant` → `Player.reviveRequest`: this does not
        // revive anyone. It *proposes* a revive and puts a `ConfirmDlg` on
        // the corpse's screen; the actual revive happens in the answer
        // handler (`death::handle_revive_answer`).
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
        // `CpHealPercent.instant` — a share of the target's **max CP**,
        // clamped by `getMaxRecoverableCp()`. Java bails on a dead target,
        // a door and an HP-blocked one (the last is not a typo: the CP heal
        // reads `isHpBlocked`).
        SkillEffect::CpHealPercent { power } => instant::heal::cp_heal_percent(world, ctx, *power),
        SkillEffect::CpHeal { power } => instant::heal::cp_heal(world, ctx, *power),
        SkillEffect::HpByLevel { power } => hp_by_level(world, caster_oid, *power),
        SkillEffect::HpCpHeal { .. } if faced_off(world, caster_oid, target_oid) => {}
        SkillEffect::HpCpHeal { power } => instant::heal::hp_cp_heal(world, ctx, skill, *power),
        SkillEffect::Heal { .. } if faced_off(world, caster_oid, target_oid) => {}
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
        // `Hp.instant` — a raw HP change. Java's guards are dead / door /
        // `isHpBlocked` / **isRaid**, the last of which the `Heal` family
        // does not have; the gain is clamped to the recoverable headroom
        // (`MAX_RECOVERABLE_HP`, so a Noblesse Harmony aura caps it), and a
        // `PER` amount is a share of **max** HP.
        //
        // Java also folds in `ADDITIONAL_POTION_HP` when the effect came
        // from a potion or elixir item; no skill on this dist grants that
        // stat, so the term is 1:1 with 0 and is not modelled.
        SkillEffect::Hp { amount, percent } => {
            instant::heal::hp(world, ctx, skill, *amount, *percent);
        }
        // `RebalanceHP.instant` — Balance Life (1043). Pool the HP of every
        // living party member (and their pets/servitors) inside the skill's
        // affect range, take the party's average HP *percentage*, and set
        // everyone to it. A redistribution, not a heal: the total is
        // unchanged, so it robs the healthy to save the dying.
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

/// Summons of every kind (servitors, pets, cubics, agathions, traps, NPCs,
/// mounts), pet food, and sending servitors away.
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
        // Pet food. Java branches on the *effected*: a pet's own bar is
        // filled through `servitor::apply_food_skill` (which targets the
        // pet, so it never arrives here), while a **player** — necessarily
        // a mounted one, since that is the only player-side food bar —
        // tops up the mount's gauge, by the `wyvern` param on a wyvern and
        // `ride` on anything else.
        SkillEffect::Feed { ride, wyvern, .. } => {
            let mount_type = world
                .objects
                .get_component::<data::model::Player>(&target_oid)
                .map_or(0, |p| p.mount_type);
            if mount_type != 0 {
                // `MountType.WYVERN` is ordinal 2 (see `mounts::Mount`).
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
        // `UnsummonServitors.instant`: each of the effector's servitors
        // aborts its swing and cast, drops its effects and is unsummoned.
        // Despawning the entity ends all four at once.
        SkillEffect::UnsummonServitors => {
            for servitor in crate::game_loop::servitor::servitors_of(world, caster_oid) {
                crate::game_loop::servitor::unsummon(world, servitor);
            }
        }
        SkillEffect::Ride { npc_id } => {
            // `if (!effected.isPlayer()) return; mount(_npcId, 0, false)`;
            // the mount type is `MountType.findByNpcId`, NONE for an id
            // in no mount category.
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
        // `SummonPet.instant` — the collar is already parked on the player.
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
        // `Summon.instant` — bring out a servitor. Java re-summons over any
        // existing one rather than stacking, which `summon_servitor`
        // handles.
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
        // `Unsummon.instant` — Erase (1395). `canStart` requires the
        // *effected* to be a summon, so the skill is aimed at the pet
        // rather than its owner, and the chance defaults to **-1**
        // ("always") rather than 100.
        SkillEffect::Unsummon { chance } => instant::unsummon(world, ctx, skill, *chance),
        // `SacrificeSummon`: `canStart` wants a summon as the effected;
        // then each of the effector's servitors drops its swing, cast and
        // effects and dies by its own hand, and the effector is told.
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

/// Confusion, bluff, target cancel, skill turning, detection and the hate
/// effects.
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
        // `Confuse.instant` — the victim turns on a random bystander.
        //
        // Java sets the victim's target and `AI_INTENTION_ATTACK` directly.
        // The ported NPC AI derives its attack target fresh from
        // `AggroList::most_hated` each think tick (no cached "current
        // target" to override), so — exactly as `GetAgro` already does —
        // the faithful equivalent is making the chosen bystander's hate
        // dominant. A confused *player* just gets their target swapped;
        // Java's player-side gate lives behind the `CONFUSED` flag, which
        // is unreachable on this dist (see `effect_flag::CONFUSED`).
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
        // `TargetCancel.instant` — roll `chance`, then drop the victim's
        // target and abort whatever they were doing (Java also sets the AI
        // to IDLE; the ported AI reaches the same state once the intent is
        // cleared).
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

/// The effects that move someone: knock-back, pull, blink, fly-away,
/// escape, the teleports and the party/player calls.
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
        // `KnockBack.instant` — the plain push, behind `calcSuccess`'s
        // `Formulas.calcProbability(100, …)`. The knock-down form is not
        // instant: it fires from `apply_continuous_effects` when the
        // skill lands.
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
        // `PullBack.instant`, behind `calcProbability(100, …)`.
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
        // `CallParty.instant` — Chant of Gate (1429). Every *other* party
        // member is pulled to the caster, each gated by CallPc's shared
        // `checkSummonTargetStatus`. Note there is no `ConfirmDlg` here:
        // unlike Summon Friend, Java teleports them outright.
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
        // `TeleportToTarget.instant` — the caster dashes behind the target.
        SkillEffect::TeleportToTarget => {
            teleport_to_target(world, caster_oid, target_oid);
        }
        SkillEffect::FlyAway { radius } => {
            control::fly_away(world, caster_oid, target_oid, *radius);
        }
        SkillEffect::TeleportToSummon { max_distance } => {
            summoning::teleport_to_summon(world, caster_oid, target_oid, *max_distance);
        }
        // `Escape.instant()` → `teleToLocation(TeleportWhereType)`. Players
        // only — nothing else carries the effect.
        SkillEffect::Escape { dest } => {
            if world
                .objects
                .has_component::<data::model::Player>(&target_oid)
                && crate::game_loop::events::may_teleport_away(world, target_oid)
            {
                escape_to(world, target_oid, *dest);
            }
        }
        // `Teleport.instant` — `teleToLocation(loc, true, null)`: out of the
        // instance, the landing scattered by `MaxOffsetOnTeleport`. The
        // destination Scrolls of Escape; players only, since nothing else
        // carries the effect.
        SkillEffect::Teleport { x, y, z } => {
            if world
                .objects
                .has_component::<data::model::Player>(&target_oid)
                && crate::game_loop::events::may_teleport_away(world, target_oid)
            {
                crate::game_loop::space::instances::teleport_out_scattered(
                    world, target_oid, *x, *y, *z,
                );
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

/// The effects that cast another skill, touch a reuse or an abnormal's time,
/// and the dispels.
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
            let (id, level) = skills[world.roll(skills.len() as i32) as usize];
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
        // `effector.getKnownSkill(_skillId)` → `triggerCast`. The known
        // skill is the enchanted instance when it is enchanted.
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

/// Grants to a character: items, exp/sp, fame, vitality, karma and PK counts,
/// momentum and souls, appearance, skills, slots and points.
pub(super) fn instant_grant(world: &mut World, ctx: &CastCtx, skill: &Skill, effect: &SkillEffect) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    match effect {
        // `ClassChange.instant`: on a player, the switch runs 500 ms later
        // (`ThreadPool.schedule(…, 500)`).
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
        // `GiveFame.instant`: both sides players, the effected not alike
        // dead, and the fame goes to the **effector**. `setFame` clamps
        // to `0..=MaxPersonalFamePoints`. Java sends nothing, so the fame
        // scroll's gain stays off the character window until some other
        // `UserInfo`; fixed: the effector gets one.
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
        // The appearance potions: one field, then `broadcastUserInfo`.
        SkillEffect::ChangeAppearance { part, value } => {
            change_appearance(world, target_oid, *part, *value);
        }
        // `SendSystemMessageToClan.instant` — the whole clan hears it.
        SkillEffect::SendSystemMessageToClan { message_id } => {
            send_system_message_to_clan(world, target_oid, *message_id);
        }
        SkillEffect::AddTeleportBookmarkSlot { amount } => {
            crate::game_loop::character::bookmarks::add_slots(world, target_oid, *amount);
        }
        SkillEffect::AddPcCafePoints { amount } => {
            crate::game_loop::character::pc_cafe::add_points(world, target_oid, *amount);
        }
        // `SetSkill.instant` — `addSkill(skill, true)`: granted and stored,
        // exactly as if it had been learned from a trainer.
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

/// Unlock (doors and chests) and the gathering effects: spoil, sweep,
/// plunder, sow, harvest and consume body.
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
        // `OpenDoor.instant` — the lock-picking half of Unlock (27).
        SkillEffect::OpenDoor { chance, is_item } => {
            instant::open_door(world, ctx, skill, *chance, *is_item);
        }
        // `OpenChest.instant` — the treasure-box half of Unlock (27), and a
        // *level* check rather than a chance roll: within 6 levels (5 above
        // 77) the box opens, otherwise it turns on you. Opening it kills the
        // chest with `setSpecialDrop()` + `setMustRewardExpSp(false)`, so it
        // rolls its own drop list and pays no exp.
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

/// The siege, fortress and Block Checker effects.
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
            // `HeadquarterCreate.instant`: the effector (an attacker clan
            // leader) plants the HQ flag. All the siege/leader/attacker/
            // flag-cap checks live in the engine (mirrors the effect body +
            // `BuildCampSkillCondition`).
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

/// The effects whose start this port runs at instant time: night stats,
/// skill evasion, damage transfer and sitting down.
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
        // `NightStatModify` grants nothing at instant time; the buff's
        // stored modifiers are (re)written by `night_stats::refresh_one`,
        // which runs here so a cast made *at* night takes effect at once
        // rather than at the next dawn.
        SkillEffect::NightStatModify { .. } => {
            let night = data::model::game_time::is_night_at(commons::util::now_millis());
            crate::game_loop::stats::night_stats::refresh_one(world, target_oid, night);
        }
        // `SkillEvasion.onStart` — `addSkillEvasionTypeValue(magicType,
        // amount)`. A per-bucket dodge chance, merged onto the *effected*
        // and unmerged by `handle_buff_expire`.
        SkillEffect::SkillEvasion { magic_type, amount } => {
            // A plain `if let … get_component_mut` would **silently
            // no-op** on a target that has no `StatModifiers` yet — NPCs
            // do not all carry one ([[l2r-conditional-writes-fail-open]]).
            // Insert-then-merge instead.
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
        // `TransferDamageToPlayer.onStart`: a playable under a player's
        // buff starts sending its share to that player.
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
        // `Relax.onStart` — the toggle seats its holder. Java calls
        // `sitDown(false)`: the un-toggleable form, so the player cannot
        // stand straight back up while the effect is running.
        // `Relax.onStart` / `ChameleonRest.onStart` — both sit the holder
        // down. (Java's NPC branch sets `AI_INTENTION_REST`; no NPC on this
        // dist carries either skill, so there is nothing to route there.)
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

/// `(effected != effector) && effected.isAffected(EffectFlag.FACEOFF)`: the
/// heals that refuse a gripped player someone else's healing.
fn faced_off(world: &World, caster_oid: i32, target_oid: i32) -> bool {
    caster_oid != target_oid
        && world
            .objects
            .has_component::<data::model::Player>(&target_oid)
        && crate::game_loop::skills::abnormal::flags_of(world, target_oid)
            & data::model::skill::effect_flag::FACEOFF
            != 0
}

/// `SetSkill.instant` — `effected.getActingPlayer().addSkill(skill, true)`.
///
/// Java's `addSkill(skill, store = true)` writes the skill to the character and
/// persists it; the *client* only learns about it on the next `sendSkillList()`,
/// which Java leaves to whatever ran the effect. This port sends it here
/// instead of relying on a caller to remember, because the alternative is a
/// skill that is real server-side but invisible in the window until relog.
fn set_skill(world: &mut World, player_oid: i32, skill_id: i32, skill_level: i32) {
    // `SkillData.getSkill(id, level) == null` returns: no book entry for a
    // skill that does not exist (id 0, the parser's default, included).
    if world.data.skill_data.get(skill_id, skill_level).is_none() {
        return;
    }
    let Some(book) = world
        .objects
        .get_component_mut::<data::model::components::skills::SkillBook>(&player_oid)
    else {
        // Not a player — Java's `if (!effected.isPlayer()) return`.
        return;
    };
    // Java's `addSkill` replaces by id, so a lower-level grant would *downgrade*
    // a skill the player already has further. Nothing on this dist can hit that
    // (the Ancient Books each gate on `OpSkill` for the preceding level), and
    // the guard is cheap insurance against a re-read book undoing progress.
    if book
        .0
        .get(&skill_id)
        .is_some_and(|&have| have >= skill_level)
    {
        return;
    }
    book.0.insert(skill_id, skill_level);
    // A granted passive has to start contributing now, not at the next login.
    crate::game_loop::stats::passive_skills::recompute_conditioned_passives(world, player_oid);
    refresh_skill_list(world, player_oid);
}
