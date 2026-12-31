//! The auto-attack pipeline (G9): `AttackRequest` handling, the player
//! intent think loops (`PlayerAI.thinkAttack`/`thinkCast` +
//! `CreatureFollowTask` — chase into attack or cast range, then act), the
//! shared swing/hit mechanics (`Creature.doAutoAttack` →
//! `CreatureAttackTaskManager` → `onHitTimeNotDual` → `onHitTarget`), and the
//! combat-stance tracker (`AttackStanceTaskManager`).
//!
//! Scope: melee swings only — bows/crossbows, dual-weapon
//! split hits, polearm sweeps, soulshots, and shield blocks are all deferred
//! (their formula terms are identity for the actors that exist). `PvP`
//! auto-attack (force-attacking players) is deferred with the PvP-flag
//! system.
//!
//! This file keeps `Combatant` and the stat readers (crit rates, crit damage,
//! shield). The rest is re-exported, so callers keep saying `combat::…`:
//!
//! - `intent` — what a player is trying to do and the movement that gets them
//!   there: attack/pickup/cast/interact intents, the per-tick think functions,
//!   chasing a moving pawn, and door swings.
//! - `attack` — landing one swing: `do_auto_attack`, polearm sweep targets,
//!   and the client's attack-hit callback.
//! - `damage` — applying it: HP/MP absorb, reflect, servitor transfer, and the
//!   NPC and player receive-damage paths.

use commons::number::ToNumber;
use data::model::components::combat::AttackState;
use data::model::components::space::{Collision, Position};
use data::model::components::stats::{CombatStats, Vitals};
use data::model::formulas;

use data::model::movement;

use data::model::stats::BaseStat;

use network::server_packets;

use crate::game_loop::world::World;

use crate::game_loop::helpers::{stat_add, stat_mul};

pub(crate) mod attack;
mod damage;
pub(crate) mod damage_message;
pub(crate) mod death;
pub(crate) mod duel;
mod intent;
pub mod pvp;
pub(in crate::game_loop) mod ranged;
pub(crate) mod spawn_protection;
pub(in crate::game_loop) mod target;

pub(crate) use attack::{abort_attack, attacker_display_name, do_auto_attack, handle_attack_hit};
pub(crate) use damage::{
    DamageHit, apply_attack_damage, apply_attack_hit, apply_physical_damage, do_attack_multipliers,
    fire_damage_events, npc_receive::ATTACK_TIMEOUT_TICKS, npc_receive::npc_wake_on_attacked,
    player_receive::player_receive_damage_ex,
};
#[cfg(test)]
pub(crate) use damage::{npc_receive::npc_receive_damage, player_receive::player_receive_damage};
pub(crate) use damage_message::send_damage_message;

use crate::game_loop::net::broadcast;
pub(crate) use intent::{
    ai_target::ai_target, ai_target::cast_target_reachable, ai_target::clear_player_ai,
    ai_target::drop_attack_intent, ai_target::forget_queued_actions,
    ai_target::forget_queued_skill, ai_target::gone_target_spot, ai_target::intends_attack,
    ai_target::is_mid_swing, ai_target::keep_leaving_target_spot, ai_target::player_forget_object,
    ai_target::players_forget_object, ai_target::set_player_idle_intention, attack_intent,
    chase::arm_arrived_revalidate, chase::arrived_revalidate, chase::pawn_destination,
    chase::stop_follow, chase::take_chase_path_reply, door::apply_door_damage,
    handle_attack_request, interact::NORMAL_FOLLOW_PERIOD_MS, interact::start_follow_intent,
    interact::start_interact_intent, interact::start_pickup_intent, player_cast_think,
    player_combat_tick, resume_attack_intent, run_queued_action, start_attack_intent,
};

/// `AttackStanceTaskManager.COMBAT_TIME` (15 s) in ticks.
pub(crate) const COMBAT_STANCE_TICKS: u64 = 150;

/// NPC object ids live above this base (`model::npc::FIRST_NPC_OBJECT_ID`);
/// everything below is a persistent id (players, items).
pub(crate) fn is_npc_oid(object_id: i32) -> bool {
    object_id >= crate::game_loop::npc::FIRST_NPC_OBJECT_ID
}

/// `Vitals` of any combat actor (one store since the world merge).
pub(crate) fn vitals_of(world: &World, object_id: i32) -> Option<&Vitals> {
    world.objects.get_component::<Vitals>(&object_id)
}

/// The live HP percentage; 100 for an object without `Vitals`.
pub(crate) fn hp_percent_of(world: &World, object_id: i32) -> i32 {
    vitals_of(world, object_id).map_or(100, |v| {
        data::model::max_vitals::hp_percent_of(v.cur_hp, v.max_hp)
    })
}

