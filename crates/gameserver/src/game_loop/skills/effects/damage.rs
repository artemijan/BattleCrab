use super::calc_general_trait_bonus;
use super::calc_weakness_bonus;
use super::calc_weapon_trait_bonus;
use super::creature_name;
use super::level_mod_of;
use super::pvp_pve_bonus;
use super::roll_physical_skill_crit;
use super::rolls::skill_power_add;
use super::rolls::skill_power_mul;
use crate::game_loop::{helpers, npc, skills};
use commons::number::ToNumber;
use data::model::components;
use data::model::components::stats::{CombatStats, Vitals};

use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::formulas;
use data::model::skill::Skill;
use data::model::skill::active_buff::ActiveBuff;
use data::model::skill::effects::SkillEffect;
use network::server_packets;

/// `None` is a perfect block, which callers turn into a flat 1 damage.
pub(crate) fn defence_after_shield(
    world: &mut World,
    attacker_oid: i32,
    target_oid: i32,
    base_defence: f64,
    ignore_shield_defence: bool,
) -> Option<f64> {
    if ignore_shield_defence {
        return Some(base_defence);
    }
    let (shield_def, _, _, _) = crate::game_loop::combat::shield_stats(world, target_oid);
    match crate::game_loop::combat::roll_shield_use(world, attacker_oid, target_oid) {
        formulas::physical::SHIELD_PERFECT => None,
        formulas::physical::SHIELD_SUCCEED => Some(base_defence + shield_def),
        _ => Some(base_defence),
    }
}

pub(crate) fn target_p_def(world: &World, target_oid: i32) -> f64 {
    if let Some(cs) = world
        .objects
        .get_component::<components::stats::CombatStats>(&target_oid)
    {
        return cs.p_def;
    }
    world
        .objects
        .get_component::<data::model::door::Door>(&target_oid)
        .and_then(|d| world.data.door_data.get(d.door_id))
        .map_or(1.0, |t| f64::from(t.p_def).max(1.0))
}

/// An invulnerable trait zeroes the general term; here 0 counts as 1, because
/// invulnerability applies at the landing roll. The weapon term applies only
/// when `physical`.
pub(crate) fn skill_trait_mod(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    physical: bool,
) -> f64 {
    let weapon = if physical {
        calc_weapon_trait_bonus(world, caster_oid, target_oid)
    } else {
        1.0
    };
    let general = calc_general_trait_bonus(world, caster_oid, target_oid, skill.trait_type, true);
    let general = if general == 0.0 { 1.0 } else { general };
    weapon * general * calc_weakness_bonus(world, caster_oid, target_oid, skill.trait_type)
}

/// Unlike [`skill_trait_mod`], keeps a 0 general trait, so an invulnerable
/// trait zeroes the damage.
pub(crate) fn skill_trait_mod_raw(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
) -> f64 {
    calc_weapon_trait_bonus(world, caster_oid, target_oid)
        * calc_general_trait_bonus(world, caster_oid, target_oid, skill.trait_type, true)
        * calc_weakness_bonus(world, caster_oid, target_oid, skill.trait_type)
}

/// With no skill element, the attacker's strongest POWER stat picks the
/// element; if none, the result is 1.0.
pub(crate) fn attribute_mod(world: &World, caster_oid: i32, target_oid: i32, skill: &Skill) -> f64 {
    attribute_mod_of(
        world,
        caster_oid,
        target_oid,
        skill
            .attribute_type
            .map(|el| (el, f64::from(skill.attribute_value))),
    )
}

pub(crate) fn attribute_mod_no_skill(world: &World, caster_oid: i32, target_oid: i32) -> f64 {
    attribute_mod_of(world, caster_oid, target_oid, None)
}

fn attribute_mod_of(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill_element: Option<(data::model::stats::Element, f64)>,
) -> f64 {
    let (attack, element) = match skill_element {
        Some((el, value)) => (element_stat(world, caster_oid, el, false) + value, el),
        None => match attack_element(world, caster_oid) {
            Some(el) => (element_stat(world, caster_oid, el, false), el),
            None => return 1.0,
        },
    };
    let defence = element_stat(world, target_oid, element, true);
    formulas::land_rate::calc_attribute_bonus(attack, defence)
}

/// A servitor answers with its owner's elements.
fn element_holder(world: &World, oid: i32) -> i32 {
    crate::game_loop::servitor::owner_of(world, oid).unwrap_or(oid)
}

