//! Hate-table effects: adding, clearing and redirecting an NPC's aggro.

use super::control::{confuse_chance_passes, random_bystander};
use crate::game_loop::helpers;
use crate::game_loop::world::World;
use data::model::skill::Skill;

/// Java `effected.isAttackable()` — the gate every hate effect opens with.
/// Servitors and pets keep an [`AggroList`](data::model::npc::AggroList)
/// here too (it holds their attack order), so the list alone does not say
/// "attackable": the template's class does.
fn is_attackable(world: &World, oid: i32) -> bool {
    crate::game_loop::npc::npc_template(world, oid).is_some_and(|t| t.is_attackable_class())
}

/// `RandomizeHate.instant` — move the *caster's* accumulated hate onto a
/// random bystander, so the mob rounds on someone else instead of simply
/// forgetting (Confusion 2, Switch 12).
pub(crate) fn randomize_hate(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    chance: i32,
) {
    // `calcSuccess` runs before `instant`, so the roll is spent first.
    if !confuse_chance_passes(world, caster_oid, target_oid, skill, chance) {
        return;
    }
    // Java: `if ((effected == effector) || !effected.isAttackable()) return;`
    if target_oid == caster_oid || !is_attackable(world, target_oid) {
        return;
    }
    // The exclusions are wider here than for `Confuse`: never the caster, and
    // never a same-faction attackable ("aggro cannot be transfered to a mob of
    // the same faction").
    let Some(victim) = random_bystander(world, target_oid, caster_oid, true) else {
        return;
    };
    // `getHating(effector)` → `stopHating(effector)` → `addDamageHate(target,
    // 0, hate)`: the hate is *moved*, not duplicated. `getHating` strikes a
    // hidden or protected caster off the list (0); `addDamageHate` turns a 0
    // into its floor of 1.
    let hate = crate::game_loop::npc::ai::hate::get_hating(world, target_oid, caster_oid);
    if let Some(entry) = world
        .objects
        .get_component_mut::<data::model::npc::AggroList>(&target_oid)
        .and_then(|a| a.0.get_mut(&caster_oid))
    {
        entry.hate = 0.0;
    }
    crate::game_loop::npc::minions::add_hate(world, target_oid, victim, hate.max(1.0));
}

/// `TargetMe` / `TargetMeProbability` — the *playable*-side taunt. Java wraps
/// both in `if (effected.isPlayable())`, so taunting a **monster** through
/// these does nothing at all; a mob's aggro comes from the `AddHate`/`GetAgro`
/// effects the same skills carry. `chance` is `None` for `TargetMe` — the
/// continuous variant that also **locks** the target (cleared on expiry) —
/// and `Some` for the instant, chance-rolled, lock-free probability variant.
pub(crate) fn target_me(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    chance: Option<i32>,
) {
    // `effected.isPlayable()`: a summon is turned and locked too — its
    // `canAttack` then answers `FAILED_TO_CHANGE_ENMITY` to an owner's order.
    if !world
        .objects
        .has_component::<data::model::Player>(&target_oid)
        && crate::game_loop::servitor::owner_of(world, target_oid).is_none()
    {
        return;
    }
    if let Some(chance) = chance
        && !confuse_chance_passes(world, caster_oid, target_oid, skill, chance)
    {
        return;
    }
    // `if (effected.getTarget() != effector) effected.setTarget(effector)` —
    // through the client-notifying setter so the selection ring actually
    // moves.
    // A summon holds no `TargetRef` (its aggro list is its target), so on one
    // only the lock below does anything.
    let already = crate::game_loop::combat::target::current(world, target_oid);
    if already != Some(caster_oid)
        && let Some(client_id) = helpers::client_for_player(world, target_oid)
    {
        crate::game_loop::combat::target::set_target(
            world,
            client_id,
            target_oid,
            Some(caster_oid),
        );
    }
    if chance.is_none() {
        world.objects.add_components(
            &target_oid,
            data::model::components::combat::LockedTarget(caster_oid),
        );
    }
}

