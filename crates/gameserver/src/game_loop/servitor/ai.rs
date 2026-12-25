//! Servitor AI and owner commands: the follow tick, attack/stop orders, the
//! action-bar packet, and ordered skill use.

use super::is_hungry;
use super::is_uncontrollable;
use super::npc_template_id;
use super::pet_of;
use super::servitors_of;
use super::sync_pet_row;
use super::unsummon;
use crate::game_loop::combat::target;
use crate::game_loop::npc::ai::force_attack_target;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::{helpers, skills};
use crate::model::components::space::Position;
use crate::model::components::summons::{ServitorOf, SummonCastOrder, SummonHold};
use crate::world::World;

/// `Summon.PASSIVE_SUMMONS` — "Sin eater, Big Boom, Wyvern can't attack with
/// attack button": 12564, 12621 and 14702..=14736.
fn is_passive_summon(npc_id: i32) -> bool {
    npc_id == 12564 || npc_id == 12621 || (14702..=14736).contains(&npc_id)
}

/// `SummonAI._startFollow == false` — see [`SummonHold`].
fn is_on_hold(world: &World, summon_oid: i32) -> bool {
    world.objects.has_component::<SummonHold>(&summon_oid)
}

/// The summon's AI is in `Intention.ATTACK`.
fn is_attacking(world: &World, summon_oid: i32) -> bool {
    world
        .objects
        .get_component::<crate::model::npc::NpcAi>(&summon_oid)
        .is_some_and(|ai| ai.intention == crate::model::npc::NpcIntention::Attack)
}

/// Java `Summon.setFollowStatus(value)`.
///
/// `true` is `setIntention(FOLLOW, owner)`, which leaves `_startFollow` alone.
/// `false` is `setIntention(IDLE)`, and `SummonAI.onIntentionIdle` clears
/// `_startFollow` on the way — so it also puts the summon on Hold — and stops
/// it where it stands.
fn set_follow_status(world: &mut World, summon_oid: i32, value: bool) {
    if let Some(l) = world.objects.get_component_mut::<ServitorOf>(&summon_oid) {
        l.following = value;
    }
    if !value {
        world.objects.add_components(&summon_oid, SummonHold);
        crate::game_loop::npc::ai::stop_npc(world, summon_oid);
    }
}

/// `Summon.setImmobilized(value)` past `Creature.setImmobilized`: rooted, the
/// summon remembers whether it was following and stops following; released,
/// it gets that follow state back.
pub(crate) fn set_immobilized_follow(world: &mut World, summon_oid: i32, value: bool) {
    use crate::model::components::summons::SummonPreviousFollow;
    if value {
        let following = world
            .objects
            .get_component::<ServitorOf>(&summon_oid)
            .is_some_and(|l| l.following);
        world
            .objects
            .add_components(&summon_oid, SummonPreviousFollow(following));
        if following {
            set_follow_status(world, summon_oid, false);
        }
    } else {
        let previous = world
            .objects
            .get_component::<SummonPreviousFollow>(&summon_oid)
            .is_none_or(|p| p.0);
        set_follow_status(world, summon_oid, previous);
    }
}

/// `getAI().setIntention(Intention.FOLLOW, owner)` on a summon that may be
/// doing something else: whatever it was attacking or walking up to cast on
/// is dropped and it trails its owner. The Hold toggle is not touched.
pub(super) fn set_follow_intention(world: &mut World, summon_oid: i32) {
    crate::game_loop::npc::ai::clear_aggro(world, summon_oid);
    world
        .objects
        .remove_component::<SummonCastOrder>(&summon_oid);
    crate::game_loop::npc::ai::set_active_intention(world, summon_oid);
    if let Some(l) = world.objects.get_component_mut::<ServitorOf>(&summon_oid) {
        l.following = true;
    }
}

/// Java `SummonAI.onIntentionActive` → `setIntention(AI_INTENTION_FOLLOW,
/// owner)`: an idle servitor trails its owner.
///
/// Run from the NPC AI tick. A servitor with a live attack target is left
/// alone — the ordinary NPC attack think drives it from that point, exactly as
/// it does for a mob, because "attack whoever is on the aggro list" is the
/// same behaviour once the owner's order has seeded that list.
///
/// `SummonAI.thinkAttack`'s first leg lives here too: a target that is dead
/// or gone ends the attack, and the summon goes back to its owner unless it
/// is on Hold (`if (_startFollow) setFollowStatus(true)`).
pub(crate) fn servitor_follow_tick(world: &mut World, servitor_oid: i32) {
    if !world.objects.has_component::<ServitorOf>(&servitor_oid) {
        return;
    }
    // `SummonAI.onActionThink`: nothing while a cast runs. When it ends,
    // `onActionFinishCasting` → `setFollowStatus(_startFollow)` is the
    // not-attacking leg below.
    if world
        .objects
        .has_component::<crate::model::components::combat::Casting>(&servitor_oid)
    {
        return;
    }
    // A pet on a fetch errand (`Intention.PICK_UP`) is not idle: its follow
    // flag is down until `pet::end_pickup` puts it back.
    if world
        .objects
        .has_component::<crate::model::components::summons::SummonPickup>(&servitor_oid)
    {
        return;
    }
    if is_attacking(world, servitor_oid) {
        let target_alive = world
            .objects
            .get_component::<crate::model::npc::AggroList>(&servitor_oid)
            .and_then(crate::model::npc::AggroList::most_hated)
            .is_some_and(|t| {
                world
                    .objects
                    .get_component::<crate::model::components::stats::Vitals>(&t)
                    .is_some_and(|v| !v.dead)
            });
        if target_alive {
            // Busy attacking: leave it to the attack think.
            return;
        }
        // `checkTargetLostOrDead` → `setTarget(null)`.
        crate::game_loop::npc::ai::clear_aggro(world, servitor_oid);
        crate::game_loop::npc::ai::set_active_intention(world, servitor_oid);
    }
    let following = world
        .objects
        .get_component::<ServitorOf>(&servitor_oid)
        .is_some_and(|l| l.following);
    if !following {
        if is_on_hold(world, servitor_oid) {
            return;
        }
        set_follow_status(world, servitor_oid, true);
    }
    let Some(owner_oid) = super::owner_of(world, servitor_oid) else {
        return;
    };
    // A `_startAvoid` left over from a blow taken while the avoid task was
    // stopped: the task runs again now the summon follows.
    if world
        .objects
        .has_component::<crate::model::components::summons::SummonAvoidPending>(&servitor_oid)
    {
        world.scheduler.schedule(
            world.tick + 1,
            crate::scheduler::ScheduledTask::SummonAvoid {
                summon_oid: servitor_oid,
            },
        );
    }
    // `CreatureFollowTaskManager.follow(summon, -1)`, once a second: back to
    // a fresh `Rnd.get(50, 100)` of the owner, in 3D, by `moveToPawn`. An
    // owner gone or more than 3000 away ends it with
    // `setFollowStatus(false)` — IDLE, which also puts the summon on Hold.
    if !crate::game_loop::npc::ai::follow::follow_step(world, servitor_oid, owner_oid) {
        set_follow_status(world, servitor_oid, false);
    }
}

