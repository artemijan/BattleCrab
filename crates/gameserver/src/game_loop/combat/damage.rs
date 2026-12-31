use super::is_npc_oid;
use crate::game_loop::quests::DamageReturn;
use crate::game_loop::skills::cast::break_cast;
use crate::game_loop::space::position;
use crate::game_loop::world::World;
use crate::game_loop::{helpers, npc};
use commons::number::ToNumber;
use data::model::components::combat::Casting;
use data::model::components::stats::Vitals;
use data::model::formulas;
use data::model::stats::{BaseStat, Stat};
use network::server_packets::sm_ids;

pub(crate) mod npc_receive;
pub(crate) mod player_receive;
use npc_receive::npc_receive_damage;
use player_receive::player_receive_damage_ex;

#[derive(Debug, Clone, Copy, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the independent flags of Java's `reduceCurrentHp` overloads"
)]
pub(crate) struct DamageHit {
    pub dot: bool,
    pub skill: bool,
    pub magic: bool,
    pub critical: bool,
    pub reflect: bool,
    pub cast_range: i32,
    pub skill_id: i32,
    /// `Summon` and `Doppelganger` tell the owner about damage only for this
    /// form of the call; attack hits do not set it.
    pub overload: bool,
    /// The player's CP does not soak the hit.
    pub direct_to_hp: bool,
}

impl DamageHit {
    pub(crate) const SKILL: Self = Self {
        dot: false,
        skill: true,
        magic: false,
        critical: false,
        reflect: false,
        cast_range: 0,
        skill_id: 0,
        overload: false,
        direct_to_hp: false,
    };
}

fn cut_hp(vitals: &mut Vitals, amount: f64, undying: bool) -> bool {
    let floor = if undying { 1.0 } else { 0.0 };
    vitals.cur_hp = (vitals.cur_hp - amount).max(floor);
    let died = vitals.cur_hp < 0.5;
    if died {
        vitals.cur_hp = 0.0;
    }
    died
}

/// A GM attacker is exempt from `DAMAGE_LIMIT`; the PvP/PvE damage-taken stats
/// are each floored at -80%.
pub(crate) fn damage_taken(
    world: &World,
    attacker: i32,
    target: i32,
    amount: f64,
    hit: DamageHit,
) -> f64 {
    let mut amount = amount;
    if !helpers::is_gm(world, attacker) {
        let cap = helpers::stat_add(world, target, Stat::DamageLimit);
        if cap > 0.0 {
            amount = amount.min(cap);
        }
    }
    let taken = |stat: Stat| (100.0 + helpers::stat_add(world, target, stat).max(-80.0)) / 100.0;
    amount *= if helpers::is_playable(world, attacker) {
        taken(Stat::PvpDamageTaken)
    } else {
        taken(Stat::PveDamageTaken)
    };
    let attacker_npc = npc::npc_template(world, attacker);
    if attacker_npc.is_some_and(data::npc_data::NpcTemplate::is_raid)
        || npc::minions::is_raid_minion(world, attacker)
    {
        amount *= taken(Stat::PveDamageTakenRaid);
    } else if attacker_npc.is_some_and(data::npc_data::NpcTemplate::is_monster) {
        amount *= taken(Stat::PveDamageTakenMonster);
    }
    if !is_npc_oid(target)
        && !hit.dot
        && hit.skill
        && hit.cast_range > 0
        && let Some((from, to)) = position::positions_of(world, attacker, target)
        && !position::can_see_object(world, attacker, &from, target, &to)
    {
        amount = 0.0;
    }
    amount
}

pub(crate) fn gm_cannot_give_damage(world: &World, attacker: i32) -> bool {
    let player = if world
        .objects
        .has_component::<data::model::Player>(&attacker)
    {
        Some(attacker)
    } else {
        crate::game_loop::servitor::owner_of(world, attacker)
    };
    player
        .and_then(|p| world.objects.get_component::<data::model::Player>(&p))
        .is_some_and(|p| p.is_gm(&world.data) && !p.access_level_def(&world.data).give_damage)
}

pub(crate) fn fire_damage_events(
    world: &mut World,
    attacker: i32,
    target: i32,
    damage: f64,
    hit: DamageHit,
) -> Option<DamageReturn> {
    crate::game_loop::skills::effects::fire_damage_dealt_triggers(
        world, attacker, target, damage, hit,
    );
    crate::game_loop::skills::effects::fire_damage_received_triggers(
        world, target, attacker, damage, hit,
    );
    crate::game_loop::skills::effects::triggers::fire_death_blow_triggers(
        world, target, attacker, damage,
    );
    let script = crate::game_loop::quests::dispatch::notify_damage_received(
        world, target, attacker, damage, hit.skill,
    );
    script.or_else(|| {
        crate::game_loop::skills::effects::absorb_damage(world, target, attacker, damage, hit)
            .map(DamageReturn::Override)
    })
}

