//! The player AI's target (`AbstractAI.getTarget`/`setTarget`), the IDLE
//! intention, and forgetting objects that leave sight or the world (with the
//! last spot a holder keeps of a gone target).

use super::chase::stop_follow;
use crate::game_loop::combat::combatant;
use crate::game_loop::combat::{Combatant, stationary_pawn};
use crate::game_loop::space::position;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use data::model::PlayerIntent;
use data::model::components;

/// A player's `setIntention(IDLE)`, and so also its `setIntention(ACTIVE)`:
/// `PlayerAI.onIntentionActive` is `setIntention(IDLE)`, so a player never
/// takes `CreatureAI.onIntentionActive`'s already-ACTIVE early return and
/// its region check. `setIntention` runs `stopFollow()`, then
/// `CreatureAI.onIntentionIdle`: `changeIntention(IDLE)` drops the
/// intention (`PlayerAI.changeIntention` also forgets `_nextIntention`, the
/// move held back mid-swing or mid-cast), `setCastTarget(null)` (the port
/// keeps a cast's target in its `Intent`, and a gone one's last spot in
/// `CastTargetLastSeen`), `clientStopMoving(null)` and
/// `clientStopAutoAttack()`, which for a player only keeps the attack stance
/// running, as the port's stance timer does. The AI target (`AiTarget`) is
/// not touched: IDLE runs no `setTarget`.
pub(crate) fn set_player_idle_intention(world: &mut World, object_id: i32) {
    use components::combat::QueuedAction;
    stop_follow(world, object_id);
    world
        .objects
        .remove_component::<components::combat::Intent>(&object_id);
    world
        .objects
        .remove_component::<components::combat::MoveToIntent>(&object_id);
    world
        .objects
        .remove_component::<components::combat::AttackDormant>(&object_id);
    world
        .objects
        .remove_component::<components::combat::CastTargetLastSeen>(&object_id);
    if matches!(
        world.objects.get_component::<QueuedAction>(&object_id),
        Some(QueuedAction::Move { .. })
    ) {
        world.objects.remove_component::<QueuedAction>(&object_id);
    }
    position::stop_movement(world, object_id);
}

/// `checkTargetLost`'s geodata leg for a player's walk-to-cast: moving, it
/// asks `canMoveToTarget` from where it stands to the target; standing,
/// `canSeeTarget`.
pub(crate) fn cast_target_reachable(world: &World, object_id: i32, target_object_id: i32) -> bool {
    let (Some(from), Some(to)) = (
        maybe_position(world, object_id),
        maybe_position(world, target_object_id),
    ) else {
        return true;
    };
    if position::is_moving(world, object_id) {
        world
            .geo_of(object_id)
            .can_move_to_target(from.x, from.y, from.z, to.x, to.y, to.z)
    } else {
        position::can_see_object(world, object_id, &from, target_object_id, &to)
    }
}

/// The object a player's AI holds as its target (`AbstractAI.getTarget()`).
/// While an attack, interact, follow or pick-up intention stands it is that
/// intention's target (each sets it); otherwise it is the stored `_target`
/// ([`components::combat::AiTarget`]), which outlives the intention that set
/// it: IDLE and CAST leave it alone, and a walk-to-cast makes the cast target
/// the AI target once it follows it (`startFollow` → `setTarget`) or walks to
/// it (`moveToPawn`'s `_target = pawn`).
pub(crate) fn ai_target(world: &World, object_id: i32) -> Option<i32> {
    match world
        .objects
        .get_component::<components::combat::Intent>(&object_id)
        .map(|i| i.0)
    {
        Some(
            PlayerIntent::Attack { target_object_id }
            | PlayerIntent::Interact { target_object_id }
            | PlayerIntent::Follow { target_object_id },
        ) => Some(target_object_id),
        Some(PlayerIntent::PickUp { item_object_id }) => Some(item_object_id),
        Some(PlayerIntent::Cast { .. }) | None => world
            .objects
            .get_component::<components::combat::AiTarget>(&object_id)
            .map(|t| t.0),
    }
}

/// `AbstractAI.setTarget(target)` for a player's AI.
pub(crate) fn set_ai_target(world: &mut World, object_id: i32, target_object_id: i32) {
    world
        .objects
        .add_components(&object_id, components::combat::AiTarget(target_object_id));
}