/// `SummonAI.thinkCast` — the summon holds an ordered skill it could not cast
/// yet. Returns whether the order is still what the summon is doing, in which
/// case the caller thinks about nothing else this pass.
///
/// A vanished target drops the order and sends the summon back to its owner
/// (`summon.setFollowStatus(true)`, Hold or not). Out of range it walks
/// (`maybeMoveToPawn(target, getMagicalAttackRange(skill))`); in range it
/// casts.
pub(crate) fn summon_cast_think(world: &mut World, summon_oid: i32) -> bool {
    let Some(order) = world
        .objects
        .get_component::<SummonCastOrder>(&summon_oid)
        .copied()
    else {
        return false;
    };
    // `if (summon.isCastingNow(SkillCaster::isAnyNormalType)) return;`
    if world
        .objects
        .has_component::<crate::model::components::combat::Casting>(&summon_oid)
    {
        return true;
    }
    let skill = skills::skill_by_id(world, order.skill_id, order.skill_level);
    let target_here = world
        .objects
        .has_component::<Position>(&order.target_object_id);
    let (Some(skill), true) = (skill, target_here) else {
        world
            .objects
            .remove_component::<SummonCastOrder>(&summon_oid);
        set_follow_status(world, summon_oid, true);
        return false;
    };
    if !in_cast_range(world, summon_oid, order.target_object_id, &skill) {
        walk_to(world, summon_oid, order.target_object_id);
        return true;
    }
    world
        .objects
        .remove_component::<SummonCastOrder>(&summon_oid);
    crate::game_loop::npc::ai::stop_npc(world, summon_oid);
    crate::game_loop::npc::cast::cast_ordered_by_owner(
        world,
        summon_oid,
        order.target_object_id,
        &skill,
    );
    true
}

/// `maybeMoveToPawn`'s reach test: the skill's cast range plus both collision
/// radii, measured flat. A skill with no range (`offset < 0`, and the self
/// skills at 0) never asks for a walk.
fn in_cast_range(
    world: &World,
    summon_oid: i32,
    target_oid: i32,
    skill: &crate::model::skill::Skill,
) -> bool {
    if skill.cast_range <= 0 || summon_oid == target_oid {
        return true;
    }
    let radius = |oid: i32| {
        world
            .objects
            .get_component::<crate::model::components::space::Collision>(&oid)
            .map_or(0.0, |c| c.radius)
    };
    let reach = f64::from(skill.cast_range) + radius(summon_oid) + radius(target_oid);
    crate::game_loop::space::distance::distance_2d(world, summon_oid, target_oid)
        .is_none_or(|d| d <= reach)
}

/// Walk to where `target_oid` stands.
fn walk_to(world: &mut World, summon_oid: i32, target_oid: i32) {
    if let Some(dest) = world
        .objects
        .get_component::<Position>(&target_oid)
        .copied()
    {
        crate::game_loop::npc::ai::move_npc_to(world, summon_oid, dest.x, dest.y, dest.z);
    }
}

/// The owner orders are **summon-scoped, not servitor-scoped.** A pet carries
/// the same [`ServitorOf`] link as a skill-summoned servitor (see its doc:
/// "owned summon is the same relationship whether it came from a skill or a
/// collar"), so `PetAttack`/`PetStop`/`PetHold` and their `Servitor*` twins are
/// the same three primitives pointed at a different id. The pair of thin
/// wrappers under each one is what picks the id; the guards that *do* differ —
/// a pet can starve, a servitor cannot — stay up in `player_actions`.
///
/// Java `Summon.doAttack(target)` — `setTarget(target)` +
/// `setIntention(ATTACK, target)`, with no check of its own: the order
/// handlers run [`can_attack`] first, and `Betray` goes straight here to turn
/// a servitor on its owner.
///
/// It seeds hate and switches the AI to attack, the same primitive `GetAgro`
/// and `Confuse` use — the ported NPC AI derives its target from the aggro
/// list each think rather than caching one. The Hold toggle is left as it is,
/// which is what decides where the summon goes once the target is dead.
pub(crate) fn summon_attack(world: &mut World, summon_oid: i32, target_oid: i32) -> bool {
    if super::owner_of(world, summon_oid).is_none() {
        return false;
    }
    world
        .objects
        .remove_component::<SummonCastOrder>(&summon_oid);
    // An ordered attack stops the trailing, or the summon would drift home
    // between swings.
    if let Some(l) = world.objects.get_component_mut::<ServitorOf>(&summon_oid) {
        l.following = false;
    }
    force_attack_target(world, summon_oid, target_oid);
    // `if (target.isFakePlayer() && !FAKE_PLAYER_AUTO_ATTACKABLE)
    // _owner.updatePvPStatus()`.
    crate::game_loop::npc::fake_player::flag_striker(world, summon_oid, target_oid);
    true
}

/// The body `PetAttack` and `ServitorAttack` share past their own guards:
///
/// ```java
/// if ((player.calculateDistance3D(target) > 3000) || !GeoEngine.getInstance().canMoveToTarget(from, target))
///     summon.getAI().setIntention(Intention.FOLLOW, player);
/// else if (summon.canAttack(target, ctrlPressed))
///     summon.doAttack(target);
/// ```
///
/// The range is measured from the **owner** in both handlers; the path check
/// starts at `geo_from` — the pet in `PetAttack`, the player in
/// `ServitorAttack`. Returns whether the attack was ordered.
pub(crate) fn summon_attack_order(
    world: &mut World,
    summon_oid: i32,
    target_oid: i32,
    ctrl_pressed: bool,
    geo_from: i32,
) -> bool {
    let Some(owner_oid) = super::owner_of(world, summon_oid) else {
        return false;
    };
    let Some(distance) =
        crate::game_loop::space::distance::distance_3d(world, owner_oid, target_oid)
    else {
        return false;
    };
    let reachable = match (
        maybe_position(world, geo_from),
        maybe_position(world, target_oid),
    ) {
        (Some(f), Some(t)) => world
            .geo_of(geo_from)
            .can_move_to_target(f.x, f.y, f.z, t.x, t.y, t.z),
        _ => false,
    };
    if distance > 3000.0 || !reachable {
        // Too far — Java falls back to following rather than obeying.
        set_follow_intention(world, summon_oid);
        return false;
    }
    if !can_attack(world, summon_oid, owner_oid, target_oid, ctrl_pressed) {
        return false;
    }
    summon_attack(world, summon_oid, target_oid)
}