pub(crate) fn do_attack_multipliers(
    world: &World,
    attacker: i32,
    target: i32,
    damage: f64,
    is_dot: bool,
) -> f64 {
    let mut damage = damage;
    if !is_dot {
        let pos = |oid| {
            world
                .objects
                .get_component::<data::model::components::space::Position>(&oid)
                .copied()
        };
        if let (Some(a), Some(t)) = (pos(attacker), pos(target))
            && data::model::movement::get_position(a.x, a.y, t.x, t.y, t.heading)
                == data::model::movement::Position::Back
        {
            damage *= helpers::stat_mul(world, attacker, Stat::RearDamageRate);
        }
    }
    damage
}

/// The attacker's vampiric absorb runs before the damage and the target's
/// reflect after. Zone damage calls [`apply_physical_damage`] directly, so it
/// gets neither. `skill_magic` is `None` for an auto-attack. `is_dot` is the
/// exemption from `HP_BLOCK`.
pub(crate) fn apply_attack_damage(
    world: &mut World,
    attacker: i32,
    target: i32,
    damage: f64,
    is_dot: bool,
    critical: bool,
    skill_magic: Option<bool>,
    cast_range: i32,
) {
    let hit = DamageHit {
        dot: is_dot,
        skill: skill_magic.is_some(),
        magic: skill_magic == Some(true),
        critical,
        reflect: false,
        cast_range,
        skill_id: world.quest_attack_skill.unwrap_or(0),
        overload: false,
        direct_to_hp: false,
    };
    apply_attack_hit(world, attacker, target, damage, hit);
}

pub(crate) fn apply_attack_hit(
    world: &mut World,
    attacker: i32,
    target: i32,
    damage: f64,
    hit: DamageHit,
) {
    if crate::game_loop::npc::fake_player::spares(world, attacker, target) {
        return;
    }
    let skill_magic = hit.skill.then_some(hit.magic);
    super::npc_client_start_auto_attack(world, target);
    if attacker != target && world.objects.has_component::<data::model::Player>(&target) {
        crate::game_loop::servitor::defend_owner(world, target, attacker);
    }
    super::npc_client_start_auto_attack(world, attacker);
    absorb_damage_to_hp(world, attacker, target, damage, skill_magic);
    absorb_damage_to_mp(world, attacker, target, damage, skill_magic);
    apply_physical_damage(world, attacker, target, damage, hit);
    reflect_damage(world, attacker, target, damage, hit, skill_magic);
    attack_break(world, target, damage);
}

/// Absorb is capped by the attacker's missing recoverable HP and the victim's
/// current HP, then scaled by the victim's `ABSORB_DAMAGE_DEFENCE`.
fn absorb_damage_to_hp(
    world: &mut World,
    attacker: i32,
    target: i32,
    damage: f64,
    skill_magic: Option<bool>,
) {
    use data::model::components::stats::StatModifiers;
    // No DoT gate: a DoT tick absorbs too.
    if skill_magic.is_some() && !world.cfg.character.vampiric_attack_works_with_skills {
        return;
    }
    if skill_magic == Some(true)
        && crate::game_loop::skills::effects::blocks_life_drain(world, target)
    {
        return;
    }
    let is_pvp = helpers::is_playable(world, attacker)
        && (helpers::is_playable(world, target)
            || crate::game_loop::npc::fake_player::is_fake(world, target));
    if is_pvp && !world.cfg.character.vampiric_attack_affects_pvp {
        return;
    }

    let Some(absorb_percent) = roll_absorb(
        world,
        attacker,
        Stat::AbsorbDamagePercent,
        Stat::VampiricSum,
    ) else {
        return;
    };

    let Some(healer) = world.objects.get_component::<Vitals>(&attacker) else {
        return;
    };
    let recoverable =
        crate::game_loop::skills::effects::max_recoverable_hp(world, attacker, healer.max_hp);
    let missing = recoverable - healer.cur_hp;
    let victim_hp = world
        .objects
        .get_component::<Vitals>(&target)
        .map_or(0.0, |v| v.cur_hp);
    let mut absorbed = (absorb_percent * damage).min(missing).trunc();
    absorbed = absorbed.min(victim_hp.trunc());
    // A "resistance" here raises what can be drained; that is intended.
    absorbed *= data::model::stat_finalize::finalize(
        world
            .objects
            .get_component::<StatModifiers>(&target)
            .unwrap_or(&StatModifiers::default()),
        Stat::AbsorbDamageDefence,
        1.0,
    );
    if absorbed <= 0.0 {
        return;
    }
    helpers::absorb_into_hp(world, attacker, absorbed);
    crate::game_loop::skills::effects::broadcast_vitals(world, attacker);
}