/// `AddHate.instant` — a flat hate change with no damage, on an attackable
/// only (positive: Charm/Lure; negative: the 3100s' and 11831's hate drops).
///
/// A positive `power` is `addDamageHate(effector, 0, power)` +
/// `setRunning()`.
///
/// A negative one is `reduceHate(effector, (int) -val)` in Java — and
/// `reduceHate` *adds* its `amount`, so the double negation raises the hate
/// by |power| (J, fixed): here it lowers it, as the skills mean, and runs
/// `reduceHate`'s tail. The entry may go below zero, as `AggroInfo.addHate`
/// allows; if what is left is not negative and the mob now hates nobody it
/// clears its list and stands down for the −25 calm window
/// ([`crate::game_loop::npc::ai::go_calm`]). No entry for the caster, no
/// change.
pub(crate) fn add_hate(world: &mut World, caster_oid: i32, target_oid: i32, power: f64) {
    if caster_oid == target_oid || !is_attackable(world, target_oid) {
        return;
    }
    if power > 0.0 {
        crate::game_loop::npc::minions::add_hate(world, target_oid, caster_oid, power.trunc());
        crate::game_loop::npc::ai::set_running(world, target_oid);
        return;
    }
    if power == 0.0 {
        return;
    }
    let calm = {
        let Some(aggro) = world
            .objects
            .get_component_mut::<data::model::npc::AggroList>(&target_oid)
        else {
            return;
        };
        let Some(entry) = aggro.0.get_mut(&caster_oid) else {
            return;
        };
        entry.hate += power.trunc();
        entry.hate >= 0.0 && aggro.most_hated().is_none()
    };
    if calm {
        crate::game_loop::npc::ai::go_calm(world, target_oid);
    }
}

/// `DeleteHate.instant` — wipe the *whole* aggro list and disengage (Java
/// `setWalking()` + `setIntention(ACTIVE)`). Not an attackable, nothing.
///
/// The gate is **`calcSuccess`, not a bare roll**:
///
/// ```java
/// public boolean calcSuccess(Creature effector, Creature effected, Skill skill)
/// {
///     return Formulas.calcProbability(_chance, effector, effected, skill);
/// }
/// ```
///
/// So the declared `<chance>` is a *base* chance that the level difference, the
/// target's abnormal resistance, the skill's element and its trait all move —
/// the same formula `Confuse` and `RandomizeHate` already run here. Repose
/// (1034), Peace (1075) and Eva's Serenade (1273) are the learnable carriers,
/// and a flat roll made all three land on a boss exactly as often as on a rat.
pub(crate) fn delete_hate(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    chance: i32,
) {
    if !confuse_chance_passes(world, caster_oid, target_oid, skill, chance)
        || !is_attackable(world, target_oid)
    {
        return;
    }
    crate::game_loop::npc::ai::clear_aggro(world, target_oid);
    crate::game_loop::npc::ai::set_active(world, target_oid);
}

/// `DeleteHateOfMe.instant` — `stopHating` just the caster's own entry, but
/// Java disengages the AI wholesale regardless of whatever other hate remains —
/// the next think tick re-picks the next-most-hated target on its own if any is
/// left.
///
/// Same `calcSuccess` gate and attackable test as [`delete_hate`]; the
/// learnable carriers here are Trick (11), Bluff (358) and Forget (1156).
pub(crate) fn delete_hate_of_me(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    chance: i32,
) {
    if !confuse_chance_passes(world, caster_oid, target_oid, skill, chance)
        || !is_attackable(world, target_oid)
    {
        return;
    }
    if let Some(aggro) = world
        .objects
        .get_component_mut::<data::model::npc::AggroList>(&target_oid)
        && let Some(entry) = aggro.0.get_mut(&caster_oid)
    {
        entry.hate = 0.0;
    }
    crate::game_loop::npc::ai::set_active(world, target_oid);
}

/// `DeleteTopAgro.instant` — an attackable `stopHating`s its most-hated (the
/// entry stays, at 0) and walks back to idle. Same `calcSuccess` gate and
/// attackable test as [`delete_hate`].
pub(crate) fn delete_top_agro(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    chance: i32,
) {
    if !confuse_chance_passes(world, caster_oid, target_oid, skill, chance)
        || !is_attackable(world, target_oid)
    {
        return;
    }
    let Some(aggro) = world
        .objects
        .get_component_mut::<data::model::npc::AggroList>(&target_oid)
    else {
        return;
    };
    if let Some(top) = aggro.most_hated()
        && let Some(entry) = aggro.0.get_mut(&top)
    {
        entry.hate = 0.0;
    }
    crate::game_loop::npc::ai::set_active(world, target_oid);
}