/// A player's AI with nothing left to do, dead or playing dead: the intention,
/// the move held back, the target and the cast target are gone. Unlike
/// [`set_player_idle_intention`] it stops nothing itself.
pub(crate) fn clear_player_ai(world: &mut World, object_id: i32) {
    use components::combat::{AiTarget, CastTargetLastSeen, Intent, MoveToIntent};
    type Ai = (Intent, MoveToIntent, AiTarget, CastTargetLastSeen);
    world.objects.remove_components::<Ai>(&object_id);
}

/// What the player had lined up for after the current action: the next skill or
/// attack, and the item to equip.
pub(crate) fn forget_queued_actions(world: &mut World, object_id: i32) {
    use components::combat::{PendingEquip, QueuedAction};
    world
        .objects
        .remove_components::<(QueuedAction, PendingEquip)>(&object_id);
}

/// `changeIntention(intent)` with its target, for a click or a finished cast:
/// any follow stops, and the move held back for later is forgotten. The caller
/// thinks the new intention.
pub(super) fn set_player_intention(world: &mut World, object_id: i32, intent: PlayerIntent) {
    stop_follow(world, object_id);
    world
        .objects
        .remove_component::<components::combat::MoveToIntent>(&object_id);
    world
        .objects
        .add_components(&object_id, components::combat::Intent(intent));
    set_ai_target(world, object_id, target_of(intent));
}

/// The object an intention walks to or acts on.
fn target_of(intent: PlayerIntent) -> i32 {
    match intent {
        PlayerIntent::Attack { target_object_id }
        | PlayerIntent::Interact { target_object_id }
        | PlayerIntent::Follow { target_object_id }
        | PlayerIntent::Cast {
            target_object_id, ..
        } => target_object_id,
        PlayerIntent::PickUp { item_object_id } => item_object_id,
    }
}

/// `CreatureAI.onActionForgetObject` at a player's AI, for `object_id`
/// leaving its sight (`World.removeVisibleObject` / `switchRegion`): when the
/// AI's target is the object, `setTarget(null)`, a running follow stops
/// (`clientStopMoving` + `stopFollow`), and, the intention not being `MOVE_TO`,
/// `setIntention(ACTIVE)` — IDLE. The AI target may be one an ended intention
/// left behind (an attack's, under a CAST that waits rooted or a cast in
/// flight), so this can end a CAST, drop the action a good-skill cast saved
/// and clear a held-back move. `MOVE_TO` is the ordered walk
/// ([`position::move_to::is_move_to_intention`]); a move no intention ordered goes
/// IDLE like any other. The handler opens with its `abortCast` of a cast aimed at the
/// object. Call it before the caller's own `setTarget(null)`, as Java's
/// notify comes first.
///
/// A CAST intention aimed at the object whose walk does not follow it (the
/// caster rooted, or in a non-combat form) keeps it: Java's `_castTarget`
/// holds the object and its last coordinates, kept here as
/// [`components::combat::CastTargetLastSeen`] for [`player_cast_think`](super::player_cast_think).
pub(crate) fn player_forget_object(world: &mut World, player_oid: i32, object_id: i32) {
    crate::game_loop::skills::cast::abort_cast_aimed_at(world, player_oid, object_id);
    let ai_aim = ai_target(world, player_oid);
    if ai_aim != Some(object_id)
        && matches!(
            world
                .objects
                .get_component::<components::combat::Intent>(&player_oid),
            Some(components::combat::Intent(PlayerIntent::Cast { target_object_id, .. }))
                if *target_object_id == object_id
        )
        && let Some(target) = combatant(world, object_id)
    {
        keep_last_seen(world, player_oid, object_id, &target);
    }
    if ai_aim != Some(object_id) {
        return;
    }
    world
        .objects
        .remove_component::<components::combat::AiTarget>(&player_oid);
    if position::move_to::is_move_to_intention(world, player_oid) {
        stop_follow(world, player_oid);
    } else {
        set_player_idle_intention(world, player_oid);
    }
}

/// Write `target`'s spot as `holder`'s
/// [`components::combat::CastTargetLastSeen`] for `object_id`: Java's AI
/// keeps the object itself, frozen where it left the world; the port keeps
/// its coordinates and collision radius, which is all `maybeMoveToPawn`, the
/// follow task and `launchSkill`'s range check read of it.
fn keep_last_seen(world: &mut World, holder: i32, object_id: i32, target: &Combatant) {
    world.objects.add_components(
        &holder,
        components::combat::CastTargetLastSeen {
            target_object_id: object_id,
            x: target.x,
            y: target.y,
            z: target.z,
            collision_radius: target.collision_radius,
        },
    );
}