/// Whether an attack target is dead/gone across creatures and doors: a
/// breached siege gate (0 HP) counts as dead, like a corpse, so the attack
/// loop ends on it. A vanished object (no `Vitals`, no `Door`) is also "dead".
pub(crate) fn target_is_dead(world: &World, object_id: i32) -> bool {
    if let Some(door) = world
        .objects
        .get_component::<data::model::door::Door>(&object_id)
    {
        return door.current_hp <= 0;
    }
    vitals_of(world, object_id).is_none_or(|v| v.dead)
}

/// The combat-relevant view of a player or NPC — the stat finalizer outputs
/// both kinds of combatant feed into the shared `Formulas` ports. NPC values
/// are derived on demand from the template (same finalizer math the player's
/// `recalculate_stats` runs: base × stat bonus × level mod), since NPCs have
/// no buff state yet.
pub(crate) struct Combatant {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub heading: i32,
    pub collision_radius: f64,
    pub dead: bool,
    pub p_atk: f64,
    pub p_def: f64,
    pub crit_stat: f64,
    pub accuracy: i32,
    pub evasion: i32,
    pub p_atk_spd: i32,
    pub random_dmg: i32,
    pub atk_range: i32,
    /// Shield block defence (`getShldDef`, added to pDef on a normal block) —
    /// 0 when no shield is equipped in the left hand.
    pub shield_def: f64,
    /// Shield block *rate* already multiplied by this actor's CON bonus
    /// (`SHIELD_DEFENCE_RATE × CON.calcBonus`); 0 when no shield.
    pub shield_rate: f64,
    /// This actor's CON bonus (for the perfect-block roll).
    pub con_bonus: f64,
    /// `getSecondaryWeaponItem()` is a non-sigil armour piece: Java's
    /// `calcShldUse` returns before any roll without one.
    pub holds_shield: bool,
}

impl Combatant {
    /// Where it stands.
    pub(crate) fn position(&self) -> Position {
        Position {
            x: self.x,
            y: self.y,
            z: self.z,
            heading: self.heading,
        }
    }
}

/// The hit chance's condition bonus: height, the side hit from and night.
pub(crate) fn hit_condition(
    world: &World,
    attacker: &Combatant,
    target: &Combatant,
    position: data::model::movement::Position,
) -> f64 {
    // `World::now_millis` rather than the free function: the night flag is a
    // decision the client can observe, and tests pin the clock with it.
    let is_night = data::model::game_time::is_night_at(world.now_millis());
    let bonus = &world.data.hit_condition_bonus;
    bonus.condition_bonus(attacker.z, target.z, position, is_night)
}

/// A door's collision radius (the gate carries no `Collision` component):
/// its template's, which `DoorData.applyCollisions` derives from the first
/// two nodes (at least 20). Added to the attacker's reach like any target's.
pub(crate) fn door_collision_radius(world: &World, door_id: i32) -> f64 {
    world
        .data
        .door_data
        .get(door_id)
        .map_or(0.0, |t| f64::from(t.collision_radius))
}
/// A zero-extent `Combatant` standing at a point — lets the shared chase/reach
/// geometry (`distance_2d`/`pawn_destination`/`chase_pawn`) run against a plain
/// `WorldObject` such as a ground item, which carries none of the combat
/// components. Every stat field is inert; only the coordinates are read.
pub(crate) fn stationary_pawn(pos: &Position) -> Combatant {
    Combatant {
        x: pos.x,
        y: pos.y,
        z: pos.z,
        heading: pos.heading,
        collision_radius: 0.0,
        dead: false,
        p_atk: 0.0,
        p_def: 0.0,
        crit_stat: 0.0,
        accuracy: 0,
        evasion: 0,
        p_atk_spd: 0,
        random_dmg: 0,
        atk_range: 0,
        shield_def: 0.0,
        shield_rate: 0.0,
        con_bonus: 1.0,
        holds_shield: false,
    }
}
pub(crate) fn combatant(world: &World, object_id: i32) -> Option<Combatant> {
    // A siege door is a valid attack *target* but carries no
    // Vitals/Collision/CombatStats — synthesize a stationary combatant from
    // its Position + template pDef so the shared chase/reach geometry
    // (`distance_2d`/`maybe_move_to_pawn`/`pawn_destination`) works uniformly.
    // `dead` = breached (0 HP); the combat-stat fields are unused for a door
    // target (`do_door_swing` reads the template directly). As an attacker
    // (only `//fight_calculator_show` makes one) the door is Java's
    // `CreatureTemplate` defaults under its level 0 and zero base stats:
    // pAtk 0, `basePAtkSpd` 300, `baseCritRate` 4 × 10, accuracy and evasion
    // `sqrt(0)·5 + 0`, `baseAtkRange` 40, no random damage, no shield; pDef is
    // the template's own (`PDefenseFinalizer` skips the level mod at level 0).
    if let Some(door) = world
        .objects
        .get_component::<data::model::door::Door>(&object_id)
    {
        let pos = world.objects.get_component::<Position>(&object_id)?;
        let p_def = world
            .data
            .door_data
            .get(door.door_id)
            .map_or(0.0, |t| f64::from(t.p_def));
        return Some(Combatant {
            x: pos.x,
            y: pos.y,
            z: pos.z,
            heading: pos.heading,
            collision_radius: door_collision_radius(world, door.door_id),
            dead: door.current_hp <= 0,
            p_atk: 0.0,
            p_def,
            crit_stat: 40.0,
            accuracy: 0,
            evasion: 0,
            p_atk_spd: 300,
            random_dmg: 0,
            atk_range: 40,
            shield_def: 0.0,
            shield_rate: 0.0,
            con_bonus: 1.0,
            holds_shield: false,
        });
    }
    // A static object (a town map, a sign) is walked up to and read; it
    // stands still, has no body to speak of and never dies.
    if world
        .objects
        .has_component::<data::model::static_object::StaticObj>(&object_id)
    {
        let pos = world.objects.get_component::<Position>(&object_id)?;
        return Some(stationary_pawn(pos));
    }
    // One component-shaped path for both kinds — NPC stats are memoized
    // into `CombatStats` at spawn (`npc_stats::npc_combat_stats`), so the old
    // per-call template derivation is gone.
    let pos = world.objects.get_component::<Position>(&object_id)?;
    let collision = world.objects.get_component::<Collision>(&object_id)?;
    let vitals = world.objects.get_component::<Vitals>(&object_id)?;
    let cs = world.objects.get_component::<CombatStats>(&object_id)?;
    let (shield_def, shield_rate, con_bonus, holds_shield) = shield_stats(world, object_id);
    Some(Combatant {
        x: pos.x,
        y: pos.y,
        z: pos.z,
        heading: pos.heading,
        collision_radius: collision.radius,
        dead: vitals.dead,
        p_atk: cs.p_atk,
        p_def: cs.p_def,
        crit_stat: cs.crit_hit,
        accuracy: cs.accuracy,
        // `EvasionRateFinalizer` ends in `Stat.defaultValue`, whose move-type
        // term is read against the creature's *live* move type — so it belongs
        // on this per-attack snapshot rather than the cached `CombatStats`
        // (Acrobatic Move 225 grants evasion only while running, and a cached
        // value would need invalidating on every start and stop of movement).
        evasion: cs.evasion + move_type_evasion_bonus(world, object_id),
        p_atk_spd: cs.p_atk_spd,
        random_dmg: cs.random_dmg,
        atk_range: cs.atk_range,
        shield_def,
        shield_rate,
        con_bonus,
        holds_shield,
    })
}