fn attack_element(world: &World, oid: i32) -> Option<data::model::stats::Element> {
    let oid = element_holder(world, oid);
    if let Some(mods) = world
        .objects
        .get_component::<components::stats::StatModifiers>(&oid)
    {
        return data::model::attributes::attack_element(mods);
    }
    data::model::attributes::strongest_attack(|el| element_stat(world, oid, el, false).to_i32())
}

/// Returns (attack element name, attack value, defence values in
/// [`Element::ALL`](data::model::stats::Element::ALL) order).
pub(crate) fn element_readout(world: &World, oid: i32) -> (&'static str, i32, [i32; 6]) {
    use data::model::stats::Element;
    let attack = attack_element(world, oid);
    let defence = Element::ALL.map(|el| element_stat(world, oid, el, true).to_i32());
    (
        attack.map_or("NONE", |el| el.into_str()),
        attack.map_or(0, |el| element_stat(world, oid, el, false).to_i32()),
        defence,
    )
}

fn element_stat(
    world: &World,
    oid: i32,
    element: data::model::stats::Element,
    defence: bool,
) -> f64 {
    let oid = element_holder(world, oid);
    let stat = element.attribute_stat(defence);
    let base = npc::npc_template(world, oid).map_or(0.0, |t| {
        if defence {
            f64::from(t.base_element_res[element.index()])
        } else {
            match t.base_attack_element {
                Some((el, v)) if el == element => f64::from(v),
                _ => 0.0,
            }
        }
    });
    if let Some(mods) = world
        .objects
        .get_component::<components::stats::StatModifiers>(&oid)
    {
        return f64::from(data::model::attributes::element_value(
            mods, element, defence, base,
        ));
    }
    let (add, mul) = npc_buff_stat(world, oid, stat);
    f64::from((base * mul + add).to_i32())
}

/// One stat's `(add, mul)` folded from an NPC's or a summon's active buffs —
/// they keep no `StatModifiers`, so what a buff puts on them is read here.
pub(crate) fn npc_buff_stat(world: &World, oid: i32, stat: data::model::stats::Stat) -> (f64, f64) {
    let (mut add, mut mul) = (0.0, 1.0);
    if let Some(buffs) = world
        .objects
        .get_component::<components::skills::Buffs>(&oid)
    {
        for b in &buffs.0 {
            for m in &b.effects {
                if m.stat == stat {
                    match m.mode {
                        data::model::stats::StatModifierType::Diff => add += m.amount,
                        data::model::stats::StatModifierType::Per => mul *= 1.0 + m.amount / 100.0,
                    }
                }
            }
        }
    }
    (add, mul)
}

/// 0.0 for an object with no `CombatStats`, such as a caster that has left the
/// world.
pub(crate) fn caster_m_atk(world: &World, caster_oid: i32) -> f64 {
    world.comp_or(caster_oid, 0.0, |c: &CombatStats| c.m_atk)
}

pub(crate) fn target_m_def(world: &World, target_oid: i32) -> f64 {
    if let Some(cs) = world
        .objects
        .get_component::<components::stats::CombatStats>(&target_oid)
    {
        return cs.m_def;
    }
    if let Some(m_def) = world
        .objects
        .get_component::<data::model::door::Door>(&target_oid)
        .and_then(|d| world.data.door_data.get(d.door_id))
        .map(|t| f64::from(t.m_def).max(1.0))
    {
        return m_def;
    }
    1.0
}