/// Java `Summon.canAttack(target, ctrlPressed)`, check for check.
fn can_attack(
    world: &mut World,
    summon_oid: i32,
    owner_oid: i32,
    target_oid: i32,
    ctrl_pressed: bool,
) -> bool {
    use crate::network::server_packets::sm_ids;

    if target_oid == summon_oid || target_oid == owner_oid {
        return false;
    }
    // "Sin eater, Big Boom, Wyvern can't attack with attack button."
    let npc_id = npc_template_id(world, summon_oid).unwrap_or(0);
    if is_passive_summon(npc_id) {
        send_action_failed_to(world, owner_oid);
        return false;
    }
    let refuse = |world: &World, sm: i16| {
        helpers::send_sm_bare_to_player(world, owner_oid, sm);
        send_action_failed_to(world, owner_oid);
    };
    if crate::game_loop::skills::abnormal::flags_of(world, summon_oid)
        & crate::model::skill::effect_flag::BETRAYED
        != 0
    {
        refuse(
            world,
            sm_ids::YOUR_PET_SERVITOR_IS_UNRESPONSIVE_AND_WILL_NOT_OBEY_ANY_ORDERS,
        );
        return false;
    }
    let owner_level = world
        .objects
        .get_component::<crate::model::Player>(&owner_oid)
        .map_or(0, |p| p.level);
    if world
        .objects
        .get_component::<crate::model::components::summons::PetOf>(&summon_oid)
        .is_some_and(|p| p.level - owner_level > 20)
    {
        refuse(world, sm_ids::YOUR_PET_IS_TOO_HIGH_LEVEL_TO_CONTROL);
        return false;
    }
    // The owner waits for the Olympiad battle to begin.
    if crate::game_loop::olympiad::matches::is_held_back(world, owner_oid) {
        send_action_failed_to(world, owner_oid);
        return false;
    }
    if crate::game_loop::combat::pvp::is_siege_friend(world, owner_oid, target_oid) {
        refuse(
            world,
            sm_ids::FORCE_ATTACK_IS_IMPOSSIBLE_AGAINST_A_TEMPORARY_ALLIED_MEMBER_DURING_A_SIEGE,
        );
        return false;
    }
    if crate::game_loop::space::zones::is_inside_peace_zone(world, summon_oid, target_oid) {
        helpers::send_sm_bare_to_player(
            world,
            owner_oid,
            sm_ids::YOU_MAY_NOT_ATTACK_THIS_TARGET_IN_A_PEACEFUL_ZONE,
        );
        return false;
    }
    // `isLockedTarget()`.
    if world
        .objects
        .has_component::<crate::model::components::combat::LockedTarget>(&summon_oid)
    {
        helpers::send_sm_bare_to_player(world, owner_oid, sm_ids::FAILED_TO_CHANGE_ENMITY);
        return false;
    }
    // "Summons can attack NPCs even when the owner cannot." Anything else
    // that is not open to attack wants Ctrl; without it the summon stops
    // trailing its owner and goes to the target instead.
    if !auto_attackable_by(world, target_oid, owner_oid)
        && !ctrl_pressed
        && !helpers::is_npc(world, target_oid)
    {
        world
            .objects
            .remove_component::<SummonCastOrder>(&summon_oid);
        crate::game_loop::npc::ai::clear_aggro(world, summon_oid);
        crate::game_loop::npc::ai::set_active_intention(world, summon_oid);
        set_follow_status(world, summon_oid, false);
        walk_to(world, summon_oid, target_oid);
        helpers::send_sm_bare_to_player(world, owner_oid, sm_ids::INVALID_TARGET);
        return false;
    }
    // "Siege golems AI doesn't support attacking other than doors/walls at
    // the moment" — and nothing but a siege weapon attacks a door.
    !world
        .objects
        .has_component::<crate::model::door::Door>(&target_oid)
        || crate::game_loop::npc::npc_template(world, summon_oid)
            .and_then(|t| t.race)
            .is_some_and(|r| r == crate::enums::Race::SiegeWeapon as i32)
}

/// Java `target.isAutoAttackable(attacker)` for a player `attacker`. A summon
/// answers for its owner (`Summon.isAutoAttackable`); everything else is
/// [`target::is_auto_attackable`].
fn auto_attackable_by(world: &World, target_oid: i32, attacker_oid: i32) -> bool {
    match super::owner_of(world, target_oid) {
        Some(target_owner) => crate::game_loop::combat::pvp::is_player_auto_attackable(
            world,
            attacker_oid,
            target_owner,
        ),
        None => target::is_auto_attackable(world, attacker_oid, target_oid),
    }
}

fn send_action_failed_to(world: &World, player_oid: i32) {
    if let Some(client_id) = helpers::client_for_player(world, player_oid) {
        helpers::send_action_failed(world, client_id);
    }
}

/// `Summon.useMagic`'s Olympiad gate: nothing hostile before the battle.
fn held_back_before_battle(
    world: &World,
    owner_oid: i32,
    skill: &crate::model::skill::Skill,
) -> bool {
    let held =
        skill.is_bad() && crate::game_loop::olympiad::matches::is_held_back(world, owner_oid);
    if held {
        send_action_failed_to(world, owner_oid);
    }
    held
}

/// Java `Summon.cancelAction()`:
///
/// ```java
/// if (!isMovementDisabled()) getAI().setIntention(Intention.ACTIVE);
/// ```
///
/// The target and any pending cast are dropped and the summon stops; from
/// `ACTIVE`, `SummonAI.onIntentionActive` trails the owner again only when
/// the summon is not on Hold. A rooted or stunned summon ignores the order.
pub(crate) fn summon_stop(world: &mut World, summon_oid: i32) -> bool {
    if crate::game_loop::skills::abnormal::is_movement_disabled(world, summon_oid) {
        return false;
    }
    crate::game_loop::npc::ai::stop_npc(world, summon_oid);
    set_active(world, summon_oid);
    true
}

/// `getAI().setIntention(Intention.ACTIVE)` on a summon: the target and any
/// pending cast are dropped, and `SummonAI.onIntentionActive` trails the
/// owner again only when the summon is not on Hold.
pub(super) fn set_active(world: &mut World, summon_oid: i32) {
    crate::game_loop::npc::ai::clear_aggro(world, summon_oid);
    world
        .objects
        .remove_component::<SummonCastOrder>(&summon_oid);
    crate::game_loop::npc::ai::set_active_intention(world, summon_oid);
    let follow = !is_on_hold(world, summon_oid);
    if let Some(l) = world.objects.get_component_mut::<ServitorOf>(&summon_oid) {
        l.following = follow;
    }
}