/// The defender's `(getValue(rate, 1), getValue(add, 0))`, both at Java's
/// identity defaults when nothing grants them: `DEFENCE_CRITICAL_RATE` with its
/// `_ADD`, or their magic twins. `Stat.defaultValue` is `base · mul + add`, so
/// the first reads both maps.
pub(crate) fn defence_rates(
    world: &World,
    target_oid: i32,
    rate: data::model::stats::Stat,
    add: data::model::stats::Stat,
) -> (f64, f64) {
    use crate::game_loop::helpers::{stat_add, stat_mul};
    (
        stat_mul(world, target_oid, rate) + stat_add(world, target_oid, rate),
        stat_add(world, target_oid, add),
    )
}

/// `Formulas.calcCritDamage` / `calcCritDamageAdd`, **autoattack branch**
/// (`skill == null`) — the crit-damage stats for one attacker/target pair at a
/// given attack position:
///
/// ```java
/// criticalDamage = getValue(CRITICAL_DAMAGE, 1) * getPositionTypeValue(CRITICAL_DAMAGE, position);
/// defenceCriticalDamage = target.getValue(DEFENCE_CRITICAL_DAMAGE, 1);
/// return 1 + ((1 * criticalDamage * balanceMod) * Math.max(0.2, (2 - defenceCriticalDamage)));
/// ```
///
/// This is where Death Whisper 1242, Focus Attack 317, Vicious Stance 312,
/// Frenzy 176, Dance of Fire 274 and the rest of the 18 learnable
/// `CriticalDamage` skills finally land — every one was inert before, pumping
/// a stat with no reader anywhere. The position term is
/// `getPositionTypeValue(Stat.CRITICAL_RATE, position)` — Focus Chance 356's
/// per-position crit-*rate* multiplier. Identity 1.0 for anyone without it,
/// which is what `calcCriticalPositionBonus` hard-coded before G34 S4.
pub(crate) fn crit_rate_position_mul(
    world: &World,
    object_id: i32,
    position: movement::Position,
) -> f64 {
    world
        .objects
        .get_component::<data::model::components::stats::StatModifiers>(&object_id)
        .and_then(|m| {
            m.by_position
                .get(&(data::model::stats::Stat::CriticalRate, position))
                .copied()
        })
        .unwrap_or(1.0)
}

