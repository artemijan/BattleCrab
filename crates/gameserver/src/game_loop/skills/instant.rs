//! The instant (one-shot) skill effects — Java's `AbstractEffect.instant()`
//! implementations, one function per [`data::model::skill::effects::SkillEffect`] variant.
//!
//! These were the fat arms of the instant dispatch
//! ([`super::effects::apply_instant_effects`] and its effect families).
//! They are pure extractions: each body is its original arm verbatim, with the
//! loop's `continue` (skip to the next effect) rewritten as `return`, which is
//! equivalent because the match was the last statement in the effect loop.
//!
//! This file keeps the shared [`CastCtx`] and the door, chest and unsummon
//! effects; the rest is grouped by kind: [`magic`], [`physical`], [`heal`] and
//! [`dispel`].

use super::effects;
use crate::game_loop::helpers;
use crate::game_loop::npc::is_chest;
use crate::game_loop::world::World;
use data::model::components::stats::Vitals;
use data::model::formulas;
use data::model::skill::Skill;
use network::server_packets;

use network::server_packets::sm_ids;

pub(in crate::game_loop::skills) mod dispel;
pub(crate) mod heal;
pub(crate) mod magic;
pub(in crate::game_loop::skills) mod physical;

/// The per-cast state the instant effects share, computed once by
/// `effects::cast_ctx` before `apply_instant_effects` walks the effect list.
#[derive(Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one flag per shot kind, as Java's formulas take them, and whether a crit may happen"
)]
pub(super) struct CastCtx {
    pub caster_oid: i32,
    pub target_oid: i32,
    /// Whether this application may magic-crit at all: true for a cast,
    /// false for a damage-over-time tick ("a tick never crits"). The roll
    /// itself is [`CastCtx::roll_mcrit`], taken where each handler takes it.
    pub can_crit: bool,
    /// Soulshot charged (physical/thrown skills).
    pub ss: bool,
    /// Spiritshot / blessed spiritshot charged (magic skills).
    pub sps: bool,
    pub bss: bool,
    /// The caster's `Stat.SHOTS_BONUS` (`ShotsBonusFinalizer`) — each formula
    /// folds it into its own spiritshot multiplier.
    pub shots_bonus: f64,
    /// Which of `Heal.instant`'s three caster arms the effector answers to —
    /// `isPlayer() && isMageClass()`, `isSummon()` or `isNpc()`.
    pub heal_caster: formulas::heal::HealCaster,
}

impl CastCtx {
    /// `Formulas.calcCrit(skill.getMagicCriticalRate(), effector, effected,
    /// skill)` — rolled inside each damage/heal handler at the point Java
    /// rolls it, so a skill with no such effect takes no roll. A magic skill
    /// (`isMagic()`) takes the magic branch; any other takes the physical
    /// skill-crit branch with `magicCriticalRate` as the base rate.
    pub(super) fn roll_mcrit(&self, world: &mut World, skill: &Skill) -> bool {
        if !self.can_crit {
            return false;
        }
        if skill.magic_type == 1 {
            effects::rolls::roll_magic_crit(world, self.caster_oid, self.target_oid, skill)
        } else {
            effects::roll_physical_skill_crit(world, self.caster_oid, skill.magic_critical_rate)
        }
    }
}

pub(super) fn open_door(
    world: &mut World,
    ctx: &CastCtx,
    _skill: &Skill,
    chance: i32,
    is_item: bool,
) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    let Some(door_id) = world
        .objects
        .get_component::<data::model::door::Door>(&target_oid)
        .map(|d| d.door_id)
    else {
        return;
    };
    if crate::game_loop::helpers::instance_of(world, caster_oid)
        != crate::game_loop::helpers::instance_of(world, target_oid)
    {
        return;
    }
    let openable_by_skill = world
        .data
        .door_data
        .get(door_id)
        .is_some_and(|t| t.open_method == data::door_data::DoorOpenMethod::BySkill);
    // `door.getFort() != null`.
    let of_fort = crate::game_loop::space::position::maybe_position(world, target_oid)
        .is_some_and(|p| world.data.zone_data.siege_fort_at(p.x, p.y, p.z).is_some());
    if of_fort || (!openable_by_skill && !is_item) {
        effects::send_sm(world, caster_oid, sm_ids::THIS_DOOR_CANNOT_BE_UNLOCKED);
        return;
    }
    let already_open = crate::game_loop::npc::doors::door_open_state(world, target_oid, door_id);
    if world.roll(100) < chance && !already_open {
        crate::game_loop::npc::doors::open_door(world, target_oid);
    } else {
        effects::send_sm(
            world,
            caster_oid,
            sm_ids::YOU_HAVE_FAILED_TO_UNLOCK_THE_DOOR,
        );
    }
}

