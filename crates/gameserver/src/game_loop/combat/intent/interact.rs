//! The interact, follow and pick-up intentions: walking up to an NPC, a player
//! or a ground item, and what happens on arrival.

use super::ai_target::{gone_target_spot, left_world, set_ai_target, set_player_idle_intention};
use super::chase::{FOLLOW_ABANDON_DISTANCE, chase_pawn, maybe_move_to_pawn, stop_follow};
use crate::game_loop::combat::combatant;
use crate::game_loop::combat::stationary_pawn;
use crate::game_loop::combat::target;
use crate::game_loop::combat::target_is_dead;
use crate::game_loop::helpers;
use crate::game_loop::space::position;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use data::model::PlayerIntent;
use data::model::components;
use data::model::ticks::ms_to_ticks;
use network::server_packets;
use network::server_packets::sm_ids;

/// Shared entry for "the player wants to talk to this NPC but
/// `Npc.canInteract` failed" (out of `target::INTERACTION_DISTANCE`): Java's
/// `NpcAction` sets `AI_INTENTION_INTERACT`, which `CreatureAI.onIntentionInteract`
/// turns into an immediate `moveToPawn` — mirrored here by setting the intent
/// and thinking it once synchronously, same as `start_attack_intent`.
pub(crate) fn start_interact_intent(world: &mut World, object_id: i32, target_object_id: i32) {
    // `CreatureAI.onIntentionInteract`'s REST branch — a seated player doesn't
    // walk over. Paired with the sitting leg of `target::attackable::can_interact`
    // (`Npc.canInteract`), this reproduces Java exactly: sitting fails
    // `canInteract`, so the click falls through to `AI_INTENTION_INTERACT`,
    // which REST then refuses. Net effect — clicking an NPC while seated does
    // nothing at all, near or far.
    if crate::game_loop::character::sit_stand::is_resting(world, object_id) {
        return;
    }
    // `if (_actor.isAllSkillsDisabled() || _actor.isCastingNow())` →
    // `clientActionFailed()`: no walk is started, nothing is kept for later.
    if crate::game_loop::skills::abnormal::all_skills_disabled(world, object_id)
        || world
            .objects
            .has_component::<components::combat::Casting>(&object_id)
    {
        if let Some(client_id) = helpers::client_for_player(world, object_id) {
            helpers::send_action_failed(world, client_id);
        }
        return;
    }
    stop_follow(world, object_id);
    world
        .objects
        .remove_component::<components::combat::MoveToIntent>(&object_id);
    world.objects.add_components(
        &object_id,
        components::combat::Intent(PlayerIntent::Interact { target_object_id }),
    );
    set_ai_target(world, object_id, target_object_id);
    player_interact_think(world, object_id);
}

/// `CreatureFollowNormalTask`'s period: one server-wide 1000 ms schedule.
pub(crate) const NORMAL_FOLLOW_PERIOD_MS: u64 = 1000;

/// Whether this tick is one of [`NORMAL_FOLLOW_PERIOD_MS`]'s grid points.
pub(crate) fn normal_follow_task_due(tick: u64) -> bool {
    tick.is_multiple_of(ms_to_ticks(NORMAL_FOLLOW_PERIOD_MS))
}

/// `setIntention(Intention.FOLLOW, target)` for a player —
/// `CreatureAI.onIntentionFollow`: refused with `ActionFailed` while seated,
/// with all skills disabled or casting, unable to move, dead, or aimed at
/// itself; otherwise the intention is set and `startFollow(target)` runs its
/// first pass at once (`addNormalFollow` calls `follow`). The
/// `clientStopAutoAttack` only keeps a player's attack stance running, which
/// the port's stance timer does already.
pub(crate) fn start_follow_intent(world: &mut World, object_id: i32, target_object_id: i32) {
    let refused = crate::game_loop::character::sit_stand::is_resting(world, object_id)
        || crate::game_loop::skills::abnormal::all_skills_disabled(world, object_id)
        || world
            .objects
            .has_component::<components::combat::Casting>(&object_id)
        || crate::game_loop::skills::abnormal::is_movement_disabled(world, object_id)
        || world
            .objects
            .get_component::<components::stats::Speeds>(&object_id)
            .is_none_or(|s| s.move_speed() <= 0.0)
        || target_is_dead(world, object_id)
        || object_id == target_object_id;
    if refused {
        if let Some(client_id) = helpers::client_for_player(world, object_id) {
            helpers::send_action_failed(world, client_id);
        }
        return;
    }
    stop_follow(world, object_id);
    world
        .objects
        .remove_component::<components::combat::MoveToIntent>(&object_id);
    world.objects.add_components(
        &object_id,
        components::combat::Intent(PlayerIntent::Follow { target_object_id }),
    );
    set_ai_target(world, object_id, target_object_id);
    player_follow_pass(world, object_id, target_object_id);
}