/// `CriticalDamagePosition` (Focus Death 355, Focus Power 357), read *only*
/// here, matching Java.
pub(crate) fn crit_damage_auto(
    world: &World,
    attacker_oid: i32,
    target_oid: i32,
    position: movement::Position,
) -> formulas::physical::CritDamage {
    let stats = CritDamageStats::read(world, attacker_oid, target_oid, position);
    formulas::physical::CritDamage {
        mul: formulas::physical::crit_damage_mul(
            stats.mul * stats.position_mul,
            stats.vulnerability,
        ),
        add: formulas::physical::crit_damage_add(stats.add, stats.defence_add),
    }
}

/// The modifiers `calcCritDamage` and `calcBlowDamage` read off both ends of a
/// critical hit.
struct CritDamageStats {
    /// The attacker's `CRITICAL_DAMAGE`, and the same for where it stands.
    mul: f64,
    position_mul: f64,
    /// The target's `DEFENCE_CRITICAL_DAMAGE`.
    vulnerability: f64,
    /// `CRITICAL_DAMAGE_ADD` against `DEFENCE_CRITICAL_DAMAGE_ADD`.
    add: f64,
    defence_add: f64,
}

impl CritDamageStats {
    /// `getValue(stat, 1)` / `getValue(stat, 0)`: the mul map defaults to 1.0
    /// and the add map to 0.0, so an actor with no `StatModifiers` at all (most
    /// NPCs) yields Java's stat-free `2.0` / `0.0`.
    fn read(
        world: &World,
        attacker_oid: i32,
        target_oid: i32,
        position: movement::Position,
    ) -> Self {
        use data::model::components::stats::StatModifiers;
        use data::model::stats::Stat;
        Self {
            mul: stat_mul(world, attacker_oid, Stat::CriticalDamage),
            position_mul: world.comp_or(attacker_oid, 1.0, |m: &StatModifiers| {
                m.position_value(Stat::CriticalDamage, position)
            }),
            vulnerability: stat_mul(world, target_oid, Stat::DefenceCriticalDamage),
            add: stat_add(world, attacker_oid, Stat::CriticalDamageAdd),
            defence_add: stat_add(world, target_oid, Stat::DefenceCriticalDamageAdd),
        }
    }
}

/// `calcBlowDamage`'s crit-damage block — the dagger-only shape: the position
/// and vulnerability multipliers count **half** (`((v−1)/2)+1`), and the
/// additive pair is scaled by `calcCritDamage(skill)/2` before entering the
/// bracket at ×6.
pub(crate) fn blow_crit_damage(
    world: &World,
    attacker_oid: i32,
    target_oid: i32,
    position: movement::Position,
) -> formulas::physical::BlowCritDamage {
    let stats = CritDamageStats::read(world, attacker_oid, target_oid, position);
    formulas::physical::BlowCritDamage {
        mult: stats.mul
            * (((stats.position_mul - 1.0) / 2.0) + 1.0)
            * (((stats.vulnerability - 1.0) / 2.0) + 1.0),
        // `criticalSkillMod` is `calcCritDamage(attacker, target, skill) / 2`,
        // and a blow is a physical skill — so the physical-skill crit pair.
        // Java's blow keeps the *sum* of the two adds here, not
        // `calcCritDamageAdd`'s `max(0, add − defAdd)`.
        p_atk_add: (stats.add + stats.defence_add)
            * (crit_damage_skill(world, attacker_oid, target_oid, false) / 2.0),
    }
}

/// `calcCritDamage`'s **skill** branches, which take neither the position term
/// nor any additive one (`PhysicalAttack` and `calcMagicDam` apply only
/// `critMod`).
///
/// Both halves are real and both are read. `PHYSICAL_SKILL_CRITICAL_DAMAGE` has
/// 40 carriers and **one of them is learnable** — Heroic Berserker (396), which
/// grants it `PER 30` alongside its `CriticalDamage` and `MagicCriticalDamage`
/// twins. The magic half is Prophecy of Wind (1357) and Victories of Pa'agrio
/// (1414).
///
/// (This paragraph used to say the physical stat had no learnable source and
/// that the branch was therefore a flat 2.0. The branch was fixed in G34 S4 —
/// see the note inside the function — and the claim above it was not. Left as a
/// marker: a doc comment and the body comment six lines below it disagreed for
/// two slices.)
pub(crate) fn crit_damage_skill(
    world: &World,
    attacker_oid: i32,
    target_oid: i32,
    magic: bool,
) -> f64 {
    use data::model::stats::Stat;
    let mul_of = |oid: i32, s: Stat| stat_mul(world, oid, s);
    // `Formulas.calcCritDamage`: with a skill involved the *skill* crit stats
    // are read, not `CRITICAL_DAMAGE` — the magic pair for a magic skill, the
    // physical-skill pair otherwise. The physical branch used to be a flat
    // 2.0, i.e. both its stats pinned at identity (G34 S4).
    // `balanceMod` stays 1: its `Config.PV*_*_CRITICAL_DAMAGE_MULTIPLIERS`
    // tables are per-class and default to 1f, and this dist sets none of them.
    let (attack_stat, defence_stat) = if magic {
        (Stat::MagicCriticalDamage, Stat::DefenceMagicCriticalDamage)
    } else {
        (
            Stat::PhysicalSkillCriticalDamage,
            Stat::DefencePhysicalSkillCriticalDamage,
        )
    };
    formulas::physical::crit_damage_mul(
        mul_of(attacker_oid, attack_stat),
        mul_of(target_oid, defence_stat),
    )
}