/// `getAI().setIntention(Intention.IDLE)` on a summon (`Betray.onExit`):
/// it drops its target and any pending cast, and `SummonAI.onIntentionIdle`
/// clears `_startFollow` — Hold — and stops it where it stands
/// ([`set_follow_status`]`(false)`). The drop is [`set_follow_intention`]'s;
/// the follow flag it raises is lowered again straight after.
pub(crate) fn summon_idle(world: &mut World, summon_oid: i32) {
    set_follow_intention(world, summon_oid);
    set_follow_status(world, summon_oid, false);
}

/// `Player.doDie`'s servitor step: every servitor that is not betrayed drops
/// what it was doing (`cancelAction()`); a betrayed one tells the owner it is
/// not listening. The pet is not part of Java's loop.
pub(crate) fn on_owner_death(world: &mut World, owner_oid: i32) {
    use crate::network::server_packets::sm_ids;
    for servitor in servitors_of(world, owner_oid) {
        if crate::game_loop::skills::abnormal::flags_of(world, servitor)
            & crate::model::skill::effect_flag::BETRAYED
            != 0
        {
            helpers::send_sm_bare_to_player(
                world,
                owner_oid,
                sm_ids::YOUR_PET_SERVITOR_IS_UNRESPONSIVE_AND_WILL_NOT_OBEY_ANY_ORDERS,
            );
            continue;
        }
        summon_stop(world, servitor);
    }
}

/// `SummonAI.notifyFollowStatusChange()` — the Hold button. Returns the new
/// `_startFollow`.
///
/// ```java
/// _startFollow = !_startFollow;
/// switch (getIntention()) {
///     case ACTIVE: case FOLLOW: case IDLE: case MOVE_TO: case PICK_UP:
///         _actor.asSummon().setFollowStatus(_startFollow);
/// }
/// ```
///
/// Pressed while the summon attacks or casts it only flips the toggle: the
/// fight goes on, and the toggle decides what happens after it.
pub(crate) fn summon_toggle_follow(world: &mut World, summon_oid: i32) -> Option<bool> {
    if !world.objects.has_component::<ServitorOf>(&summon_oid) {
        return None;
    }
    let start_follow = is_on_hold(world, summon_oid);
    if start_follow {
        world.objects.remove_component::<SummonHold>(&summon_oid);
    } else {
        world.objects.add_components(&summon_oid, SummonHold);
    }
    let busy = is_attacking(world, summon_oid)
        || world.objects.has_component::<SummonCastOrder>(&summon_oid)
        || world
            .objects
            .has_component::<crate::model::components::combat::Casting>(&summon_oid);
    if !busy {
        set_follow_status(world, summon_oid, start_follow);
    }
    Some(start_follow)
}

/// `PetMove` / `ServitorMove` — walk to where the owner's target is standing.
///
/// Java drops follow first (`setFollowStatus(false)`, which also leaves the
/// summon on Hold) and sets `AI_INTENTION_MOVE_TO` on the *target's location*,
/// not on the target itself: the summon walks to a spot and stops, rather than
/// chasing. Refused when the summon is the target, when it cannot move, and
/// (for a servitor) when it is betrayed — all checked by the caller.
pub(crate) fn summon_move_to_target(world: &mut World, summon_oid: i32, target_oid: i32) -> bool {
    let Some(dest) = world
        .objects
        .get_component::<Position>(&target_oid)
        .copied()
    else {
        return false;
    };
    // The new intention replaces an attack or a pending cast.
    crate::game_loop::npc::ai::clear_aggro(world, summon_oid);
    world
        .objects
        .remove_component::<SummonCastOrder>(&summon_oid);
    crate::game_loop::npc::ai::set_active_intention(world, summon_oid);
    set_follow_status(world, summon_oid, false);
    crate::game_loop::npc::ai::move_npc_to(world, summon_oid, dest.x, dest.y, dest.z);
    true
}

/// `Player.onTeleported`'s per-summon AI step, around the teleport itself:
///
/// ```java
/// s.setFollowStatus(false);
/// s.teleToLocation(getLocation(), false);
/// ((SummonAI) s.getAI()).setStartFollowController(true);
/// s.setFollowStatus(true);
/// ```
///
/// Whatever it was doing is dropped, Hold is released and it trails its owner.
pub(super) fn follow_after_teleport(world: &mut World, summon_oid: i32) {
    set_follow_intention(world, summon_oid);
    world.objects.remove_component::<SummonHold>(&summon_oid);
}