/// The FOLLOW intention between passes: `PlayerAI` does not think about
/// FOLLOW, so only the follow task's grid points move the player.
pub(super) fn player_follow_think(world: &mut World, object_id: i32) {
    let Some(components::combat::Intent(PlayerIntent::Follow { target_object_id })) = world
        .objects
        .get_component::<components::combat::Intent>(&object_id)
        .copied()
    else {
        return;
    };
    if normal_follow_task_due(world.tick) {
        player_follow_pass(world, object_id, target_object_id);
    }
}

/// `CreatureFollowTaskManager.follow(player, -1)`: a fresh `Rnd.get(50, 100)`
/// range measured centre to centre in 3D; outside it, `moveToPawn` back to
/// that range; the target gone or more than 3000 away sets IDLE
/// (`setIntention(IDLE)`: the walk stops with the intention). A target that
/// left the world out of view is still the AI's, standing at its last spot
/// ([`gone_target_spot`]): the follow walks there and stands.
fn player_follow_pass(world: &mut World, object_id: i32, target_object_id: i32) {
    let (Some(actor), Some(target)) = (
        combatant(world, object_id),
        combatant(world, target_object_id)
            .or_else(|| gone_target_spot(world, object_id, target_object_id)),
    ) else {
        set_player_idle_intention(world, object_id);
        return;
    };
    let range = world.draw_range(50, 100);
    let (dx, dy, dz) = (
        (target.x - actor.x) as f64,
        (target.y - actor.y) as f64,
        (target.z - actor.z) as f64,
    );
    let distance_3d = (dx * dx + dy * dy + dz * dz).sqrt();
    if distance_3d <= f64::from(range) {
        return;
    }
    if distance_3d > FOLLOW_ABANDON_DISTANCE {
        set_player_idle_intention(world, object_id);
        return;
    }
    chase_pawn(world, object_id, target_object_id, &target, range);
}