/// `calcCritDamageAdd`'s **skill** branches — `max(0, add − defAdd)` over the
/// magic pair for a magic skill, the physical-skill pair otherwise.
/// `calcMagicDam` and `PhysicalDamage` add it to a hit that crit.
pub(crate) fn crit_damage_add_skill(
    world: &World,
    attacker_oid: i32,
    target_oid: i32,
    magic: bool,
) -> f64 {
    use crate::game_loop::helpers::stat_add;
    use data::model::stats::Stat;
    let (attack_stat, defence_stat) = if magic {
        (
            Stat::MagicCriticalDamageAdd,
            Stat::DefenceMagicCriticalDamageAdd,
        )
    } else {
        (
            Stat::PhysicalSkillCriticalDamageAdd,
            Stat::DefencePhysicalSkillCriticalDamageAdd,
        )
    };
    formulas::physical::crit_damage_add(
        stat_add(world, attacker_oid, attack_stat),
        stat_add(world, target_oid, defence_stat),
    )
}

/// The `StatByMoveType` contribution to evasion for whoever is being snapshot
/// — Acrobatic Move 225's `+4..6 EVASION_RATE` while `RUNNING`, the only
/// non-regen use of the effect among learnable skills. Truncated to an `i32`
/// like every other evasion term on this port; zero for anyone without the
/// passive or standing still.
fn move_type_evasion_bonus(world: &World, object_id: i32) -> i32 {
    let Some(mods) = world
        .objects
        .get_component::<data::model::components::stats::StatModifiers>(&object_id)
    else {
        return 0;
    };
    let move_type = crate::game_loop::stats::regen::move_type_of(world, object_id);
    mods.move_type_value(data::model::stats::Stat::EvasionRate, move_type)
        .to_i32()
}

/// `calcShldUse`'s message to a shielding player: "succeeded" for a block,
/// "excellent" for a perfect one.
pub(crate) fn send_shield_message(world: &World, target_oid: i32, shield: u8) {
    use data::model::formulas::physical::{SHIELD_PERFECT, SHIELD_SUCCEED};
    let id = match shield {
        SHIELD_SUCCEED => network::server_packets::sm_ids::YOUR_SHIELD_DEFENSE_HAS_SUCCEEDED,
        SHIELD_PERFECT => {
            network::server_packets::sm_ids::YOUR_EXCELLENT_SHIELD_DEFENSE_WAS_A_SUCCESS
        }
        _ => return,
    };
    crate::game_loop::helpers::send_sm_bare_to_player(world, target_oid, id);
}

/// `Formulas.calcShldUse(attacker, target)`: the block roll with its message,
/// for every skill that opens on the shield switch (the physical-skill family,
/// the blows, `EnergyDamage`, `MagicalDamageRange`, `MagicalDamageMp`, item
/// skills). An attacker outside the target's 120° front arc is not blocked
/// unless the target shields from every angle, and a ranged attacker
/// (`getAttackType().isRanged()`, an NPC archer's template type included)
/// raises the rate by 30 %.
///
/// The rolls follow Java's shape (round 23): none without a shield or from
/// outside the arc, the perfect-block roll only after the block roll landed.
pub(crate) fn roll_shield_use(world: &mut World, attacker_oid: i32, target_oid: i32) -> u8 {
    let (_, shield_rate, con_bonus, holds_shield) = shield_stats(world, target_oid);
    let ranged = ranged::is_ranged(ranged::attack_type(world, attacker_oid));
    let shield = roll_block(
        world,
        (attacker_oid, target_oid),
        holds_shield,
        shield_rate,
        con_bonus,
        ranged,
    );
    send_shield_message(world, target_oid, shield);
    shield
}

/// `calcShldUse`'s rolls, shared by the skill path and the swing: Java
/// returns before `Rnd.get` when the target holds no shield or the attacker
/// stands outside its arc, and reads the perfect-block roll only inside the
/// `shldRate > Rnd.get(100)` branch.
pub(crate) fn roll_block(
    world: &mut World,
    (attacker_oid, target_oid): (i32, i32),
    holds_shield: bool,
    shield_rate: f64,
    con_bonus: f64,
    ranged: bool,
) -> u8 {
    use data::model::formulas::physical::{SHIELD_NONE, calc_shield_use};
    if !holds_shield || outside_shield_arc(world, attacker_oid, target_oid) {
        return SHIELD_NONE;
    }
    let rate = if ranged {
        shield_rate * 1.3
    } else {
        shield_rate
    };
    let rate_roll = world.roll(100);
    let perfect_roll = if rate > f64::from(rate_roll) {
        world.roll(100)
    } else {
        0
    };
    calc_shield_use(
        shield_rate,
        con_bonus,
        ranged,
        false,
        rate_roll,
        perfect_roll,
    )
}