/// `GetAgro.instant` (Aggression 28/18, Judgment 401, Tribunal 400) — an
/// attackable turns on the caster, and its clan-mates come with it.
///
/// The ported AI derives its attack target fresh from `AggroList::most_hated`
/// every think tick, so Java's `setIntention(ATTACK, effector)` is the caster
/// put one point above the current top of the list
/// ([`crate::game_loop::npc::ai::force_attack_target`]).
///
/// Then "monsters from the same clan should assist": every attackable within
/// the effected's `clanHelpRange` (3D, same instance, never the effected) that
/// can move and whose template `isClan` the effected's clans takes
/// `addDamageHate(effector, 1, 200)`, the attack intention and `setRunning()`.
/// Java does not skip a dead clan-mate; a corpse does nothing with the order,
/// so it is skipped here.
pub(crate) fn get_agro(world: &mut World, caster_oid: i32, target_oid: i32) {
    if !is_attackable(world, target_oid) {
        return;
    }
    crate::game_loop::npc::ai::force_attack_target(world, target_oid, caster_oid);
    let Some((clans, help_range)) = crate::game_loop::npc::npc_template(world, target_oid)
        .filter(|t| !t.clans.is_empty())
        .map(|t| (t.clans.clone(), f64::from(t.clan_help_range)))
    else {
        return;
    };
    let Some(region) = crate::game_loop::space::position::region_cell_of(world, target_oid) else {
        return;
    };
    let instance = helpers::instance_of(world, target_oid);
    for nearby in world.npcs_visible_from(region) {
        if nearby == target_oid
            || helpers::instance_of(world, nearby) != instance
            || helpers::is_dead(world, nearby)
            || !crate::game_loop::npc::npc_template(world, nearby)
                .is_some_and(|t| t.is_attackable_class() && t.is_clan(&clans))
            || !crate::game_loop::space::distance::within_3d(world, target_oid, nearby, help_range)
            || crate::game_loop::skills::abnormal::is_movement_disabled(world, nearby)
        {
            continue;
        }
        crate::game_loop::npc::minions::add_hate(world, nearby, caster_oid, 200.0);
        let holder = crate::game_loop::npc::ai::hate::hate_holder(world, caster_oid);
        if let Some(entry) = world
            .objects
            .get_component_mut::<data::model::npc::AggroList>(&nearby)
            .and_then(|a| a.0.get_mut(&holder))
        {
            entry.damage += 1.0;
        }
        crate::game_loop::npc::ai::set_attack_intention(world, nearby);
        crate::game_loop::npc::ai::set_running(world, nearby);
    }
}

/// `TransferHate` (Shift Target 489): every attackable within the skill's
/// `affectRange` of the **caster** that hates the caster drops that hate —
/// `reduceHate(effector, -hate)`, which leaves the entry at exactly 0 — and
/// takes the same amount out on the effected instead.
///
/// The gate is `calcSuccess` (`calcProbability`, as [`delete_hate`]). Its
/// `canStart` — the caster within `effectRange` of the target — is never
/// asked: `applyEffectScope` consults `canStart` only for continuous
/// effects, so an instant one ignores it.
///
/// `reduceHate`'s tail runs too: if the drop left the hater with nobody it
/// hates (`getHate() >= 0 && getMostHated() == null`) — the usual case, when
/// the caster was all it hated — it clears its list and goes into the −25
/// calm window ([`crate::game_loop::ai::go_calm`]) before the hate lands on
/// the effected.
pub(crate) fn transfer_hate(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    chance: i32,
) {
    if !confuse_chance_passes(world, caster_oid, target_oid, skill, chance) {
        return;
    }
    let Some(region) = crate::game_loop::space::position::region_cell_of(world, caster_oid) else {
        return;
    };
    let instance = helpers::instance_of(world, caster_oid);
    for hater in world.npcs_visible_from(region) {
        if hater == caster_oid
            || helpers::instance_of(world, hater) != instance
            || !crate::game_loop::npc::npc_template(world, hater)
                .is_some_and(|t| t.is_attackable_class())
            || !crate::game_loop::space::distance::within_3d(
                world,
                caster_oid,
                hater,
                f64::from(skill.affect_range),
            )
            || helpers::is_dead(world, hater)
        {
            continue;
        }
        let hate = world
            .objects
            .get_component::<data::model::npc::AggroList>(&hater)
            .and_then(|a| a.0.get(&caster_oid))
            .map_or(0.0, |i| i.hate);
        if hate <= 0.0 {
            continue;
        }
        let calm = {
            let Some(aggro) = world
                .objects
                .get_component_mut::<data::model::npc::AggroList>(&hater)
            else {
                continue;
            };
            if let Some(entry) = aggro.0.get_mut(&caster_oid) {
                entry.hate -= hate;
            }
            aggro.most_hated().is_none()
        };
        if calm {
            crate::game_loop::ai::go_calm(world, hater);
        }
        crate::game_loop::npc::minions::add_hate(world, hater, target_oid, hate);
    }
}