fn roll_absorb(world: &World, attacker: i32, percent: Stat, sum: Stat) -> Option<f64> {
    let absorb_percent = helpers::stat_value(world, attacker, percent, 0.0);
    if absorb_percent <= 0.0 {
        return None;
    }
    let vampiric_sum = helpers::stat_value(world, attacker, sum, 0.0);
    let chance = (vampiric_sum / (absorb_percent * 100.0) / 100.0).min(1.0);
    (world.roll_f64() < chance).then_some(absorb_percent)
}

/// HP vampirism works with melee and needs a config for skills; MP vampirism is
/// the reverse.
fn absorb_damage_to_mp(
    world: &mut World,
    attacker: i32,
    target: i32,
    damage: f64,
    skill_magic: Option<bool>,
) {
    // No DoT gate: a DoT tick absorbs too.
    if skill_magic.is_none() && !world.cfg.character.mp_vampiric_attack_work_with_melee {
        return;
    }
    let is_pvp = helpers::is_playable(world, attacker)
        && (helpers::is_playable(world, target)
            || crate::game_loop::npc::fake_player::is_fake(world, target));
    if is_pvp && !world.cfg.character.mp_vampiric_attack_affects_pvp {
        return;
    }
    let Some(absorb_percent) = roll_absorb(
        world,
        attacker,
        Stat::AbsorbManaDamagePercent,
        Stat::MpVampiricSum,
    ) else {
        return;
    };
    let Some(drainer) = world.objects.get_component::<Vitals>(&attacker) else {
        return;
    };
    let (max_mp, cur_mp) = (f64::from(drainer.max_mp), drainer.cur_mp);
    let missing =
        crate::game_loop::helpers::stat_value(world, attacker, Stat::MaxRecoverableMp, max_mp)
            - cur_mp;
    let victim_mp = world
        .objects
        .get_component::<Vitals>(&target)
        .map_or(0.0, |v| v.cur_mp);
    let mut absorbed = (absorb_percent * damage).min(missing).trunc();
    absorbed = absorbed.min(victim_mp.trunc());
    if absorbed <= 0.0 {
        return;
    }
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&attacker) {
        v.cur_mp = (v.cur_mp + absorbed).min(f64::from(v.max_mp));
    }
    crate::game_loop::skills::effects::broadcast_vitals(world, attacker);
}

/// No reflect from a dead or HP-blocked target, on a `DoT` tick or on reflected
/// damage. Capped by the target's max HP, then by `mDef * 1.5` for magic or
/// `pDef` otherwise.
fn reflect_damage(
    world: &mut World,
    attacker: i32,
    target: i32,
    damage: f64,
    hit: DamageHit,
    skill_magic: Option<bool>,
) {
    use data::model::components::stats::{CombatStats, StatModifiers};
    if hit.dot || hit.reflect || damage <= 0.0 {
        return;
    }
    if helpers::is_dead(world, target)
        || crate::game_loop::skills::abnormal::is_hp_blocked(world, target)
    {
        return;
    }
    let target_is_player = !is_npc_oid(target);
    let limit = if target_is_player {
        world.cfg.character.player_reflect_percent_limit
    } else {
        world.cfg.character.non_player_reflect_percent_limit
    };
    let Some(mods) = world.objects.get_component::<StatModifiers>(&target) else {
        return;
    };
    let percent = data::model::stat_finalize::finalize(mods, Stat::ReflectDamagePercent, 0.0)
        - helpers::stat_value(world, attacker, Stat::ReflectDamagePercentDefense, 0.0);
    let percent = percent.min(limit);
    if percent <= 0.0 {
        return;
    }
    let mut reflected = ((percent / 100.0) * damage).trunc();
    let (max_hp, p_def, m_def) = {
        let v = world.objects.get_component::<Vitals>(&target);
        let cs = world.objects.get_component::<CombatStats>(&target);
        (
            v.map_or(0.0, |v| f64::from(v.max_hp)),
            cs.map_or(0.0, |c| c.p_def),
            cs.map_or(0.0, |c| c.m_def),
        )
    };
    reflected = reflected.min(max_hp);
    // The magic cap truncates to an integer.
    reflected = if skill_magic == Some(true) {
        reflected.min(m_def * 1.5)
    } else {
        reflected.min(p_def)
    }
    .trunc();
    if reflected <= 0.0 {
        return;
    }
    apply_attack_hit(
        world,
        target,
        attacker,
        reflected,
        DamageHit {
            reflect: true,
            ..hit
        },
    );
}