/// Whether `holder`'s intention (attack, interact, follow, pick-up, cast) or
/// its running cast aims at `object_id`: the AI references that walk to or
/// act on the object, and so read its last spot once it has left the world.
fn intends_object(world: &World, holder: i32, object_id: i32) -> bool {
    let intended = world
        .objects
        .get_component::<components::combat::Intent>(&holder)
        .is_some_and(|i| target_of(i.0) == object_id);
    intended
        || world
            .objects
            .get_component::<components::combat::Casting>(&holder)
            .is_some_and(|c| c.0.target_object_id == object_id)
}

/// An ATTACK intention aimed at a dead `object_id`: Java's next `thinkAttack`
/// drops it (`checkTargetLostOrDead`: `setIntention(ACTIVE)`,
/// `setTarget(null)`), which is where the forget ends too, so such a holder
/// forgets at once wherever it stands.
fn attacks_dead(world: &World, holder: i32, object_id: i32, target: &Combatant) -> bool {
    target.dead
        && matches!(
            world.objects.get_component::<components::combat::Intent>(&holder),
            Some(components::combat::Intent(PlayerIntent::Attack { target_object_id }))
                if *target_object_id == object_id
        )
}

/// A player leaving the world (`decayMe`) while intentions or running casts
/// aim at it: Java's `removeVisibleObject` notifies only the creatures in the
/// surrounding regions, so a holder out of view keeps the object in its AI,
/// standing where it logged out: the walk goes on there (the follow, with its
/// 3000 give-up), and the arrival refuses it (`doAutoAttack`'s
/// `isInSurroundingRegion`, `doCast`; the interact refusal is a J fix, see
/// [`player_interact_think`](super::interact::player_interact_think)), or a FOLLOW stands there. Every such holder
/// gets that last spot as its [`components::combat::CastTargetLastSeen`];
/// the ones in view then run their forget, which ends the intention or
/// re-writes the spot. An attack on a dead leaver is dropped by the next
/// think (`checkTargetLostOrDead`), which needs no spot.
pub(crate) fn keep_leaving_target_spot(world: &mut World, object_id: i32) {
    let Some(target) = combatant(world, object_id) else {
        return;
    };
    let mut holders = object_holders(world, object_id);
    holders.retain(|&holder| {
        intends_object(world, holder, object_id) && !attacks_dead(world, holder, object_id, &target)
    });
    for holder in holders {
        keep_last_seen(world, holder, object_id, &target);
    }
}

/// The players other than `object_id` whose intention, AI target or running
/// cast is `object_id`.
fn object_holders(world: &mut World, object_id: i32) -> Vec<i32> {
    let mut holders: Vec<i32> = Vec::new();
    world
        .objects
        .for_each_mut::<(&data::model::Player, &components::combat::Intent)>(|(p, i)| {
            if target_of(i.0) == object_id {
                holders.push(p.object_id);
            }
        });
    world
        .objects
        .for_each_mut::<(&data::model::Player, &components::combat::AiTarget)>(|(p, t)| {
            if t.0 == object_id && !holders.contains(&p.object_id) {
                holders.push(p.object_id);
            }
        });
    world
        .objects
        .for_each_mut::<(&data::model::Player, &components::combat::Casting)>(|(p, c)| {
            if c.0.target_object_id == object_id && !holders.contains(&p.object_id) {
                holders.push(p.object_id);
            }
        });
    holders.retain(|&h| h != object_id);
    holders
}

