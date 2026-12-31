use super::CastCtx;
use crate::game_loop::skills::effects;
use crate::game_loop::world::World;
use crate::game_loop::{helpers, npc};
use data::model::components::stats::{CombatStats, Vitals};
use data::model::formulas;
use data::model::skill::Skill;
use network::server_packets::{SmParam, sm_ids};

pub(in crate::game_loop::skills) fn blow(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
    chance_boost: f64,
    critical_chance: Option<f64>,
    backstab: bool,
) {
    use data::model::components::space::Position as PosComp;
    let CastCtx {
        caster_oid,
        target_oid,
        ss,
        ..
    } = *ctx;
    let (Some(a), Some(t)) = (
        world.objects.get_component::<PosComp>(&caster_oid).copied(),
        world.objects.get_component::<PosComp>(&target_oid).copied(),
    ) else {
        return;
    };
    let position = data::model::movement::get_position(a.x, a.y, t.x, t.y, t.heading);

    if backstab && position == data::model::movement::Position::Front {
        return;
    }

    let (p_atk, random_dmg, blow_rate_mod) = {
        let cs = world.objects.get_component::<CombatStats>(&caster_oid);
        let p_atk = cs.map_or(0.0, |c| c.p_atk);
        let random_dmg = cs.map_or(0, |c| c.random_dmg);
        let blow_rate_mod =
            helpers::stat_mul(world, caster_oid, data::model::stats::Stat::BlowRate);
        (p_atk, random_dmg, blow_rate_mod)
    };
    // The raw weapon `critRate`: no DEX bonus and no finalizing. A bare-handed
    // player uses the fist weapon's.
    let weapon_crit = {
        let rhand = crate::game_loop::combat::attack::active_weapon_id(world, caster_oid);
        let rhand = crate::game_loop::combat::attack::weapon_or_fists(world, caster_oid, rhand);
        let from_weapon = (rhand != 0)
            .then(|| world.data.item_data.item_stats(rhand))
            .flatten()
            .and_then(|st| {
                st.bonuses
                    .iter()
                    .find(|(s, _)| *s == data::model::stats::Stat::CriticalRate)
                    .map(|(_, v)| *v)
            });
        from_weapon.unwrap_or_else(|| {
            if let Some(p) = world
                .objects
                .get_component::<data::model::Player>(&caster_oid)
            {
                world
                    .data
                    .player_templates
                    .get(p.class_id)
                    .map_or(4.0, |t| f64::from(t.base_crit_rate))
            } else {
                npc::npc_template(world, caster_oid).map_or(4.0, |t| t.base_crit_rate)
            }
        })
    };

    let landed = formulas::physical::calc_blow_success(
        weapon_crit,
        position,
        crate::game_loop::combat::crit_rate_position_mul(world, caster_oid, position),
        a.z,
        t.z,
        chance_boost,
        blow_rate_mod,
        world.cfg.character.blow_rate_chance_limit,
        world.roll(100),
    );
    if !landed {
        return;
    }
    if helpers::is_alike_dead(world, caster_oid) {
        return;
    }

    let defence = effects::defence_after_shield(
        world,
        caster_oid,
        target_oid,
        effects::target_p_def(world, target_oid),
        false,
    );
    let rand_roll = if random_dmg > 0 {
        world.roll(2 * random_dmg + 1) - random_dmg
    } else {
        0
    };
    let mut damage = match defence {
        None => 1.0,
        Some(defence) => {
            let mut d = formulas::physical::calc_blow_damage(
                p_atk,
                power + effects::rolls::skill_power_add(world, caster_oid),
                defence,
                position,
                formulas::physical::random_damage_multiplier(rand_roll),
                ss,
                crate::game_loop::combat::shots_bonus_of(world, caster_oid),
                crate::game_loop::combat::blow_crit_damage(world, caster_oid, target_oid, position),
            );
            d *= effects::attribute_mod(world, caster_oid, target_oid, skill);
            d *= effects::skill_trait_mod_raw(world, caster_oid, target_oid, skill);
            d *= effects::pvp_pve_bonus(world, caster_oid, target_oid, Some(skill));
            d
        }
    };
    // The double is rolled after the blow damage, so a perfect block's 1 can
    // double to 2.
    if let Some(cc) = critical_chance
        && effects::roll_physical_skill_crit(world, caster_oid, cc)
    {
        damage *= 2.0;
    }
    // The cast has already spent its souls, so this reads what is left.
    if critical_chance.is_none()
        && skill.soul_max_consume_count > 0
        && world
            .objects
            .has_component::<data::model::Player>(&caster_oid)
    {
        let souls =
            effects::souls::charged_souls(world, caster_oid).min(skill.soul_max_consume_count);
        damage *= 1.0 + f64::from(souls) * 0.048;
    }
    effects::apply_skill_damage(
        world,
        caster_oid,
        target_oid,
        effects::SkillHit {
            damage,
            crit: true,
            direct_to_hp: backstab,
            over_hit: skill.over_hit,
            skill_id: skill.id,
            cast_range: skill.cast_range,
            ..Default::default()
        },
    );
}