/// `ServitorHold` / `ServitorAttack` / `ServitorStop` / `ServitorMove` /
/// `ServitorMode` / `UnsummonServitor` / `ServitorSkillUse` — the
/// `handlers/actions/user/*` entries that order the player's servitors.
///
/// Routed here by handler **name** from `game_loop::client::actions`, which owns
/// `RequestActionUse` and its guards; this function is only the servitor half.
///
/// Every handler opens with "do you even have one" and then orders **each**
/// servitor in turn. A servitor under Betray (1380) obeys nothing: the owner
/// is told so, and Java's lambdas skip it (`return` inside `forEach`) except
/// in `ServitorMove` and `UnsummonServitor`, whose plain loops stop there.
pub(crate) fn handle_servitor_action(
    world: &mut World,
    client_id: u32,
    owner_oid: i32,
    handler: &str,
    option: i32,
    ctrl_pressed: bool,
    shift_pressed: bool,
) {
    use crate::network::server_packets::sm_ids;

    let servitors = servitors_of(world, owner_oid);
    if servitors.is_empty() {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::YOU_DO_NOT_HAVE_A_SERVITOR);
        return;
    }
    let betrayed = |world: &World, servitor: i32| {
        crate::game_loop::skills::abnormal::flags_of(world, servitor)
            & crate::model::skill::effect_flag::BETRAYED
            != 0
    };
    let unresponsive = |world: &World| {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOUR_PET_SERVITOR_IS_UNRESPONSIVE_AND_WILL_NOT_OBEY_ANY_ORDERS,
        );
    };
    match handler {
        // `option` is the skill id the row binds; the level comes from what
        // each servitor knows. Java tests `getAnyServitor()` for betrayal on
        // every pass, not the servitor being ordered.
        "ServitorSkillUse" => {
            let any = servitors[0];
            for servitor in servitors {
                if betrayed(world, any) {
                    unresponsive(world);
                    continue;
                }
                use_servitor_skill(
                    world,
                    owner_oid,
                    servitor,
                    option,
                    ctrl_pressed,
                    shift_pressed,
                );
            }
        }
        "ServitorAttack" => {
            // `player.getTarget()` — no target, nothing to order.
            let Some(target_oid) = target::current(world, owner_oid) else {
                return;
            };
            // The handler has no betrayal check of its own: `canAttack`
            // refuses a betrayed servitor, after its passive-summon leg.
            for servitor in servitors {
                summon_attack_order(world, servitor, target_oid, ctrl_pressed, owner_oid);
            }
        }
        "ServitorStop" => {
            for servitor in servitors {
                if betrayed(world, servitor) {
                    unresponsive(world);
                    continue;
                }
                summon_stop(world, servitor);
            }
        }
        // `ServitorMove` — walk to the owner's target. Java skips a summon
        // that *is* the target and one that cannot move.
        "ServitorMove" => {
            let Some(target_oid) = target::current(world, owner_oid) else {
                return;
            };
            for servitor in servitors {
                if target_oid == servitor
                    || crate::game_loop::skills::abnormal::is_movement_disabled(world, servitor)
                {
                    continue;
                }
                if betrayed(world, servitor) {
                    unresponsive(world);
                    return;
                }
                summon_move_to_target(world, servitor, target_oid);
            }
        }
        // `ServitorMode` — option 1 passive, option 2 defending
        // (`SummonAI.setDefending`). What the flag then does is in
        // `combat::damage::npc_receive_damage`.
        "ServitorMode" => {
            let defending = match option {
                1 => false,
                2 => true,
                // Java's switch has no default: an unknown option changes
                // nothing.
                _ => return,
            };
            for servitor in servitors {
                if betrayed(world, servitor) {
                    unresponsive(world);
                    continue;
                }
                if let Some(l) = world.objects.get_component_mut::<ServitorOf>(&servitor) {
                    l.defending = defending;
                }
            }
        }
        // `UnsummonServitor` — "Removes shackles from the Servitor and sets him
        // free." Any servitor that is betrayed or busy fighting refuses for
        // all of them; otherwise a targeted servitor of the player's own goes
        // alone, and with no such target they all go.
        "UnsummonServitor" => {
            for &servitor in &servitors {
                if betrayed(world, servitor) {
                    unresponsive(world);
                    return;
                }
                if is_engaged(world, servitor) {
                    helpers::send_sm_bare_to_client(
                        world,
                        client_id,
                        sm_ids::A_SERVITOR_WHOM_IS_ENGAGED_IN_BATTLE_CANNOT_BE_DE_ACTIVATED,
                    );
                    return;
                }
            }
            match target::current(world, owner_oid) {
                Some(target) if servitors.contains(&target) => {
                    unsummon(world, target);
                }
                _ => {
                    for servitor in servitors {
                        unsummon(world, servitor);
                    }
                }
            }
        }
        "ServitorHold" => {
            for servitor in servitors {
                if betrayed(world, servitor) {
                    unresponsive(world);
                    continue;
                }
                // `notifyFollowStatusChange()`.
                summon_toggle_follow(world, servitor);
            }
        }
        // Explicit rather than a catch-all: `player_actions` routes by handler
        // name, and a name added there but not here must be as visible as one
        // with no arm at all — silently toggling follow is the one outcome
        // that would look like it worked.
        other => tracing::warn!("servitor action: no arm for handler {other}"),
    }
}

/// Java's shared "busy fighting" test for the two unsummon handlers:
/// `isAttackingNow() || isInCombat() || isMovementDisabled()`.
fn is_engaged(world: &World, summon_oid: i32) -> bool {
    let mid_swing = world
        .objects
        .get_component::<crate::model::components::combat::AttackState>(&summon_oid)
        .is_some_and(|st| st.attack_end_tick > world.tick);
    mid_swing
        || crate::game_loop::client::user_commands::in_combat(world, summon_oid)
        || crate::game_loop::skills::abnormal::is_movement_disabled(world, summon_oid)
}

/// `PetHold` / `PetAttack` / `PetStop` / `PetMove` / `UnsummonPet` /
/// `PetSkillUse` — the pet window's orders.
///
/// The servitor twin is [`handle_servitor_action`]; the primitives underneath
/// are shared (see [`summon_attack`]) and only the *guards* differ. A pet can
/// starve, which is what `isUncontrollable()` reads — a hunger gauge at 0 makes
/// it ignore its owner — and `UnsummonPet` additionally refuses on death,
/// combat and hunger, because putting a pet back in its collar persists it.
pub(crate) fn handle_pet_action(
    world: &mut World,
    client_id: u32,
    owner_oid: i32,
    handler: &str,
    option: i32,
    ctrl_pressed: bool,
    shift_pressed: bool,
) {
    use crate::network::server_packets::sm_ids;

    // `PetSkillUse` alone opens with `if (player.getTarget() == null)
    // return;` — silent, before it looks for the pet at all.
    if handler == "PetSkillUse" && target::current(world, owner_oid).is_none() {
        return;
    }

    // `player.getPet() == null || !player.getPet().isPet()`. A skill-summoned
    // servitor is not a pet, and these buttons do not reach it.
    let Some(pet_oid) = pet_of(world, owner_oid) else {
        helpers::send_sm_and_action_failed(world, client_id, sm_ids::YOU_DO_NOT_HAVE_A_PET, &[]);
        return;
    };
    // `Pet.isUncontrollable()` — the hunger gauge is at 0.
    if is_uncontrollable(world, pet_oid) {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::WHEN_YOUR_PET_S_HUNGER_GAUGE_IS_AT_0_YOU_CANNOT_USE_YOUR_PET,
            &[],
        );
        return;
    }
    let betrayed = crate::game_loop::skills::abnormal::flags_of(world, pet_oid)
        & crate::model::skill::effect_flag::BETRAYED
        != 0;
    if betrayed {
        // Java's `UnsummonPet` sends the *hunger* message on this branch — a
        // copy-paste slip in the reference, ported as-is rather than corrected,
        // because a client that sees a different string here has diverged from
        // the server it is meant to match. Every other pet handler sends the
        // unresponsive one.
        let msg = if handler == "UnsummonPet" {
            sm_ids::WHEN_YOUR_PET_S_HUNGER_GAUGE_IS_AT_0_YOU_CANNOT_USE_YOUR_PET
        } else {
            sm_ids::YOUR_PET_SERVITOR_IS_UNRESPONSIVE_AND_WILL_NOT_OBEY_ANY_ORDERS
        };
        helpers::send_sm_and_action_failed(world, client_id, msg, &[]);
        return;
    }

    match handler {
        "PetAttack" => {
            let Some(target_oid) = target::current(world, owner_oid) else {
                return;
            };
            summon_attack_order(world, pet_oid, target_oid, ctrl_pressed, pet_oid);
        }
        "PetStop" => {
            summon_stop(world, pet_oid);
        }
        "PetMove" => {
            let Some(target_oid) = target::current(world, owner_oid) else {
                return;
            };
            if target_oid == pet_oid
                || crate::game_loop::skills::abnormal::is_movement_disabled(world, pet_oid)
            {
                return;
            }
            summon_move_to_target(world, pet_oid, target_oid);
        }
        "UnsummonPet" => unsummon_pet(world, client_id, owner_oid, pet_oid),
        "PetSkillUse" => use_pet_skill(
            world,
            client_id,
            owner_oid,
            pet_oid,
            option,
            ctrl_pressed,
            shift_pressed,
        ),
        "PetHold" => {
            // `notifyFollowStatusChange()`.
            summon_toggle_follow(world, pet_oid);
        }
        other => tracing::warn!("pet action: no arm for handler {other}"),
    }
}