pub(crate) fn apply_physical_damage(
    world: &mut World,
    attacker: i32,
    target: i32,
    damage: f64,
    hit: DamageHit,
) {
    let landed = if is_npc_oid(target) {
        npc_receive_damage(world, target, attacker, damage, hit)
    } else {
        if damage > 0.0 && world.cfg.character.fake_death_damage_stand {
            crate::game_loop::skills::effects::break_fake_death_on_damage(world, target);
        }
        let damage = match fire_damage_events(world, attacker, target, damage, hit) {
            Some(DamageReturn::Terminate) => return,
            Some(DamageReturn::Override(d)) => d,
            None => damage,
        };
        let damage = damage_taken(world, attacker, target, damage, hit);
        // The invul gate comes after the events, which see a blocked hit too,
        // and before the damage message, which reports it.
        if hit.dot || !crate::game_loop::skills::abnormal::is_hp_blocked(world, target) {
            let reaches_breaks = !helpers::is_dead(world, target)
                && !crate::game_loop::commerce::offline_trade::is_damage_immune(world, target)
                && !crate::game_loop::skills::abnormal::fury_unfaced(world, target, attacker);
            if !hit.dot && reaches_breaks {
                crate::game_loop::skills::effects::try_break_stun(world, target);
                crate::game_loop::skills::effects::try_break_real_target(world, target);
            }
            player_receive_damage_ex(world, target, attacker, damage, hit);
        }
        Some(damage)
    };
    if let Some(amount) = landed {
        super::send_damage_message(world, attacker, target, amount.to_i32(), hit);
        crate::game_loop::olympiad::matches::add_damage(world, attacker, target, amount.to_i32());
    }
    if is_npc_oid(target) {
        crate::game_loop::siege::siege_flag_was_hit(world, target);
    }
    if hit.overload {
        super::damage_message::creature_received_damage(world, target, attacker, damage.to_i32());
    }
}

fn attack_break(world: &mut World, target: i32, damage: f64) {
    let is_raid = crate::game_loop::npc::npc_template(world, target)
        .is_some_and(data::npc_data::NpcTemplate::is_raid)
        || crate::game_loop::npc::minions::is_raid_minion(world, target);
    let attacking_now = world
        .objects
        .get_component::<data::model::components::combat::AttackState>(&target)
        .is_some_and(|st| st.attack_end_tick > world.tick);
    let cast_branch = world.cfg.character.alt_game_cancel_cast
        && world
            .objects
            .get_component::<Casting>(&target)
            .is_some_and(|c| !c.0.launched);
    let bow_branch = world.cfg.character.alt_game_cancel_bow
        && attacking_now
        && world
            .data
            .item_data
            .weapon_type(super::attack::active_weapon_id(world, target))
            == data::item_data::kinds::WeaponType::Bow;
    let breakable = !is_raid
        && (cast_branch || bow_branch)
        && !crate::game_loop::skills::cast::trigger::is_channeling(world, target)
        && !crate::game_loop::skills::abnormal::has_abnormal_type(world, target, "DC_MOD")
        && !crate::game_loop::skills::abnormal::is_hp_blocked(world, target);
    if !breakable {
        return;
    }
    let men = match world
        .objects
        .get_component::<data::model::components::stats::BaseStats>(&target)
    {
        Some(b) => b.men,
        None => crate::game_loop::npc::npc_template(world, target).map_or(0, |t| t.base_men),
    };
    let men_bonus = world.data.stat_bonus.bonus(BaseStat::Men, men);
    let (cancel_add, cancel_mul) = world
        .objects
        .get_component::<data::model::components::stats::StatModifiers>(&target)
        .map_or((0.0, 1.0), |m| {
            use data::model::stats::Stat::AttackCancel;
            (
                m.add.get(&AttackCancel).copied().unwrap_or(0.0),
                m.mul.get(&AttackCancel).copied().unwrap_or(1.0),
            )
        });
    let break_roll = world.roll(100);
    if formulas::progression::calc_atk_break(
        damage, men_bonus, break_roll, cancel_add, cancel_mul, true,
    ) {
        if attacking_now {
            super::attack::abort_attack(world, target);
            if world.objects.has_component::<data::model::Player>(&target) {
                helpers::send_sm_bare_to_player(world, target, sm_ids::YOUR_ATTACK_HAS_FAILED);
            }
        }
        break_cast(world, target);
    }
}