pub(in crate::game_loop::skills) fn lethal(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    full_lethal: f64,
    half_lethal: f64,
) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    if world
        .objects
        .get_component::<data::model::Player>(&caster_oid)
        .is_some_and(|p| !p.access_level_def(&world.data).give_damage)
    {
        return;
    }
    let target_level = effects::creature_level(world, target_oid);
    if skill.magic_level < target_level - 6 {
        return;
    }
    // `is_raid_npc` covers grand bosses too.
    let is_raid = npc::is_raid_npc(world, target_oid);
    if is_raid
        || world
            .objects
            .has_component::<data::model::door::Door>(&target_oid)
        || world
            .objects
            .has_component::<data::model::components::combat::NotLethalable>(&target_oid)
    {
        return;
    }
    if crate::game_loop::skills::abnormal::is_hp_blocked(world, target_oid) {
        return;
    }
    if crate::game_loop::skills::abnormal::duelist_fury_shields(world, caster_oid, target_oid) {
        return;
    }
    let caster_client = helpers::client_for_player(world, caster_oid).or_else(|| {
        crate::game_loop::servitor::owner_of(world, caster_oid)
            .and_then(|owner| helpers::client_for_player(world, owner))
    });
    let is_player_target = world
        .objects
        .get_component::<data::model::Player>(&target_oid)
        .is_some();
    let hp_target = !is_player_target
        && (npc::npc_template(world, target_oid)
            .is_some_and(data::npc_data::NpcTemplate::is_monster)
            || crate::game_loop::servitor::owner_of(world, target_oid).is_some());
    let lethal_amod = effects::attribute_mod(world, caster_oid, target_oid, skill)
        * effects::calc_general_trait_bonus(world, caster_oid, target_oid, skill.trait_type, false);
    let resist = helpers::stat_add(
        world,
        target_oid,
        data::model::stats::Stat::InstantKillResist,
    );
    if f64::from(world.roll(100)) < resist {
        let recipient = |oid: i32| {
            if world.objects.has_component::<data::model::Player>(&oid) {
                Some(oid)
            } else {
                crate::game_loop::servitor::owner_of(world, oid)
            }
        };
        let (target_name, caster_name) = (
            effects::creature_name(world, target_oid),
            effects::creature_name(world, caster_oid),
        );
        if let Some(to) = recipient(target_oid) {
            helpers::send_sm_to_player(
                world,
                to,
                sm_ids::C1_HAS_EVADED_C2_S_ATTACK,
                &[
                    SmParam::Text(target_name),
                    SmParam::Text(caster_name.clone()),
                ],
            );
        }
        if let Some(to) = recipient(caster_oid) {
            helpers::send_sm_to_player(
                world,
                to,
                sm_ids::C1_S_ATTACK_WENT_ASTRAY,
                &[SmParam::Text(caster_name)],
            );
        }
        return;
    }
    if f64::from(world.roll(100)) < full_lethal * lethal_amod {
        if is_player_target {
            if let Some(v) = world
                .objects
                .get_component_mut::<data::model::components::stats::PlayerVitals>(&target_oid)
            {
                v.cur_cp = 1.0;
            }
            if let Some(v) = world.objects.get_component_mut::<Vitals>(&target_oid) {
                v.cur_hp = 1.0;
            }
            helpers::send_sm_bare_to_player(world, target_oid, sm_ids::LETHAL_STRIKE);
        } else if hp_target && let Some(v) = world.objects.get_component_mut::<Vitals>(&target_oid)
        {
            v.cur_hp = 1.0;
        }
        effects::broadcast_vitals(world, target_oid);
        if let Some(client_id) = caster_client {
            helpers::send_sm_bare_to_client(world, client_id, sm_ids::HIT_WITH_LETHAL_STRIKE);
        }
    } else if f64::from(world.roll(100)) < half_lethal * lethal_amod {
        if is_player_target {
            if let Some(v) = world
                .objects
                .get_component_mut::<data::model::components::stats::PlayerVitals>(&target_oid)
            {
                v.cur_cp = 1.0;
            }
            helpers::send_sm_bare_to_player(world, target_oid, sm_ids::HALF_KILL);
            helpers::send_sm_bare_to_player(
                world,
                target_oid,
                sm_ids::YOUR_CP_WAS_DRAINED_BECAUSE_YOU_WERE_HIT_WITH_A_HALF_KILL_SKILL,
            );
        } else if hp_target && let Some(v) = world.objects.get_component_mut::<Vitals>(&target_oid)
        {
            v.cur_hp *= 0.5;
        }
        effects::broadcast_vitals(world, target_oid);
        if let Some(client_id) = caster_client {
            helpers::send_sm_bare_to_client(world, client_id, sm_ids::HALF_KILL);
        }
    }
    // A second counter roll for the same cast, not a duplicate; it runs even
    // when nothing lethal happened.
    crate::game_loop::skills::effects::damage::calc_counter_attack(
        world, caster_oid, target_oid, skill.id, false,
    );
}