/// `UnsummonPet.useAction`'s tail — the three refusals past the shared guards,
/// then `Pet.unSummon`.
fn unsummon_pet(world: &mut World, client_id: u32, owner_oid: i32, pet_oid: i32) {
    use crate::network::server_packets::sm_ids;
    if helpers::is_dead(world, pet_oid) {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::DEAD_PETS_CANNOT_BE_RETURNED_TO_THEIR_SUMMONING_ITEM,
            &[],
        );
        return;
    }
    if is_engaged(world, pet_oid) {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::A_PET_CANNOT_BE_UNSUMMONED_DURING_BATTLE,
            &[],
        );
        return;
    }
    if is_hungry(world, pet_oid) {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::YOU_MAY_NOT_RESTORE_A_HUNGRY_PET,
            &[],
        );
        return;
    }
    // `Pet.unSummon` stores the pet before the entity goes away — without this
    // the session's hp/exp/fed deltas are lost, the same trap the `/mount` path
    // documents.
    sync_pet_row(world, owner_oid);
    unsummon(world, pet_oid);
}

/// `handlers/playeractions/PetSkillUse` — the owner presses one of the pet's
/// action-bar buttons and the **pet** casts it.
///
/// Unlike `ServitorSkillUse`, the level is not the one the NPC template
/// declares: a pet levels independently of its species, so `PetData` resolves
/// `(skillId, petLevel) → level` (see
/// [`PetTemplate::available_level`](crate::data::pet_data::PetTemplate::available_level)).
/// Level 0 back means this is not this pet's skill, and Java casts nothing.
fn use_pet_skill(
    world: &mut World,
    client_id: u32,
    owner_oid: i32,
    pet_oid: i32,
    skill_id: i32,
    ctrl_pressed: bool,
    shift_pressed: bool,
) {
    use crate::network::server_packets::sm_ids;

    let (pet_level, owner_level) = (
        world
            .objects
            .get_component::<crate::model::components::summons::PetOf>(&pet_oid)
            .map(|p| p.level)
            .unwrap_or(0),
        world
            .objects
            .get_component::<crate::model::Player>(&owner_oid)
            .map(|p| p.level)
            .unwrap_or(0),
    );
    // "Your pet is too high level to control." — a pet more than 20 levels
    // above its owner stops taking orders.
    if pet_level - owner_level > 20 {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::YOUR_PET_IS_TOO_HIGH_LEVEL_TO_CONTROL,
            &[],
        );
        return;
    }

    let max_skill_level = world.data.skill_data.max_level(skill_id);
    let level = npc_template_id(world, pet_oid)
        .and_then(|id| world.data.pet_data.get(id))
        .map(|t| t.available_level(skill_id, pet_level, max_skill_level))
        .unwrap_or(0);
    if level > 0
        && let Some(skill) = skills::skill_by_id(world, skill_id, level)
    {
        // `pet.setTarget(player.getTarget())` then `pet.useMagic(skill, null,
        // (targetType == SELF) || ctrlPressed, shiftPressed)`.
        let force_use =
            skill.target_type == crate::model::skill::target::TargetType::Self_ || ctrl_pressed;
        summon_use_magic(world, owner_oid, pet_oid, &skill, force_use, shift_pressed);
    }

    // SKIP(census): `if (optionId == PET_SWITCH_STANCE) pet.switchMode()`.
    // Skill 6054 is declared only by npcs 1601–1603 (the "Super … Z" cats),
    // which no skill on this dist summons and no collar produces — the stance
    // toggle has no carrier here.
}

