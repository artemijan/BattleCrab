use super::ai_target::{
    gone_target_spot, left_world, set_player_idle_intention, set_player_intention,
};
use super::chase::{follow_step, maybe_move_to_pawn};
use crate::game_loop::combat::combatant;
use crate::game_loop::combat::stationary_pawn;
use crate::game_loop::combat::target;
use crate::game_loop::combat::target_is_dead;
use crate::game_loop::helpers;
use crate::game_loop::skills::abnormal::skills_disabled_or_casting;
use crate::game_loop::space::position;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use data::model::PlayerIntent;
use data::model::components;
use data::model::ticks::ms_to_ticks;
use network::server_packets;
use network::server_packets::sm_ids;

fn client_action_failed(world: &World, object_id: i32) {
    if let Some(client_id) = helpers::client_for_player(world, object_id) {
        helpers::send_action_failed(world, client_id);
    }
}

pub(crate) fn start_interact_intent(world: &mut World, object_id: i32, target_object_id: i32) {
    // A seated player does not walk over, so clicking an NPC while seated does
    // nothing.
    if crate::game_loop::character::sit_stand::is_resting(world, object_id) {
        return;
    }
    if skills_disabled_or_casting(world, object_id) {
        client_action_failed(world, object_id);
        return;
    }
    set_player_intention(
        world,
        object_id,
        PlayerIntent::Interact { target_object_id },
    );
    player_interact_think(world, object_id);
}

pub(crate) const NORMAL_FOLLOW_PERIOD_MS: u64 = 1000;

pub(crate) fn normal_follow_task_due(tick: u64) -> bool {
    tick.is_multiple_of(ms_to_ticks(NORMAL_FOLLOW_PERIOD_MS))
}

pub(crate) fn start_follow_intent(world: &mut World, object_id: i32, target_object_id: i32) {
    let refused = crate::game_loop::character::sit_stand::is_resting(world, object_id)
        || skills_disabled_or_casting(world, object_id)
        || crate::game_loop::skills::abnormal::is_movement_disabled(world, object_id)
        || world
            .objects
            .get_component::<components::stats::Speeds>(&object_id)
            .is_none_or(|s| s.move_speed() <= 0.0)
        || target_is_dead(world, object_id)
        || object_id == target_object_id;
    if refused {
        client_action_failed(world, object_id);
        return;
    }
    set_player_intention(world, object_id, PlayerIntent::Follow { target_object_id });
    player_follow_pass(world, object_id, target_object_id);
}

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

/// A fresh random range of 50-100, centre to centre in 3D; a target gone or
/// more than 3000 away sets IDLE.
fn player_follow_pass(world: &mut World, object_id: i32, target_object_id: i32) {
    let (Some(_), Some(target)) = (
        combatant(world, object_id),
        combatant(world, target_object_id)
            .or_else(|| gone_target_spot(world, object_id, target_object_id)),
    ) else {
        set_player_idle_intention(world, object_id);
        return;
    };
    let range = world.draw_range(50, 100);
    follow_step(world, object_id, target_object_id, &target, range);
}

pub(super) fn player_interact_think(world: &mut World, object_id: i32) {
    const INTERACT_APPROACH_RANGE: i32 = 36;

    let Some(components::combat::Intent(PlayerIntent::Interact { target_object_id })) = world
        .objects
        .get_component::<components::combat::Intent>(&object_id)
        .copied()
    else {
        return;
    };
    // A stunned or casting player keeps the intention and acts once free.
    if helpers::is_dead(world, object_id) || skills_disabled_or_casting(world, object_id) {
        return;
    }
    let Some(target) = combatant(world, target_object_id)
        .or_else(|| gone_target_spot(world, object_id, target_object_id))
    else {
        set_player_idle_intention(world, object_id);
        return;
    };
    if maybe_move_to_pawn(
        world,
        object_id,
        target_object_id,
        &target,
        INTERACT_APPROACH_RANGE,
    ) {
        return;
    }
    // A target that left the world is not interacted with.
    if left_world(world, target_object_id) {
        client_action_failed(world, object_id);
        set_player_idle_intention(world, object_id);
        return;
    }
    let Some(client_id) = end_walk_on_arrival(world, object_id) else {
        return;
    };
    if world
        .objects
        .has_component::<data::model::static_object::StaticObj>(&target_object_id)
    {
        target::doors::read_static_object(world, client_id, target_object_id);
        return;
    }
    if world
        .objects
        .has_component::<data::model::door::Door>(&target_object_id)
    {
        target::doors::door_click_interact(world, client_id, object_id, target_object_id);
        return;
    }
    target::npc_chat::interact_with_npc(world, client_id, object_id, target_object_id);
}

fn end_walk_on_arrival(world: &mut World, object_id: i32) -> Option<u32> {
    world
        .objects
        .remove_component::<components::combat::Intent>(&object_id);
    position::stop_movement(world, object_id);
    helpers::client_for_player(world, object_id)
}

const PICKUP_APPROACH_RANGE: i32 = 36;

/// The click only sets the intention and walks; the item is lifted on arrival.
pub(crate) fn start_pickup_intent(world: &mut World, object_id: i32, item_object_id: i32) {
    if crate::game_loop::character::sit_stand::is_resting(world, object_id)
        || skills_disabled_or_casting(world, object_id)
    {
        client_action_failed(world, object_id);
        return;
    }
    set_player_intention(world, object_id, PlayerIntent::PickUp { item_object_id });
    player_pickup_think(world, object_id);
}

pub(super) fn player_pickup_think(world: &mut World, object_id: i32) {
    let Some(components::combat::Intent(PlayerIntent::PickUp { item_object_id })) = world
        .objects
        .get_component::<components::combat::Intent>(&object_id)
        .copied()
    else {
        return;
    };
    // A cast or disable does not drop the intention; the walk resumes
    // afterwards.
    if helpers::is_dead(world, object_id) || skills_disabled_or_casting(world, object_id) {
        return;
    }
    let gone = gone_target_spot(world, object_id, item_object_id);
    let item_gone = gone.is_some();
    let item = if let (Some(item_pos), true) = (
        maybe_position(world, item_object_id),
        world
            .objects
            .has_component::<components::commerce::GroundItem>(&item_object_id),
    ) {
        stationary_pawn(&item_pos)
    } else {
        let Some(spot) = gone else {
            set_player_idle_intention(world, object_id);
            return;
        };
        spot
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
    let Some(client_id) = end_walk_on_arrival(world, object_id) else {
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