pub(in crate::game_loop::skills) fn energy_attack(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
    critical_chance: f64,
    p_def_mod: f64,
    charge_consume: i32,
    ignore_shield_defence: bool,
) {
    let CastCtx {
        caster_oid,
        target_oid,
        ss,
        ..
    } = *ctx;
    let Some(cur) = world
        .objects
        .get_component::<data::model::Player>(&caster_oid)
        .map(|p| p.charges)
    else {
        return;
    };
    let charge = charge_consume.min(cur);
    effects::charges::decrease_charges(world, caster_oid, charge);
    let p_atk = world
        .objects
        .get_component::<CombatStats>(&caster_oid)
        .map_or(0.0, |c| c.p_atk);
    let level_mod = effects::level_mod_of(world, caster_oid);
    let base_defence = effects::target_p_def(world, target_oid) * p_def_mod;
    let defence = effects::defence_after_shield(
        world,
        caster_oid,
        target_oid,
        base_defence,
        ignore_shield_defence,
    );
    let crit = effects::roll_physical_skill_crit(world, caster_oid, critical_chance);
    let energy_charges_boost = 1.0 + f64::from(charge) * 0.1;
    let damage = match defence {
        None => 1.0,
        Some(defence) => {
            formulas::physical::calc_physical_skill_damage(
                p_atk,
                1.0,
                defence,
                1.0,
                power + effects::rolls::skill_power_add(world, caster_oid),
                level_mod,
                1.0,
                crit,
                crate::game_loop::combat::crit_damage_skill(world, caster_oid, target_oid, false),
                formulas::physical::skill_ss_mod(
                    ss,
                    crate::game_loop::combat::shots_bonus_of(world, caster_oid),
                ),
                false,
            ) * energy_charges_boost
                * effects::attribute_mod(world, caster_oid, target_oid, skill)
                * effects::skill_trait_mod_raw(world, caster_oid, target_oid, skill)
                * effects::pvp_pve_bonus(world, caster_oid, target_oid, Some(skill))
        }
    };
    let damage = (damage * effects::rolls::skill_power_mul(world, caster_oid, false)).max(0.0);
    effects::apply_skill_damage(
        world,
        caster_oid,
        target_oid,
        effects::SkillHit {
            damage,
            crit,
            over_hit: skill.over_hit,
            skill_id: skill.id,
            cast_range: skill.cast_range,
            ..Default::default()
        },
    );
}