/// Java `Summon.useMagic(skill, item, forceUse, dontMove)` — the owner-ordered
/// cast, refusal for refusal:
///
/// 1. a dead summon, a passive skill or a cast already running: nothing;
/// 2. the target: the owner for `OWNER_PET`, else what the skill's target
///    type makes of the owner's target — and a **player** target (or a summon,
///    whose `asPlayer()` is its owner) that the owner could not attack needs
///    `forceUse`, or it is `INVALID_TARGET`;
/// 3. no target: `YOUR_TARGET_CANNOT_BE_FOUND`;
/// 4. on reuse: `THAT_PET_SERVITOR_SKILL_CANNOT_BE_USED_BECAUSE_IT_IS_RECHARGING`;
/// 5. `NOT_ENOUGH_MP`, then `NOT_ENOUGH_HP` (`hp <= hpConsume`);
/// 6. `skill.checkCondition`, then the Olympiad gate: a bare `ActionFailed`;
/// 7. `setIntention(CAST, skill, target)` — `SummonAI.thinkCast` walks the
///    summon into range first ([`summon_cast_think`]).
///
/// `dont_move` (Shift) reaches Java's target handlers, which return no target
/// when the summon may not walk and stands outside the cast range; that is
/// step 3's message.
pub(crate) fn summon_use_magic(
    world: &mut World,
    owner_oid: i32,
    summon_oid: i32,
    skill: &crate::model::skill::Skill,
    force_use: bool,
    dont_move: bool,
) -> bool {
    use crate::model::skill::target::{OperateType, TargetType};
    use crate::network::server_packets::sm_ids;

    if helpers::is_dead(world, summon_oid) || skill.operate_type == OperateType::Passive {
        return false;
    }
    if world
        .objects
        .has_component::<crate::model::components::combat::Casting>(&summon_oid)
    {
        return false;
    }

    let self_targeted = matches!(skill.target_type, TargetType::Self_ | TargetType::None_);
    let target_oid = if skill.target_type == TargetType::OwnerPet {
        // `if (targetType == OWNER_PET) target = _owner` — the skill aims at
        // the owner whatever they have selected. Master Recharge (4025) is
        // the carrier.
        Some(owner_oid)
    } else {
        match target::current(world, owner_oid) {
            Some(current) => {
                // `currentTarget.asPlayer()`: the player, or a summon's owner.
                let current_player = world
                    .objects
                    .has_component::<crate::model::Player>(&current)
                    .then_some(current)
                    .or_else(|| super::owner_of(world, current));
                if !force_use
                    && let Some(tp) = current_player
                    && !crate::game_loop::combat::pvp::is_player_auto_attackable(
                        world, owner_oid, tp,
                    )
                {
                    helpers::send_sm_bare_to_player(world, owner_oid, sm_ids::INVALID_TARGET);
                    return false;
                }
                if self_targeted {
                    Some(summon_oid)
                } else if dont_move && !in_cast_range(world, summon_oid, current, skill) {
                    None
                } else {
                    Some(current)
                }
            }
            None => self_targeted.then_some(summon_oid),
        }
    };
    let Some(target_oid) = target_oid else {
        helpers::send_sm_bare_to_player(world, owner_oid, sm_ids::YOUR_TARGET_CANNOT_BE_FOUND);
        return false;
    };

    if skills::cast::is_reuse_locked(world, summon_oid, skill) {
        helpers::send_sm_bare_to_player(
            world,
            owner_oid,
            sm_ids::THAT_PET_SERVITOR_SKILL_CANNOT_BE_USED_BECAUSE_IT_IS_RECHARGING,
        );
        return false;
    }
    let (cur_hp, cur_mp) = world
        .objects
        .get_component::<crate::model::components::stats::Vitals>(&summon_oid)
        .map_or((0.0, 0.0), |v| (v.cur_hp, v.cur_mp));
    if cur_mp < f64::from(skill.mp_consume + skill.mp_initial_consume) {
        helpers::send_sm_bare_to_player(world, owner_oid, sm_ids::NOT_ENOUGH_MP);
        return false;
    }
    if cur_hp <= f64::from(skill.hp_consume) {
        helpers::send_sm_bare_to_player(world, owner_oid, sm_ids::NOT_ENOUGH_HP);
        return false;
    }
    if skills::conditions::check_cast(world, summon_oid, skill, target_oid).is_err() {
        send_action_failed_to(world, owner_oid);
        return false;
    }
    if held_back_before_battle(world, owner_oid, skill) {
        return false;
    }

    // `setIntention(CAST, skill, target)`.
    if in_cast_range(world, summon_oid, target_oid, skill) {
        world
            .objects
            .remove_component::<SummonCastOrder>(&summon_oid);
        crate::game_loop::npc::ai::stop_npc(world, summon_oid);
        return crate::game_loop::npc::cast::cast_ordered_by_owner(
            world, summon_oid, target_oid, skill,
        );
    }
    world.objects.add_components(
        &summon_oid,
        SummonCastOrder {
            skill_id: skill.id,
            skill_level: skill.level,
            target_object_id: target_oid,
        },
    );
    walk_to(world, summon_oid, target_oid);
    true
}

/// `handlers/actionhandlers/ServitorSkillUse` — the owner presses one of the
/// summon's action-bar buttons and the **servitor** casts it.
///
/// The skill must be one `PetSkillData.xml` lists for the servitor, which also
/// says at what level: the bindings in `ActionData.xml` cover every summon in
/// the game, so most rows name a skill this particular servitor has never had.
/// (Its NPC template lists skills too, at other levels or not at all.)
///
/// The cast itself goes through `npc_cast::start_cast`, the same path the AI
/// uses, so an ordered skill obeys the same MP cost, mute gates and cooldowns
/// as one the servitor chose itself.
pub(crate) fn use_servitor_skill(
    world: &mut World,
    owner_oid: i32,
    servitor_oid: i32,
    skill_id: i32,
    ctrl_pressed: bool,
    shift_pressed: bool,
) {
    let level = npc_template_id(world, servitor_oid)
        .and_then(|id| world.data.npc_data.get(id))
        .map_or(0, |t| {
            let max = world.data.skill_data.max_level(skill_id);
            world
                .data
                .pet_skills
                .available_level(t.id, t.level, skill_id, max)
        });
    if level == 0 {
        // Not this summon's skill — Java's handler simply finds nothing to
        // cast. Silent, as it is: the client only shows buttons the summon has.
        return;
    }
    let Some(skill) = skills::skill_by_id(world, skill_id, level) else {
        return;
    };
    // `servitor.setTarget(player.getTarget())` then `servitor.useMagic(skill,
    // null, (targetType == SELF) || ctrlPressed, shiftPressed)`.
    let force_use =
        skill.target_type == crate::model::skill::target::TargetType::Self_ || ctrl_pressed;
    summon_use_magic(
        world,
        owner_oid,
        servitor_oid,
        &skill,
        force_use,
        shift_pressed,
    );
}

/// `SummonAI.AVOID_RADIUS`: how far from its owner a sidestepping summon lands.
const AVOID_RADIUS: i32 = 70;

/// `SummonAI.avoidAttack`: a blow from someone other than the owner, on a
/// summon that is not casting and stands within `2 × AVOID_RADIUS` of its
/// owner, sets `_startAvoid`; the avoid task's next 100 ms run
/// ([`summon_avoid_run`]) does the sidestep. Only blows reach it: Java's
/// `onActionEvaded` would too, but nothing at this revision notifies
/// `Action.EVADED`.
pub(crate) fn avoid_attack(world: &mut World, summon_oid: i32, attacker_oid: i32) {
    // "Don't move while casting."
    if world
        .objects
        .has_component::<crate::model::components::combat::Casting>(&summon_oid)
    {
        return;
    }
    let Some(owner_oid) = super::owner_of(world, summon_oid) else {
        return;
    };
    if owner_oid == attacker_oid {
        return;
    }
    let (Some(owner), Some(me)) = (
        world.objects.get_component::<Position>(&owner_oid).copied(),
        maybe_position(world, summon_oid),
    ) else {
        return;
    };
    // `owner.isInsideRadius3D(_actor, 2 * AVOID_RADIUS)`.
    let (dx, dy, dz) = (
        f64::from(owner.x - me.x),
        f64::from(owner.y - me.y),
        f64::from(owner.z - me.z),
    );
    if dx * dx + dy * dy + dz * dz > f64::from(2 * AVOID_RADIUS).powi(2) {
        return;
    }
    world.objects.add_components(
        &summon_oid,
        crate::model::components::summons::SummonAvoidPending,
    );
    world.scheduler.schedule(
        world.tick + 1,
        crate::scheduler::ScheduledTask::SummonAvoid { summon_oid },
    );
}