/// `PlayerAI.thinkInteract`: chase to `maybeMoveToPawn(target, 36)` range,
/// then hand back to `interact_with_npc` for a fully re-validated interaction
/// — Java's `Player.doInteract` re-dispatches `target.onAction(this)`, which
/// re-runs the same click handler now that `canInteract` (250 units) passes
/// comfortably inside this 36-unit arrival range.
pub(super) fn player_interact_think(world: &mut World, object_id: i32) {
    let Some(components::combat::Intent(PlayerIntent::Interact { target_object_id })) = world
        .objects
        .get_component::<components::combat::Intent>(&object_id)
        .copied()
    else {
        return;
    };
    // `thinkInteract`: `if (isAllSkillsDisabled() || isCastingNow()) return;`
    // — a stunned, sleeping or paralysed player keeps the intention and acts
    // on it once free.
    if helpers::is_dead(world, object_id)
        || crate::game_loop::skills::abnormal::all_skills_disabled(world, object_id)
        || world
            .objects
            .has_component::<components::combat::Casting>(&object_id)
    {
        return;
    }
    // Target gone → Java `checkTargetLost` → `setIntention(ACTIVE)`: IDLE.
    // One that left the world out of view is still the AI's, at its last
    // spot ([`gone_target_spot`]), and is walked to.
    let Some(target) = combatant(world, target_object_id)
        .or_else(|| gone_target_spot(world, object_id, target_object_id))
    else {
        set_player_idle_intention(world, object_id);
        return;
    };
    const INTERACT_APPROACH_RANGE: i32 = 36;
    if maybe_move_to_pawn(
        world,
        object_id,
        target_object_id,
        &target,
        INTERACT_APPROACH_RANGE,
    ) {
        return;
    }
    // Arrived at a target out of the world. Java's `doInteract` runs
    // `target.onAction(player)` on it all the same: `NpcClick` opens the
    // chat window of the despawned NPC (a logged-out player's store list),
    // then `WorldObject.onAction`'s `ActionFailed` and `setIntention(IDLE)`.
    // J, fixed: a gone target is not talked to; the `ActionFailed` and IDLE
    // stay.
    if left_world(world, target_object_id) {
        if let Some(cid) = helpers::client_for_player(world, object_id) {
            helpers::send_action_failed(world, cid);
        }
        set_player_idle_intention(world, object_id);
        return;
    }
    // Arrived: stop the chase leg and re-run the interact click.
    world
        .objects
        .remove_component::<components::combat::Intent>(&object_id);
    position::stop_movement(world, object_id);
    let Some(client_id) = helpers::client_for_player(world, object_id) else {
        return;
    };
    // `Player.doInteract` → `target.onAction(this)` again. Only the
    // chat/interact branch reaches here (attackable targets chase via the
    // attack loop, not this walk-to-interact path), so the dontMove flag is
    // moot.
    if world
        .objects
        .has_component::<data::model::static_object::StaticObj>(&target_object_id)
    {
        target::doors::read_static_object(world, client_id, target_object_id);
        return;
    }
    // `DoorClick`: the clan-hall or fortress owner arrived at the door.
    if world
        .objects
        .has_component::<data::model::door::Door>(&target_object_id)
    {
        target::doors::door_click_interact(world, client_id, object_id, target_object_id);
        return;
    }
    target::npc_chat::interact_with_npc(world, client_id, object_id, target_object_id);
}

/// `maybeMoveToPawn`'s offset for the pick-up/interact think loops — Java
/// `PlayerAI.thinkPickUp` passes 36, on top of which `maybeMoveToPawn` adds the
/// actor's collision radius (a ground item is not a `Creature`, so it
/// contributes none of its own).
const PICKUP_APPROACH_RANGE: i32 = 36;

/// `CreatureAI.onIntentionPickUp` — the ground-item click. Java never picks up
/// on the spot: the click only *sets* `AI_INTENTION_PICK_UP` and fires
/// `moveToPawn(object, 20)`; the lift happens later in `thinkPickUp`, once
/// `maybeMoveToPawn(target, 36)` reports the player has arrived.
pub(crate) fn start_pickup_intent(world: &mut World, object_id: i32, item_object_id: i32) {
    // `if (getIntention() == AI_INTENTION_REST) { clientActionFailed(); return; }`
    // — loot stays on the floor until the player stands up.
    if crate::game_loop::character::sit_stand::is_resting(world, object_id) {
        if let Some(client_id) = helpers::client_for_player(world, object_id) {
            helpers::send_action_failed(world, client_id);
        }
        return;
    }
    // `if (_actor.isAllSkillsDisabled() || _actor.isCastingNow())` — same
    // refusal, same bare ActionFailed.
    if crate::game_loop::skills::abnormal::all_skills_disabled(world, object_id)
        || world
            .objects
            .has_component::<components::combat::Casting>(&object_id)
    {
        if let Some(client_id) = helpers::client_for_player(world, object_id) {
            helpers::send_action_failed(world, client_id);
        }
        return;
    }
    // `changeIntention(AI_INTENTION_PICK_UP, object)` replaces whatever was
    // running, so an attack loop in progress ends here. (Java's preceding
    // `clientStopAutoAttack()` sends nothing for a player — it only tops up the
    // attack-stance task — so there is no packet to port.)
    stop_follow(world, object_id);
    world
        .objects
        .remove_component::<components::combat::MoveToIntent>(&object_id);
    world.objects.add_components(
        &object_id,
        components::combat::Intent(PlayerIntent::PickUp { item_object_id }),
    );
    set_ai_target(world, object_id, item_object_id);
    // Java's `moveToPawn(object, 20)` fires from the intention itself; thinking
    // once synchronously reaches the same place via `thinkPickUp`, and also
    // lifts the item immediately when the player already stands on it.
    player_pickup_think(world, object_id);
}