/// `calcShldUse`'s `degreeside` test: the attacker is more than 60° off the
/// target's facing, and the target is not `PHYSICAL_SHIELD_ANGLE_ALL`.
///
/// Java compares `|calculateDirectionTo(attacker) - heading°|` without
/// wrapping, so a target facing 10° does not block an attacker at 350°, 20°
/// in front of it; the difference is taken around the circle here instead
/// (round 7).
fn outside_shield_arc(world: &World, attacker_oid: i32, target_oid: i32) -> bool {
    if crate::game_loop::skills::abnormal::shields_from_all_angles(world, target_oid) {
        return false;
    }
    let (Some(a), Some(t)) = (
        world.objects.get_component::<Position>(&attacker_oid),
        world.objects.get_component::<Position>(&target_oid),
    ) else {
        return false;
    };
    let bearing = f64::from(a.y - t.y)
        .atan2(f64::from(a.x - t.x))
        .to_degrees();
    let off = (bearing - crate::game_loop::skills::affect::heading_to_degree(t.heading))
        .rem_euclid(360.0);
    off.min(360.0 - off) > 60.0
}

/// A creature's shield block stats: `(shieldDef, shieldRate×CON, conBonus,
/// holdsShield)`.
/// A player's come from the shield in its left hand; an NPC's from its
/// template (see [`npc_shield_stats`]).
pub(crate) fn shield_stats(world: &World, object_id: i32) -> (f64, f64, f64, bool) {
    use data::model::components::stats::{BaseStats, StatModifiers};
    use data::model::inventory::{Inventory, PaperdollSlot};
    use data::model::stats::Stat;
    let Some(base) = world.objects.get_component::<BaseStats>(&object_id) else {
        return npc_shield_stats(world, object_id);
    };
    let con_bonus = world.data.stat_bonus.bonus(BaseStat::Con, base.con);
    let shield = world
        .objects
        .get_component::<Inventory>(&object_id)
        .and_then(|inv| {
            inv.paperdoll_item(PaperdollSlot::LHand)
                .map(|it| it.item_id)
        })
        .filter(|&id| is_shield_item(world, id))
        .and_then(|id| world.data.item_data.item_stats(id));
    // Java `Formulas.calcShldUse` bails on `!(secondaryWeaponItem instanceof
    // Armor)` *before* ever reading `Stat.SHIELD_DEFENCE`/`_RATE` — so a buff
    // like Residence Shield Defense (+225 DIFF) contributes nothing without an
    // actual shield equipped, matching the early return here.
    let Some(shield) = shield else {
        return (0.0, 0.0, con_bonus, false);
    };
    let (def, rate) = (
        f64::from(shield.shield_def.unwrap_or(0)),
        f64::from(shield.shield_rate.unwrap_or(0)),
    );
    // `ShieldDefenceFinalizer`/`ShieldDefenceRateFinalizer`: `Stat.defaultValue`
    // (`base * mul + add`) over `calcWeaponPlusBaseValue` — the shield's own
    // sDef/rShld *is* that base value (no other item contributes to either
    // stat), so folding the buff mods here reproduces `getShldDef()`/
    // `getValue(SHIELD_DEFENCE_RATE)` exactly. The CON multiply on the rate
    // happens after, in `calcShldUse` itself — not baked into the stat.
    let (def, rate) = match world.objects.get_component::<StatModifiers>(&object_id) {
        Some(mods) => (
            data::model::stat_finalize::finalize(mods, Stat::ShieldDefence, def),
            data::model::stat_finalize::finalize(mods, Stat::ShieldDefenceRate, rate),
        ),
        None => (def, rate),
    };
    (def, rate * con_bonus, con_bonus, true)
}

/// `calcShldUse`'s `item instanceof Armor && getItemType() != SIGIL`: arrows
/// in the left hand, or a sigil, block nothing and spend no roll.
fn is_shield_item(world: &World, item_id: i32) -> bool {
    use data::item_data::kinds::{ArmorType, ItemKind};
    world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|it| it.kind == ItemKind::Armor)
        && world.data.item_data.armor_type(item_id) != ArmorType::Sigil
}