/// Only non-magic skills with cast range up to 40 can be countered, never `DoT`
/// ticks. The weapon, trait and attribute bonuses are read as (attacker,
/// target) although the counter damage flows the other way, with no weakness
/// bonus and no `== 0 ? 1` guard.
pub(crate) fn calc_counter_attack(
    world: &mut World,
    attacker_oid: i32,
    target_oid: i32,
    skill_id: i32,
    is_dot: bool,
) {
    const MELEE_ATTACK_RANGE: i32 = 40;
    if is_dot {
        return;
    }
    let Some(skill) = skills::skill_by_id(world, skill_id, 1) else {
        return;
    };
    if skill.magic_type == 1 || skill.cast_range > MELEE_ATTACK_RANGE {
        return;
    }
    if helpers::is_dead(world, target_oid) {
        return;
    }
    let chance = helpers::stat_add(
        world,
        target_oid,
        data::model::stats::Stat::VengeanceSkillPhysicalDamage,
    );
    if f64::from(world.roll(100)) >= chance {
        return;
    }
    let (target_p_atk, attacker_p_def) = (
        world
            .objects
            .get_component::<components::stats::CombatStats>(&target_oid)
            .map_or(0.0, |c| c.p_atk),
        world
            .objects
            .get_component::<components::stats::CombatStats>(&attacker_oid)
            .map_or(0.0, |c| c.p_def)
            .max(1.0),
    );
    let counter = (target_p_atk * 873.0 / attacker_p_def)
        * calc_weapon_trait_bonus(world, attacker_oid, target_oid)
        * calc_general_trait_bonus(world, attacker_oid, target_oid, skill.trait_type, true)
        * attribute_mod(world, attacker_oid, target_oid, &skill);
    if counter <= 0.0 {
        return;
    }
    let (attacker_name, target_name) = (
        creature_name(world, attacker_oid),
        creature_name(world, target_oid),
    );
    helpers::send_sm_to_player(
        world,
        target_oid,
        server_packets::sm_ids::YOU_COUNTERED_C1_S_ATTACK,
        &[server_packets::SmParam::Text(attacker_name)],
    );
    helpers::send_sm_to_player(
        world,
        attacker_oid,
        server_packets::sm_ids::C1_IS_PERFORMING_A_COUNTERATTACK,
        &[server_packets::SmParam::Text(target_name)],
    );
    crate::game_loop::combat::apply_physical_damage(
        world,
        target_oid,
        attacker_oid,
        counter,
        crate::game_loop::combat::DamageHit {
            cast_range: skill.cast_range,
            skill_id: skill.id,
            overload: true,
            ..crate::game_loop::combat::DamageHit::SKILL
        },
    );
}

#[derive(Clone, Copy, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent facts of one hit, named so that call sites cannot transpose them"
)]
pub(crate) struct SkillHit {
    pub damage: f64,
    pub crit: bool,
    pub is_magic: bool,
    pub over_hit: bool,
    /// Only a `DoT` tick sets this: it still applies through `HP_BLOCK`.
    pub is_dot: bool,
    pub skill_id: i32,
    /// A positive cast range zeroes a hit on a player the caster cannot see.
    pub cast_range: i32,
    pub direct_to_hp: bool,
}

pub(crate) fn apply_skill_damage(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    hit: SkillHit,
) {
    let SkillHit {
        damage,
        crit,
        is_magic,
        over_hit,
        is_dot,
        skill_id,
        cast_range,
        direct_to_hp,
    } = hit;
    let hit = crate::game_loop::combat::DamageHit {
        dot: is_dot,
        skill: true,
        magic: is_magic,
        critical: crit,
        reflect: false,
        cast_range,
        skill_id,
        overload: false,
        direct_to_hp,
    };
    let damage = crate::game_loop::combat::do_attack_multipliers(
        world, caster_oid, target_oid, damage, is_dot,
    );
    record_overhit(world, caster_oid, target_oid, over_hit);
    if crate::game_loop::npc::fake_player::spares(world, caster_oid, target_oid) {
        return;
    }
    // Counterattacks happen before the damage lands.
    calc_counter_attack(world, caster_oid, target_oid, skill_id, is_dot);
    // A reflected magic skill lands on the caster and the target takes nothing.
    // Magic here means the skill's `magic_type` 1, not this hit's `is_magic`.
    let skill_is_magic = skills::skill_by_id(world, skill_id, 1).is_some_and(|s| s.magic_type == 1);
    if !is_dot && skill_is_magic && !helpers::is_dead(world, target_oid) {
        let chance = helpers::stat_value(
            world,
            target_oid,
            data::model::stats::Stat::VengeanceSkillMagicDamage,
            0.0,
        );
        if chance > f64::from(world.roll(100)) {
            crate::game_loop::combat::apply_physical_damage(
                world,
                target_oid,
                caster_oid,
                damage,
                crate::game_loop::combat::DamageHit {
                    magic: true,
                    reflect: true,
                    ..hit
                },
            );
            return;
        }
    }

    if world
        .objects
        .has_component::<data::model::door::Door>(&target_oid)
    {
        crate::game_loop::combat::apply_door_damage(
            world,
            caster_oid,
            target_oid,
            damage.to_i32(),
            hit,
        );
        return;
    }
    if !world
        .objects
        .has_component::<data::model::Player>(&target_oid)
        && npc::npc_template(world, target_oid).is_none()
    {
        return;
    }

    // The skill id rides on the world during the hit so that quest `onAttack`
    // can read it.
    world.quest_attack_skill = Some(skill_id);
    crate::game_loop::combat::apply_attack_hit(world, caster_oid, target_oid, damage, hit);
    world.quest_attack_skill = None;
}