/// The avoid task's `run`: a pending `_startAvoid` is consumed, and a summon
/// that is not moving, dead or unable to move steps to a point
/// `AVOID_RADIUS` from the owner on its own side, turned by up to 90° either
/// way (`toRadians(Rnd.get(-90, 90)) + atan2(owner − me)`), if geodata lets
/// it walk there.
///
/// The task only runs in the `ACTIVE`/`FOLLOW` intentions — following and
/// doing nothing else here; Hold (`IDLE`), an attack, an ordered cast or a
/// fetch stop it, and the flag waits for it to start again (the 1 s follow
/// tick schedules a run while the flag is up).
pub(crate) fn summon_avoid_run(world: &mut World, summon_oid: i32) {
    if !world
        .objects
        .has_component::<crate::model::components::summons::SummonAvoidPending>(&summon_oid)
    {
        return;
    }
    let following = world
        .objects
        .get_component::<ServitorOf>(&summon_oid)
        .is_some_and(|l| l.following);
    if !following
        || is_attacking(world, summon_oid)
        || world.objects.has_component::<SummonCastOrder>(&summon_oid)
        || world
            .objects
            .has_component::<crate::model::components::summons::SummonPickup>(&summon_oid)
    {
        return;
    }
    world
        .objects
        .remove_component::<crate::model::components::summons::SummonAvoidPending>(&summon_oid);
    // `!isMoving() && !isDead() && !isMovementDisabled() && getMoveSpeed() > 0`.
    if world
        .objects
        .has_component::<crate::model::components::space::Movement>(&summon_oid)
        || helpers::is_dead(world, summon_oid)
        || crate::game_loop::skills::abnormal::is_movement_disabled(world, summon_oid)
        || world
            .objects
            .get_component::<crate::model::components::stats::Speeds>(&summon_oid)
            .is_none_or(|s| s.move_speed() <= 0.0)
    {
        return;
    }
    let Some(owner_oid) = super::owner_of(world, summon_oid) else {
        return;
    };
    let (Some(owner), Some(me)) = (
        world.objects.get_component::<Position>(&owner_oid).copied(),
        maybe_position(world, summon_oid),
    ) else {
        return;
    };
    let (dx, dy) = (f64::from(owner.x - me.x), f64::from(owner.y - me.y));
    let turn = f64::from(world.roll(181) - 90).to_radians();
    let angle = turn + dy.atan2(dx);
    let tx = owner.x + (f64::from(AVOID_RADIUS) * angle.cos()) as i32;
    let ty = owner.y + (f64::from(AVOID_RADIUS) * angle.sin()) as i32;
    if world
        .geo_of(summon_oid)
        .can_move_to_target(me.x, me.y, me.z, tx, ty, me.z)
    {
        crate::game_loop::npc::ai::move_npc_to(world, summon_oid, tx, ty, me.z);
    }
}

/// Java `SummonAI.defendAttack(attacker)`: a defending servitor goes for
/// whoever struck it or its owner.
///
/// Not while it is mid-swing or casting ("Cannot defend while attacking or
/// casting"). More than 3000 from its owner it falls back to following them
/// instead; otherwise it attacks, unless the attacker is its own owner, it is
/// on the move, or `Summon.canAttack(attacker, false)` refuses — the same
/// check, with the same messages to the owner, as an ordered attack.
fn defend_attack(world: &mut World, summon_oid: i32, attacker_oid: i32) {
    let swinging = world
        .objects
        .get_component::<crate::model::components::combat::AttackState>(&summon_oid)
        .is_some_and(|st| st.attack_end_tick > world.tick);
    if swinging
        || world
            .objects
            .has_component::<crate::model::components::combat::Casting>(&summon_oid)
    {
        return;
    }
    let Some(owner_oid) = super::owner_of(world, summon_oid) else {
        return;
    };
    let Some(distance) =
        crate::game_loop::space::distance::distance_3d(world, summon_oid, owner_oid)
    else {
        return;
    };
    if distance > 3000.0 {
        set_follow_intention(world, summon_oid);
    } else if owner_oid != attacker_oid
        && !world
            .objects
            .has_component::<crate::model::components::space::Movement>(&summon_oid)
        && can_attack(world, summon_oid, owner_oid, attacker_oid, false)
    {
        summon_attack(world, summon_oid, attacker_oid);
    }
}

/// Java `PlayerAI.onActionAttacked`: "Summons in defending mode defend its
/// master when attacked." Every servitor of the owner (`getServitors()`, so
/// not the pet) in the `ServitorMode` defending stance runs
/// [`defend_attack`].
pub(crate) fn defend_owner(world: &mut World, owner_oid: i32, attacker_oid: i32) {
    for summon_oid in servitors_of(world, owner_oid) {
        let defending = world
            .objects
            .get_component::<ServitorOf>(&summon_oid)
            .is_some_and(|l| l.defending);
        if defending {
            defend_attack(world, summon_oid, attacker_oid);
        }
    }
}

/// Java `SummonAI.allServitorsDefend`, run when a defending summon is struck:
/// when its owner has servitors, every defending one of them defends (the
/// struck summon among them if it is one — a struck pet does not, which is
/// Java's own reading); with none, the struck summon defends alone.
pub(crate) fn all_servitors_defend(world: &mut World, summon_oid: i32, attacker_oid: i32) {
    match super::owner_of(world, summon_oid) {
        Some(owner_oid) if !servitors_of(world, owner_oid).is_empty() => {
            defend_owner(world, owner_oid, attacker_oid);
        }
        _ => defend_attack(world, summon_oid, attacker_oid),
    }
}

/// Whether the summon follows its owner (`Summon.getFollowStatus()`): off
/// while it is on Hold.
pub(crate) fn summon_follows(world: &World, summon_oid: i32) -> bool {
    world
        .objects
        .get_component::<ServitorOf>(&summon_oid)
        .is_some_and(|l| l.following)
}

/// A script's `summon.getAI().setIntention(Intention.CAST, skill, target)`
/// (the baby pets' heals and buffs): in reach the summon casts at once
/// (`doCast`, no `<conditions>`); out of reach it keeps the order and walks up
/// first ([`summon_cast_think`]). The caller has run
/// `SkillCaster.checkUseConditions`. Returns whether the cast started or the
/// order was taken.
pub(crate) fn summon_cast_intention(
    world: &mut World,
    summon_oid: i32,
    target_oid: i32,
    skill: &crate::model::skill::Skill,
) -> bool {
    if in_cast_range(world, summon_oid, target_oid, skill) {
        world
            .objects
            .remove_component::<SummonCastOrder>(&summon_oid);
        crate::game_loop::npc::ai::stop_npc(world, summon_oid);
        return crate::game_loop::npc::cast::cast_checked(world, summon_oid, target_oid, skill);
    }
    world.objects.add_components(
        &summon_oid,
        SummonCastOrder {
            skill_id: skill.id,
            skill_level: skill.level,
            target_object_id: target_oid,
        },
    );
    walk_to(world, summon_oid, target_oid);
    true
}