/// [`shield_stats`] for an NPC. `calcShldUse` asks `getSecondaryWeaponItem()`
/// — for an NPC the template's left-hand item — to be a non-sigil armour
/// piece, and then reads `SHIELD_DEFENCE(_RATE)`, whose finalizers'
/// `calcWeaponPlusBaseValue` is the template's `baseShldDef` /
/// `baseShldRate` for anything that is not playable. The 209 templates with a
/// `shieldRate` never blocked before round 8. The rate is scaled by the
/// template's CON bonus like a player's.
fn npc_shield_stats(world: &World, object_id: i32) -> (f64, f64, f64, bool) {
    let Some(t) = crate::game_loop::npc::npc_template(world, object_id) else {
        return (0.0, 0.0, 1.0, false);
    };
    let con_bonus = world.data.stat_bonus.bonus(BaseStat::Con, t.base_con);
    if t.lhand == 0 || !is_shield_item(world, t.lhand) {
        return (0.0, 0.0, con_bonus, false);
    }
    (
        t.base_shld_def,
        t.base_shld_rate * con_bonus,
        con_bonus,
        true,
    )
}

/// `Stat.SHOTS_BONUS` for whoever is swinging — Java reads it live off
/// `creature.getStat()`, and `ShotsBonusFinalizer` resolves it through
/// `creature.asPlayer()`.
///
/// `asPlayer()` is null for anything that is not itself a player, so a
/// servitor's shots stay at a flat 1 whatever its master wields, exactly like a
/// plain monster's. Only a player's own weapon enchant moves the number.
pub(crate) fn shots_bonus_of(world: &World, object_id: i32) -> f64 {
    use data::model::components::stats::CombatStats;
    world
        .objects
        .get_component::<CombatStats>(&object_id)
        .map_or(
            1.0,
            data::model::components::stats::CombatStats::shots_bonus,
        )
}

/// 2D center-to-center distance between two combat actors.
pub(crate) fn distance_2d(a: &Combatant, b: &Combatant) -> f64 {
    (f64::from(b.x - a.x).powi(2) + f64::from(b.y - a.y).powi(2)).sqrt()
}

// ---------------------------------------------------------------------------
// Combat stance (`AttackStanceTaskManager`)
// ---------------------------------------------------------------------------

/// `AbstractAI.clientStartAutoAttack`: put a creature into (or refresh)
/// combat stance — `addAttackStanceTask`. A player broadcasts
/// `AutoAttackStart` only on the not-in-stance → in-stance edge; a summon's
/// stance is its owner's; an NPC goes through [`npc_client_start_auto_attack`].
pub(crate) fn refresh_attack_stance(world: &mut World, player_object_id: i32) {
    if !world
        .objects
        .has_component::<data::model::Player>(&player_object_id)
    {
        if let Some(owner) = crate::game_loop::servitor::owner_of(world, player_object_id) {
            if owner != player_object_id {
                refresh_attack_stance(world, owner);
            }
        } else {
            npc_client_start_auto_attack(world, player_object_id);
        }
        return;
    }
    let now = world.tick;
    let Some(st) = world
        .objects
        .get_component_mut::<AttackState>(&player_object_id)
    else {
        return;
    };
    let was_in_stance = st.stance_until_tick > now;
    st.stance_until_tick = now + COMBAT_STANCE_TICKS;
    if !was_in_stance {
        // `clientStartAutoAttack`: the pet and every servitor draw with
        // their owner, ahead of the owner's own packet.
        for summon in crate::game_loop::servitor::summons_of(world, player_object_id) {
            broadcast::broadcast_from(world, summon, &server_packets::auto_attack_start(summon));
        }
        broadcast::broadcast_including_self(
            world,
            player_object_id,
            &server_packets::auto_attack_start(player_object_id),
        );
    }
}

/// `clientStartAutoAttack` for an NPC (not a summon): Java skips one that is
/// not an `Attackable` or whose core AI is disabled; otherwise the first call
/// broadcasts `AutoAttackStart` and sets `_clientAutoAttacking`, and every
/// call re-arms the 15 s stance task.
pub(crate) fn npc_client_start_auto_attack(world: &mut World, npc_oid: i32) {
    let attackable = crate::game_loop::npc::npc_template(world, npc_oid)
        .is_some_and(data::npc_data::NpcTemplate::is_attackable_class);
    if !attackable
        || world
            .objects
            .has_component::<data::model::components::combat::CoreAiDisabled>(&npc_oid)
    {
        return;
    }
    let now = world.tick;
    let Some(st) = world.objects.get_component_mut::<AttackState>(&npc_oid) else {
        return;
    };
    let start = !st.auto_attacking;
    st.auto_attacking = true;
    st.stance_until_tick = now + COMBAT_STANCE_TICKS;
    if start {
        broadcast::broadcast_from(world, npc_oid, &server_packets::auto_attack_start(npc_oid));
    }
}

/// `AbstractAI.clientStopAutoAttack` for an NPC, from the IDLE / ACTIVE /
/// `MOVE_TO` / FOLLOW intentions: `AutoAttackStop` and the flag down when it
/// was up. The stance task keeps running and sends its own stop at expiry.
pub(crate) fn npc_client_stop_auto_attack(world: &mut World, npc_oid: i32) {
    let Some(st) = world.objects.get_component_mut::<AttackState>(&npc_oid) else {
        return;
    };
    if !st.auto_attacking {
        return;
    }
    st.auto_attacking = false;
    broadcast::broadcast_from(world, npc_oid, &server_packets::auto_attack_stop(npc_oid));
}