pub(crate) fn apply_buff_to_npc(
    world: &mut World,
    target_oid: i32,
    buff: ActiveBuff,
    skill_id: i32,
) {
    let has_visuals = !buff.abnormal_visuals.is_empty();
    match world
        .objects
        .get_component_mut::<components::skills::Buffs>(&target_oid)
    {
        Some(b) => {
            let verdict = data::model::player_buffs::stacking_verdict(
                &world.data,
                b,
                skill_id,
                buff.skill_level,
                &buff.abnormal_type,
                buff.abnormal_level,
                buff.effector_oid,
            );
            let mut buff = buff;
            match verdict {
                Some(v) => {
                    if v.lands_hidden {
                        buff.in_use = false;
                    }
                    for &idx in &v.hidden {
                        b.0[idx].in_use = false;
                    }
                    for &idx in v.removed.iter().rev() {
                        b.0.remove(idx);
                    }
                }
                None => b.0.retain(|x| x.skill_id != skill_id),
            }
            b.0.push(buff);
            data::model::player_buffs::unhide_buffs(b);
        }
        None => return,
    }
    refresh_after_npc_buff(world, target_oid, has_visuals);
}

pub(super) fn refresh_after_npc_buff(world: &mut World, target_oid: i32, has_visuals: bool) {
    let changed = recompute_npc_buffed_stats(world, target_oid);
    if has_visuals {
        crate::game_loop::npc::object_info::update_abnormal_visual_effects(world, target_oid);
    }
    super::icons::update_effect_icons(world, target_oid);
    broadcast_target_buffs(world, target_oid);
    if changed {
        broadcast_npc_modified_stats(world, target_oid);
    }
}

pub(crate) fn broadcast_npc_modified_stats(world: &mut World, oid: i32) {
    crate::game_loop::space::position::stop_if_halted(world, oid);
    npc::introduce_npc(world, oid);
}

pub(crate) fn refresh_summon_info(world: &mut World, target_oid: i32) {
    let Some(owner) = crate::game_loop::servitor::owner_of(world, target_oid) else {
        return;
    };
    crate::game_loop::servitor::show_summon(world, owner, target_oid);
}

pub(crate) fn broadcast_target_buffs(world: &mut World, target_oid: i32) {
    let now = world.tick;
    let pkt = match world
        .objects
        .get_component::<components::skills::Buffs>(&target_oid)
    {
        Some(buffs) => network::enter_world::ex_abnormal_status_update_from_target(
            target_oid,
            buffs,
            &world.data.skill_data,
            now,
        ),
        None => return,
    };
    for oid in crate::game_loop::combat::target::players_targeting(world, target_oid) {
        helpers::send_to_player(world, oid, pkt.clone());
    }
}

/// Returns whether a stat the client is shown has changed.
pub(crate) fn recompute_npc_buffed_stats(world: &mut World, target_oid: i32) -> bool {
    let Some(npc_id) = npc::npc_id_of(world, target_oid) else {
        return false;
    };
    let Some(t) = world.data.npc_data.get(npc_id) else {
        return false;
    };
    let shown = |world: &World| {
        let c = world
            .objects
            .get_component::<components::stats::CombatStats>(&target_oid)
            .copied()
            .unwrap_or_default();
        let s = world
            .objects
            .get_component::<components::stats::Speeds>(&target_oid)
            .map(|s| {
                [
                    s.run_spd,
                    s.walk_spd,
                    s.swim_run_spd,
                    s.swim_walk_spd,
                    s.move_multiplier,
                ]
            });
        let v = world
            .objects
            .get_component::<Vitals>(&target_oid)
            .map(|v| (v.max_hp, v.max_mp));
        (
            [c.p_atk, c.m_atk, c.p_def, c.m_def, c.crit_hit, c.m_crit_hit],
            [
                c.p_atk_spd,
                c.m_atk_spd,
                c.evasion,
                c.accuracy,
                c.magic_evasion,
                c.magic_accuracy,
            ],
            s,
            v,
        )
    };
    let before = shown(world);
    // Champion and raid multipliers must go into the recompute, or the first
    // buff strips them.
    let champion_mods = data::model::npc_stats::NpcStatMods::of(
        &world.cfg,
        world
            .objects
            .get_component::<data::model::npc::Npc>(&target_oid)
            .is_some_and(|n| n.champion),
        t.is_raid() || crate::game_loop::npc::minions::is_raid_minion(world, target_oid),
    );
    let shared = crate::game_loop::servitor::ability_change_pump(world, target_oid);
    let transformed =
        crate::game_loop::admin::transforms::npc_transformed_template(world, target_oid, t);
    let (t, champion_mods) = match &transformed {
        Some((form, level_mod)) => (
            form,
            data::model::npc_stats::NpcStatMods {
                level_mod: *level_mod,
                ..champion_mods
            },
        ),
        None => (t, champion_mods),
    };
    crate::game_loop::npc::recompute_npc_stats(
        &mut world.objects,
        &world.data,
        target_oid,
        t,
        champion_mods,
        shared,
    );
    shown(world) != before
}