/// `World.removeVisibleObject(object, oldRegion)` at the players' AIs, for an
/// object leaving the world (an NPC's despawn or decay, a ground item taken
/// or decayed, an NPC teleport's `decayMe`) from `view_region`:
/// [`player_forget_object`] for every player whose AI holds `object_id`,
/// whose running cast aims at it, or whose intention does, **in view** —
/// standing in a region around `view_region` (any instance: the region sets
/// are shared).
///
/// A holder out of view is not notified, so its AI keeps the object, frozen
/// at its last spot: the holder gets the spot as its
/// [`components::combat::CastTargetLastSeen`], its walk goes on there (the
/// follow, with its 3000 give-up), and the arrival refuses the gone object
/// (`doAutoAttack`'s `isInSurroundingRegion`, `doCast`, `doPickupItem`'s
/// `isSpawned`; the interact refusal is a J fix, see
/// [`player_interact_think`](super::interact::player_interact_think)), a FOLLOW stands there, and a running cast
/// goes on to its launch, which refuses it ([`gone_target_spot`]). An AI
/// target an ended intention left behind stays as it is. The exception is an
/// ATTACK on a dead NPC, which Java's next think drops: it forgets now. An
/// NPC teleport keeps the live object for such a holder (Java's AI holds the
/// same object), and the spot is not read while the object has a position.
pub(crate) fn players_forget_object(
    world: &mut World,
    object_id: i32,
    view_region: data::model::region::RegionKey,
) {
    // A ground item is a plain `WorldObject`: only its position is kept.
    let spot = combatant(world, object_id)
        .or_else(|| maybe_position(world, object_id).map(|p| stationary_pawn(&p)));
    for holder in object_holders(world, object_id) {
        let out_of_view = position::region_cell_of(world, holder)
            .is_some_and(|r| !data::model::region::regions_adjacent(view_region, r));
        let attacks_dead = spot
            .as_ref()
            .is_some_and(|t| attacks_dead(world, holder, object_id, t));
        if out_of_view && !attacks_dead {
            if let Some(target) = spot.as_ref()
                && intends_object(world, holder, object_id)
            {
                keep_last_seen(world, holder, object_id, target);
            }
            continue;
        }
        player_forget_object(world, holder, object_id);
    }
}

/// A target `target_object_id` that has left the world, as `holder`'s AI
/// still reads it: standing at its last spot, with its collision radius
/// ([`components::combat::CastTargetLastSeen`]). `None` while the object has
/// a position (it is read live then) or when no spot was kept for it.
pub(crate) fn gone_target_spot(
    world: &World,
    holder: i32,
    target_object_id: i32,
) -> Option<Combatant> {
    if maybe_position(world, target_object_id).is_some() {
        return None;
    }
    let seen = world
        .objects
        .get_component::<components::combat::CastTargetLastSeen>(&holder)
        .copied()
        .filter(|s| s.target_object_id == target_object_id)?;
    Some(Combatant {
        collision_radius: seen.collision_radius,
        ..stationary_pawn(&components::space::Position {
            x: seen.x,
            y: seen.y,
            z: seen.z,
            heading: 0,
        })
    })
}

/// Java's `!isSpawned()` for an AI's target: the object has no position
/// any more (despawned, logged out), or it is an NPC kept outside the world
/// (`withdraw_npc`: no `RegionCell`, a decayed minion waiting to respawn).
pub(super) fn left_world(world: &World, object_id: i32) -> bool {
    maybe_position(world, object_id).is_none()
        || (world
            .objects
            .has_component::<data::model::npc::Npc>(&object_id)
            && position::region_cell_of(world, object_id).is_none())
}

/// Java `isAttackingNow()`: a swing in flight.
pub(crate) fn is_mid_swing(world: &World, object_id: i32) -> bool {
    use components::combat::AttackState;
    world.comp_is::<AttackState>(object_id, |a| a.attack_end_tick > world.tick)
}

/// Whether the player's AI is in `AI_INTENTION_ATTACK`.
pub(crate) fn intends_attack(world: &World, object_id: i32) -> bool {
    use components::combat::Intent;
    world.comp_is::<Intent>(object_id, |i| matches!(i.0, PlayerIntent::Attack { .. }))
}

/// Ends an attack intention; any other stays.
pub(crate) fn drop_attack_intent(world: &mut World, object_id: i32) {
    if intends_attack(world, object_id) {
        world
            .objects
            .remove_component::<components::combat::Intent>(&object_id);
    }
}

/// `setQueuedSkill(null, …)`: a queued attack stays.
pub(crate) fn forget_queued_skill(world: &mut World, object_id: i32) {
    use components::combat::QueuedAction;
    let is_skill = |q: &QueuedAction| matches!(q, QueuedAction::Skill { .. });
    if world.comp_is(object_id, is_skill) {
        world.objects.remove_component::<QueuedAction>(&object_id);
    }
}