pub(super) fn open_chest(world: &mut World, ctx: &CastCtx) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    let dead = helpers::is_dead(world, target_oid);
    if !is_chest(world, target_oid)
        || dead
        || crate::game_loop::helpers::instance_of(world, caster_oid)
            != crate::game_loop::helpers::instance_of(world, target_oid)
    {
        return;
    }
    let player_level = effects::creature_level(world, caster_oid);
    let chest_level = effects::creature_level(world, target_oid);
    let band = if player_level <= 77 { 6 } else { 5 };
    if (chest_level - player_level).abs() <= band {
        effects::broadcast_social_action(world, caster_oid, 3);
        if let Some(n) = world
            .objects
            .get_component_mut::<data::model::npc::Npc>(&target_oid)
        {
            n.special_drop = true;
            n.must_reward_exp_sp = false;
        }
        let max_hp = world
            .objects
            .get_component::<Vitals>(&target_oid)
            .map_or(0.0, |v| f64::from(v.max_hp));
        // `chest.reduceCurrentHp(chest.getMaxHp(), player, skill)`.
        crate::game_loop::combat::apply_physical_damage(
            world,
            caster_oid,
            target_oid,
            max_hp,
            crate::game_loop::combat::DamageHit {
                overload: true,
                ..crate::game_loop::combat::DamageHit::SKILL
            },
        );
    } else {
        // Out of band the box is a mimic: Java gives it a single
        // point of hate and points its AI at the caster.
        effects::broadcast_social_action(world, caster_oid, 13);
        crate::game_loop::npc::minions::add_hate(world, target_oid, caster_oid, 1.0);
    }
}

pub(super) fn unsummon(world: &mut World, ctx: &CastCtx, skill: &Skill, chance: i32) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    // `calcSuccess`: a negative chance always lands; otherwise the
    // magic-level gate `(effected.getLevel() - 9) <= magicLevel`
    // has to pass first. Java never asks an instant effect's `canStart`
    // (`isSummon()`), so this rolls against whatever the scope hit.
    if chance >= 0 {
        let target_level = effects::creature_level(world, target_oid);
        if skill.magic_level > 0 && (target_level - 9) > skill.magic_level {
            return;
        }
        let rate = f64::from(chance)
            * effects::attribute_mod(world, caster_oid, target_oid, skill)
            * effects::calc_general_trait_bonus(
                world,
                caster_oid,
                target_oid,
                skill.trait_type,
                false,
            );
        if rate < 100.0 && rate <= f64::from(world.roll(100)) {
            return;
        }
    }
    // `if (effected.isServitor())`: a pet is a summon but no servitor, so
    // Erase lands on it and does nothing. The port keys ownership the other
    // way (owner → `SummonRef`), so the owner comes off the target's
    // back-reference.
    let Some(owner) = crate::game_loop::servitor::owner_of(world, target_oid) else {
        return;
    };
    if crate::game_loop::servitor::pet_of(world, owner) == Some(target_oid) {
        return;
    }
    // `abortAttack()`, `abortCast()`, `stopAllEffects()`, `unSummon(owner)`:
    // the despawn ends all four at once.
    crate::game_loop::servitor::unsummon(world, target_oid);
    helpers::send_sm_bare_to_player(
        world,
        owner,
        server_packets::sm_ids::YOUR_SERVITOR_HAS_VANISHED_YOU_LL_NEED_TO_SUMMON_A_NEW_ONE,
    );
}