/// Call on every buff apply or remove: `recalculate_stats` does not cover max
/// HP/MP/CP. Current values are only clamped down, and the caller broadcasts
/// `UserInfo`.
pub(crate) fn recompute_max_vitals(world: &mut World, oid: i32) {
    use data::model::components::stats::{PlayerVitals, StatModifiers, Vitals};
    use data::model::inventory::Inventory;
    let Some(p) = world.objects.get_component::<data::model::Player>(&oid) else {
        return;
    };
    let (level, class_id, base_class_id) = (p.level, p.class_id, p.base_class_id);
    let t = world
        .data
        .player_templates
        .get_or_base(class_id, base_class_id)
        .cloned()
        .unwrap_or_default();
    let (max_hp, max_mana, max_combat) = {
        let Some(mods) = world.objects.get_component::<StatModifiers>(&oid) else {
            return;
        };
        let Some(base) = world
            .objects
            .get_component::<data::model::components::stats::BaseStats>(&oid)
        else {
            return;
        };
        let inv = world.objects.get_component::<Inventory>(&oid);
        (
            data::model::max_vitals::calc_max_hp(&world.data, &t, base, level, inv, mods),
            data::model::max_vitals::calc_max_mp(&world.data, &t, base, level, inv, mods),
            data::model::max_vitals::calc_max_cp(&world.data, &t, base, level, mods),
        )
    };
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&oid) {
        v.max_hp = max_hp.to_i32();
        v.max_mp = max_mana.to_i32();
        if v.cur_hp > max_hp {
            v.cur_hp = max_hp;
        }
        if v.cur_mp > max_mana {
            v.cur_mp = max_mana;
        }
    }
    if let Some(pv) = world.objects.get_component_mut::<PlayerVitals>(&oid) {
        pv.max_cp = max_combat.to_i32();
        if pv.cur_cp > max_combat {
            pv.cur_cp = max_combat;
        }
    }
}

/// Both the delay to the first tick and the interval, in game ticks (100 ms). 0
/// when `ticks <= 0`: nothing is scheduled.
pub(crate) fn dot_interval_ticks(ticks: i32, ratio_ms: i64) -> u64 {
    if ticks <= 0 || ratio_ms <= 0 {
        return 0;
    }
    (ticks.to_u64() * ratio_ms.to_u64()) / crate::game_loop::TICK.as_millis().to_u64()
}

pub(crate) fn dot_tick_damage(power: f64, ticks: i32, ratio_ms: i64) -> f64 {
    power * (f64::from(ticks) * ratio_ms.to_f64()) / 1000.0
}

/// One recurring task per skill drives all its `DoT` effects, at the cadence of
/// the first one.
pub(crate) fn schedule_dam_over_time(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    chain: u64,
) {
    let interval = skill
        .effects
        .iter()
        .find_map(|e| match e {
            SkillEffect::DamOverTime { ticks, .. }
            | SkillEffect::DamOverTimePercent { ticks, .. }
            | SkillEffect::MagicalDamageOverTime { ticks, .. }
            | SkillEffect::HealOverTime { ticks, .. }
            | SkillEffect::ManaDamOverTime { ticks, .. }
            | SkillEffect::MpConsumePerLevel { ticks, .. }
            | SkillEffect::Relax { ticks, .. }
            | SkillEffect::ChameleonRest { ticks, .. }
            | SkillEffect::ManaHealOverTime { ticks, .. }
            | SkillEffect::RecoverVitalityInPeaceZone { ticks, .. }
            | SkillEffect::Fear { ticks }
            | SkillEffect::FakeDeath { ticks, .. }
            | SkillEffect::CallSkillOnActionTime { ticks, .. }
            | SkillEffect::Synergy { ticks, .. }
            | SkillEffect::SkillTurningOverTime { ticks, .. }
                if *ticks > 0 =>
            {
                Some(dot_interval_ticks(
                    *ticks,
                    world.cfg.character.effect_tick_ratio_ms,
                ))
            }
            _ => None,
        })
        .unwrap_or(0);
    if interval == 0 {
        return;
    }
    world.scheduler.schedule(
        world.tick + interval,
        ScheduledTask::DamOverTimeTick {
            caster: caster_oid,
            target: target_oid,
            skill_id: skill.id,
            skill_level: skill.level,
            chain,
        },
    );
}

