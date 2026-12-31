use super::chase::stop_follow;
use crate::game_loop::combat::combatant;
use crate::game_loop::combat::{Combatant, stationary_pawn};
use crate::game_loop::space::position;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use data::model::PlayerIntent;
use data::model::components;

/// A player going IDLE or ACTIVE: drops the intention, the held-back move and
/// the cast target and stops the walk; `AiTarget` is not touched.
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

pub(crate) fn cast_target_reachable(world: &World, object_id: i32, target_object_id: i32) -> bool {
    let Some((from, to)) = position::positions_of(world, object_id, target_object_id) else {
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

/// The intention's target, else the stored [`components::combat::AiTarget`],
/// which outlives the intention that set it: IDLE and CAST leave it alone.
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

pub(crate) fn set_ai_target(world: &mut World, object_id: i32, target_object_id: i32) {
    world
        .objects
        .add_components(&object_id, components::combat::AiTarget(target_object_id));
}

/// Unlike [`set_player_idle_intention`] it stops nothing itself.
pub(crate) fn clear_player_ai(world: &mut World, object_id: i32) {
    use components::combat::{AiTarget, CastTargetLastSeen, Intent, MoveToIntent};
    type Ai = (Intent, MoveToIntent, AiTarget, CastTargetLastSeen);
    world.objects.remove_components::<Ai>(&object_id);
}

pub(crate) fn forget_queued_actions(world: &mut World, object_id: i32) {
    use components::combat::{PendingEquip, QueuedAction};
    world
        .objects
        .remove_components::<(QueuedAction, PendingEquip)>(&object_id);
}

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

/// Call before the caller clears the target. It can end a cast aimed at the
/// object; a cast whose walk does not follow it keeps the object's last spot
/// instead.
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

fn attacks_dead(world: &World, holder: i32, object_id: i32, target: &Combatant) -> bool {
    target.dead
        && matches!(
            world.objects.get_component::<components::combat::Intent>(&holder),
            Some(components::combat::Intent(PlayerIntent::Attack { target_object_id }))
                if *target_object_id == object_id
        )
}

/// Holders out of view keep the object at its last spot; holders in view then
/// forget it.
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

/// Players in view forget the object. Players out of view keep it at its last
/// spot and are refused on arrival, except an attack on a dead NPC, which is
/// forgotten now.
pub(crate) fn players_forget_object(
    world: &mut World,
    object_id: i32,
    view_region: data::model::region::RegionKey,
) {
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

/// `None` while the object still has a position, or when no spot was kept.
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

/// True when the object has no position, or is an NPC withdrawn from the world.
pub(super) fn left_world(world: &World, object_id: i32) -> bool {
    maybe_position(world, object_id).is_none()
        || (world
            .objects
            .has_component::<data::model::npc::Npc>(&object_id)
            && position::region_cell_of(world, object_id).is_none())
}

pub(crate) fn is_mid_swing(world: &World, object_id: i32) -> bool {
    use components::combat::AttackState;
    world.comp_is::<AttackState>(object_id, |a| a.attack_end_tick > world.tick)
}

pub(crate) fn intends_attack(world: &World, object_id: i32) -> bool {
    use components::combat::Intent;
    world.comp_is::<Intent>(object_id, |i| matches!(i.0, PlayerIntent::Attack { .. }))
}

pub(crate) fn drop_attack_intent(world: &mut World, object_id: i32) {
    if intends_attack(world, object_id) {
        world
            .objects
            .remove_component::<components::combat::Intent>(&object_id);
    }
}

pub(crate) fn forget_queued_skill(world: &mut World, object_id: i32) {
    use components::combat::QueuedAction;
    let is_skill = |q: &QueuedAction| matches!(q, QueuedAction::Skill { .. });
    if world.comp_is(object_id, is_skill) {
        world.objects.remove_component::<QueuedAction>(&object_id);
    }
}