/// `CreatureAI.onActionBlocked`, from `Creature.startParalyze` (stun, sleep,
/// paralysis, knock-back, `//para`): `AutoAttackStop` goes out whether or not
/// the creature was in stance, the stance task is removed (so its expiry sends
/// no second stop) and `setAutoAttacking(false)` drops the flag — a summon's
/// is its owner's (`AbstractAI.setAutoAttacking`), which the port keeps as
/// the owner's stance itself, so only the summon's own packet goes out for it.
/// `clientStopMoving(null)` after it finds the creature already stopped.
pub(crate) fn on_action_blocked(world: &mut World, object_id: i32) {
    broadcast::broadcast_including_self(
        world,
        object_id,
        &server_packets::auto_attack_stop(object_id),
    );
    if crate::game_loop::servitor::owner_of(world, object_id).is_some_and(|o| o != object_id) {
        return;
    }
    if let Some(st) = world.objects.get_component_mut::<AttackState>(&object_id) {
        st.stance_until_tick = 0;
        st.auto_attacking = false;
    }
}

/// The 1 s stance sweep: players whose 15 s ran out leave combat stance
/// (`AutoAttackStop` broadcast); so do NPCs, flag down, whether or not an
/// intention change already stopped them (Java broadcasts either way).
pub(crate) fn stance_tick(world: &mut World) {
    let now = world.tick;
    let mut expired: Vec<i32> = Vec::new();
    world
        .objects
        .for_each_mut::<(&data::model::Player, &AttackState)>(|(p, st)| {
            if st.stance_until_tick != 0 && st.stance_until_tick <= now {
                expired.push(p.object_id);
            }
        });
    // NPCs stand down in the same pass that finds them.
    let mut expired_npcs: Vec<i32> = Vec::new();
    world
        .objects
        .for_each_mut::<(&data::model::npc::Npc, &mut AttackState)>(|(n, mut st)| {
            if st.stance_until_tick != 0 && st.stance_until_tick <= now {
                st.stance_until_tick = 0;
                st.auto_attacking = false;
                expired_npcs.push(n.object_id);
            }
        });
    for npc_oid in expired_npcs {
        broadcast::broadcast_from(world, npc_oid, &server_packets::auto_attack_stop(npc_oid));
    }
    for object_id in expired {
        if let Some(st) = world.objects.get_component_mut::<AttackState>(&object_id) {
            st.stance_until_tick = 0;
        }
        broadcast::broadcast_including_self(
            world,
            object_id,
            &server_packets::auto_attack_stop(object_id),
        );
        // `AttackStanceTaskManager.run`: the pet and the servitors stand down
        // with their owner.
        for summon in crate::game_loop::servitor::summons_of(world, object_id) {
            broadcast::broadcast_from(world, summon, &server_packets::auto_attack_stop(summon));
        }
    }
}

/// Whether the actor's right hand holds a two-handed weapon
/// (`SLOT_LR_HAND`) — the flag `Formulas.calculateTimeToHit` needs, since a
/// two-hander lands its blow at a different point in the swing.
///
/// `false` for an empty hand and for anything with no inventory at all, both
/// of which swing barehanded.
pub(crate) fn wields_two_handed(world: &World, attacker_oid: i32) -> bool {
    world
        .objects
        .get_component::<data::model::inventory::Inventory>(&attacker_oid)
        .is_some_and(|inv| {
            let rhand = inv.paperdoll_item_id(data::model::inventory::PaperdollSlot::RHand);
            rhand != 0
                && world
                    .data
                    .item_data
                    .get(rhand)
                    .is_some_and(|t| t.body_part == data::item_data::SLOT_LR_HAND)
        })
}

/// Port of `AttackStanceTaskManager.hasAttackStanceTask` — the actor is in
/// combat stance (sword drawn), i.e. within 15 s of its last swing/hit. This is
/// the state `Player.canLogout` uses to refuse a restart/logout while fighting.
///
/// For an NPC this is Java's `isInCombat()`, the `_clientAutoAttacking`
/// flag: its `clientStopAutoAttack` drops it while the stance task runs on.
/// A summon answers with its owner (`Summon.isInCombat`).
pub(crate) fn has_attack_stance(world: &World, object_id: i32) -> bool {
    // `Summon.isInCombat()`: `_owner.isInCombat()`.
    if let Some(owner) = crate::game_loop::servitor::owner_of(world, object_id)
        && owner != object_id
    {
        return has_attack_stance(world, owner);
    }
    let is_player = world
        .objects
        .has_component::<data::model::Player>(&object_id);
    world
        .objects
        .get_component::<AttackState>(&object_id)
        .is_some_and(|st| {
            if is_player {
                st.stance_until_tick > world.tick
            } else {
                st.auto_attacking
            }
        })
}

// ---------------------------------------------------------------------------
// AttackRequest + player attack think
// ---------------------------------------------------------------------------