/// An older chain for the same target and skill ends at its next tick.
pub(crate) fn new_tick_chain(
    world: &mut World,
    target_oid: i32,
    skill_id: i32,
    effector_oid: i32,
) -> u64 {
    use data::model::components::skills::TickChains;
    if !world.objects.has_component::<TickChains>(&target_oid) {
        world
            .objects
            .add_components(&target_oid, TickChains::default());
    }
    world
        .objects
        .get_component_mut::<TickChains>(&target_oid)
        .map_or(0, |c| {
            c.next += 1;
            c.live.insert((skill_id, effector_oid), c.next);
            c.next
        })
}

/// 0 until the skill has landed through the effect pipeline.
#[cfg(test)]
pub(crate) fn tick_chain(world: &World, target_oid: i32, skill_id: i32) -> u64 {
    world
        .objects
        .get_component::<data::model::components::skills::TickChains>(&target_oid)
        .and_then(|c| {
            c.live
                .iter()
                .filter(|((id, _), _)| *id == skill_id)
                .map(|(_, v)| *v)
                .max()
        })
        .unwrap_or(0)
}

pub(crate) fn tick_chain_owner(
    world: &World,
    target_oid: i32,
    skill_id: i32,
    chain: u64,
) -> Option<i32> {
    let effector = world
        .objects
        .get_component::<data::model::components::skills::TickChains>(&target_oid)?
        .live
        .iter()
        .find(|((id, _), v)| *id == skill_id && **v == chain)
        .map(|((_, effector), _)| *effector)?;
    world
        .objects
        .get_component::<components::skills::Buffs>(&target_oid)?
        .0
        .iter()
        .any(|b| b.skill_id == skill_id && b.effector_oid == effector)
        .then_some(effector)
}

pub(crate) fn tick_chain_live(world: &World, target_oid: i32, skill_id: i32, chain: u64) -> bool {
    tick_chain_owner(world, target_oid, skill_id, chain).is_some()
}

pub(crate) fn restamp_effector(
    world: &mut World,
    object_id: i32,
    skill_id: i32,
    from: i32,
    to: i32,
) {
    let Some(expires_at_tick) = world
        .objects
        .get_component_mut::<components::skills::Buffs>(&object_id)
        .and_then(|b| {
            b.0.iter_mut()
                .find(|x| x.skill_id == skill_id && x.effector_oid == from)
        })
        .map(|entry| {
            entry.effector_oid = to;
            entry.expires_at_tick
        })
    else {
        return;
    };
    if let Some(c) = world
        .objects
        .get_component_mut::<data::model::components::skills::TickChains>(&object_id)
        && let Some(chain) = c.live.remove(&(skill_id, from))
    {
        c.live.insert((skill_id, to), chain);
    }
    if expires_at_tick != u64::MAX {
        world.scheduler.schedule(
            expires_at_tick,
            ScheduledTask::BuffExpire {
                player_object_id: object_id,
                skill_id,
                effector_oid: to,
            },
        );
    }
}

pub(crate) fn broadcast_vitals(world: &mut World, target_oid: i32) {
    if let Some(v) = world
        .objects
        .get_component::<components::stats::Vitals>(&target_oid)
        .copied()
    {
        helpers::send_to_player(
            world,
            target_oid,
            server_packets::status_update(
                target_oid,
                true,
                0,
                &[
                    (
                        server_packets::status_update_type::CUR_HP,
                        v.cur_hp.to_i32(),
                    ),
                    (
                        server_packets::status_update_type::CUR_MP,
                        v.cur_mp.to_i32(),
                    ),
                ],
            ),
        );
    }
    crate::game_loop::party::notify_party_vitals(world, target_oid);
}

#[derive(Clone, Copy)]
pub(crate) enum PhysicalSkill<'a> {
    Damage {
        abnormals: &'a [String],
        abnormal_damage_mod: f64,
        abnormal_power_mod: f64,
        races: &'a [data::enums::Race],
        race_modifier: f64,
    },
    /// At full HP the HP term is 0, so a healthy caster's hit does nothing.
    HpLink,
    Soul {
        souls: i32,
    },
    WeaponBonus {
        bonus: f64,
    },
    /// The hit is cut so that the target keeps at least `save_hp` percent of
    /// its max HP.
    SaveHp {
        save_hp: f64,
    },
}