/// `PlayerAI.thinkPickUp`: chase to `maybeMoveToPawn(target, 36)` range, then
/// `setIntention(AI_INTENTION_IDLE)` + `Player.doPickupItem`.
pub(super) fn player_pickup_think(world: &mut World, object_id: i32) {
    let Some(components::combat::Intent(PlayerIntent::PickUp { item_object_id })) = world
        .objects
        .get_component::<components::combat::Intent>(&object_id)
        .copied()
    else {
        return;
    };
    // `Player.doPickupItem`'s `isAlikeDead()` guard plus thinkPickUp's own
    // `isAllSkillsDisabled() || isCastingNow()` bail (which does *not* drop the
    // intention — the walk resumes once the cast ends).
    if helpers::is_dead(world, object_id)
        || crate::game_loop::skills::abnormal::all_skills_disabled(world, object_id)
        || world
            .objects
            .has_component::<components::combat::Casting>(&object_id)
    {
        return;
    }
    // `checkTargetLost` — someone else got there first, or it decayed, in
    // view of this player: the forget set it IDLE. Out of view the AI still
    // holds the item at its last spot ([`gone_target_spot`]) and walks there.
    let gone = gone_target_spot(world, object_id, item_object_id);
    let item_gone = gone.is_some();
    let item = match (
        maybe_position(world, item_object_id),
        world
            .objects
            .has_component::<components::commerce::GroundItem>(&item_object_id),
    ) {
        // The item is a plain `WorldObject`, so `maybeMoveToPawn` adds only
        // the picker's collision radius to the 36-unit offset — and never
        // follows it, which is why a pick-up gets none of the moving-target
        // slack a creature chase does.
        (Some(item_pos), true) => stationary_pawn(&item_pos),
        _ => {
            let Some(spot) = gone else {
                set_player_idle_intention(world, object_id);
                return;
            };
            spot
        }
    };
    if maybe_move_to_pawn(
        world,
        object_id,
        item_object_id,
        &item,
        PICKUP_APPROACH_RANGE,
    ) {
        return;
    }
    // Arrived: `setIntention(AI_INTENTION_IDLE)` then `doPickupItem`, which
    // itself sends the `StopMove` that ends the walk client-side.
    world
        .objects
        .remove_component::<components::combat::Intent>(&object_id);
    position::stop_movement(world, object_id);
    let Some(client_id) = helpers::client_for_player(world, object_id) else {
        return;
    };
    if item_gone {
        gone_pickup_refused(world, client_id, object_id);
        return;
    }
    crate::game_loop::items::ground_items::pickup_ground_item(
        world,
        client_id,
        object_id,
        item_object_id,
    );
}

/// `Player.doPickupItem` on an item that left the world out of the picker's
/// view: past the trade gate (`YOU_CANNOT_PICK_UP_OR_USE_ITEMS_WHILE_TRADING`
/// and `ActionFailed`), `ActionFailed`, `StopMove` to the picker, then the
/// `!target.isSpawned()` refusal's own `ActionFailed`.
fn gone_pickup_refused(world: &mut World, client_id: u32, object_id: i32) {
    set_player_idle_intention(world, object_id);
    if world
        .objects
        .has_component::<components::commerce::Trade>(&object_id)
    {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::YOU_CANNOT_PICK_UP_OR_USE_ITEMS_WHILE_TRADING,
            &[],
        );
        return;
    }
    helpers::send_action_failed(world, client_id);
    if let Some(pos) = maybe_position(world, object_id) {
        helpers::send_to_client(
            world,
            client_id,
            server_packets::stop_move(object_id, pos.x, pos.y, pos.z, pos.heading),
        );
    }
    helpers::send_action_failed(world, client_id);
}