/// Crit is rolled per effect, not once per cast. A perfect shield block deals 1
/// and skips every kind's tail.
#[allow(clippy::too_many_arguments)]
pub(crate) fn physical_attack(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    ss: bool,
    power: f64,
    p_atk_mod: f64,
    p_def_mod: f64,
    critical_chance: f64,
    ignore_shield_defence: bool,
    kind: PhysicalSkill<'_>,
) {
    let (p_atk, level_mod, random_dmg) = {
        let cs = world
            .objects
            .get_component::<components::stats::CombatStats>(&caster_oid);
        let p_atk = cs.map_or(0.0, |c| c.p_atk);
        let random_dmg = cs.map_or(0, |c| c.random_dmg);
        (p_atk, level_mod_of(world, caster_oid), random_dmg)
    };
    // `p_def_mod` applies before the shield add, so the shield's sDef is not
    // scaled.
    let base_defence = target_p_def(world, target_oid) * p_def_mod;
    let defence = defence_after_shield(
        world,
        caster_oid,
        target_oid,
        base_defence,
        ignore_shield_defence,
    );
    let crit = roll_physical_skill_crit(world, caster_oid, critical_chance);
    let rand_roll = if random_dmg > 0 {
        world.roll(2 * random_dmg + 1) - random_dmg
    } else {
        0
    };
    let damage = match defence {
        None => 1.0,
        Some(defence) => {
            let abnormal_hit = match kind {
                PhysicalSkill::Damage { abnormals, .. } => {
                    has_any_abnormal(world, target_oid, abnormals)
                }
                _ => false,
            };
            let (power, abnormal_damage) = match kind {
                PhysicalSkill::Damage {
                    abnormal_damage_mod,
                    abnormal_power_mod,
                    ..
                } if abnormal_hit => (power * abnormal_power_mod, abnormal_damage_mod),
                _ => (power, 1.0),
            };
            let power = power + skill_power_add(world, caster_oid);
            let ranged = crate::game_loop::combat::ranged::is_ranged(
                crate::game_loop::combat::ranged::attack_type(world, caster_oid),
            );
            let traits = match kind {
                PhysicalSkill::Damage { .. } | PhysicalSkill::WeaponBonus { .. } => {
                    skill_trait_mod(world, caster_oid, target_oid, skill, true)
                }
                PhysicalSkill::HpLink
                | PhysicalSkill::Soul { .. }
                | PhysicalSkill::SaveHp { .. } => {
                    skill_trait_mod_raw(world, caster_oid, target_oid, skill)
                }
            };
            let damage = formulas::physical::calc_physical_skill_damage(
                p_atk,
                p_atk_mod,
                defence,
                1.0,
                power,
                level_mod,
                formulas::physical::random_damage_multiplier(rand_roll),
                crit,
                crate::game_loop::combat::crit_damage_skill(world, caster_oid, target_oid, false),
                formulas::physical::skill_ss_mod(
                    ss,
                    crate::game_loop::combat::shots_bonus_of(world, caster_oid),
                ),
                ranged,
            ) * abnormal_damage
                * attribute_mod(world, caster_oid, target_oid, skill)
                * traits
                * skill_power_mul(world, caster_oid, false)
                * pvp_pve_bonus(world, caster_oid, target_oid, Some(skill));
            match kind {
                PhysicalSkill::Damage {
                    races,
                    race_modifier,
                    ..
                } => {
                    let damage =
                        if crate::game_loop::skills::conditions::state::race_of(world, target_oid)
                            .is_some_and(|r| races.contains(&r))
                        {
                            damage * race_modifier
                        } else {
                            damage
                        };
                    let crit_add = if crit {
                        crate::game_loop::combat::crit_damage_add_skill(
                            world, caster_oid, target_oid, false,
                        )
                    } else {
                        0.0
                    };
                    damage + crit_add
                }
                PhysicalSkill::HpLink => {
                    let v = world
                        .objects
                        .get_component::<components::stats::Vitals>(&caster_oid)
                        .copied();
                    match v {
                        Some(v) if v.max_hp > 0 => {
                            damage * (-((v.cur_hp * 2.0) / f64::from(v.max_hp)) + 2.0)
                        }
                        _ => damage,
                    }
                }
                PhysicalSkill::Soul { souls } => damage * (1.0 + f64::from(souls) * 0.048),
                PhysicalSkill::WeaponBonus { bonus } => damage * bonus,
                PhysicalSkill::SaveHp { .. } => damage,
            }
        }
    };
    // A target already under the `save_hp` line makes the cut negative; floor
    // it at 0 or the hit heals a player.
    let damage = match kind {
        PhysicalSkill::Damage { .. } => damage.max(1.0),
        PhysicalSkill::SaveHp { save_hp } => {
            match world
                .objects
                .get_component::<components::stats::Vitals>(&target_oid)
            {
                Some(v) => {
                    let min_hp = f64::from(v.max_hp) * save_hp / 100.0;
                    if v.cur_hp - damage < min_hp {
                        (v.cur_hp - min_hp).max(0.0)
                    } else {
                        damage
                    }
                }
                None => damage,
            }
        }
        _ => damage,
    };
    apply_skill_damage(
        world,
        caster_oid,
        target_oid,
        SkillHit {
            damage,
            crit,
            over_hit: skill.over_hit,
            skill_id: skill.id,
            cast_range: skill.cast_range,
            ..Default::default()
        },
    );
}

pub(crate) fn has_any_abnormal(world: &World, target_oid: i32, abnormals: &[String]) -> bool {
    !abnormals.is_empty()
        && world
            .objects
            .get_component::<components::skills::Buffs>(&target_oid)
            .is_some_and(|b| b.0.iter().any(|e| abnormals.contains(&e.abnormal_type)))
}

/// Only arms the over-hit: the excess is settled at the HP cut in
/// `combat::npc_receive_damage`, and a blow that does not kill disarms it.
pub(crate) fn record_overhit(world: &mut World, caster_oid: i32, target_oid: i32, over_hit: bool) {
    use data::model::components::combat::Overhit;
    if !over_hit
        || !crate::game_loop::npc::npc_template(world, target_oid)
            .is_some_and(data::npc_data::NpcTemplate::is_attackable_class)
    {
        return;
    }
    world.objects.add_components(
        &target_oid,
        Overhit {
            damage: 0.0,
            attacker: caster_oid,
        },
    );
}

/// HP off the top: no CP soak, no damage events, no modifiers.
pub(crate) fn real_damage(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    power: f64,
    per: bool,
) {
    use crate::game_loop::combat::is_npc_oid;
    use data::model::components::stats::Vitals;
    if helpers::is_dead(world, target_oid)
        || world
            .objects
            .has_component::<data::model::door::Door>(&target_oid)
        || npc::is_raid_npc(world, target_oid)
    {
        return;
    }
    if crate::game_loop::skills::abnormal::is_hp_blocked(world, target_oid)
        || crate::game_loop::combat::damage_message::is_invul(world, target_oid)
    {
        return;
    }
    if is_npc_oid(target_oid)
        && crate::game_loop::servitor::owner_of(world, target_oid).is_none()
        && !npc::npc_template(world, target_oid)
            .is_some_and(data::npc_data::NpcTemplate::is_attackable_class)
    {
        return;
    }
    if crate::game_loop::npc::fake_player::spares(world, caster_oid, target_oid) {
        return;
    }
    let cur_hp = world
        .objects
        .get_component::<Vitals>(&target_oid)
        .map_or(0.0, |v| v.cur_hp);
    let damage = if per {
        (cur_hp * power) / 100.0
    } else {
        let resist = helpers::stat_mul(
            world,
            target_oid,
            data::model::stats::Stat::RealDamageResist,
        );
        power - (power * (resist.min(1.8) - 1.0))
    };
    if damage > 0.0 {
        let undying = crate::game_loop::combat::damage_message::is_undying(world, target_oid);
        let new_hp = (cur_hp - damage).max(if undying { 1.0 } else { 0.0 });
        if let Some(v) = world.objects.get_component_mut::<Vitals>(&target_oid) {
            v.cur_hp = new_hp;
        }
        super::broadcast_vitals(world, target_oid);
        let is_player = world
            .objects
            .has_component::<data::model::Player>(&target_oid);
        if new_hp < 0.5 {
            if is_player {
                crate::game_loop::death::player_do_die(world, target_oid, caster_oid);
            } else {
                npc::death::npc_do_die(world, target_oid, caster_oid);
            }
        }
    }
    if world
        .objects
        .has_component::<data::model::Player>(&caster_oid)
    {
        crate::game_loop::combat::send_damage_message(
            world,
            caster_oid,
            target_oid,
            damage.to_i32(),
            crate::game_loop::combat::DamageHit {
                magic: skill.magic_type == 1,
                cast_range: skill.cast_range,
                skill_id: skill.id,
                ..crate::game_loop::combat::DamageHit::SKILL
            },
        );
        crate::game_loop::olympiad::matches::add_damage(
            world,
            caster_oid,
            target_oid,
            damage.to_i32(),
        );
    }
}
