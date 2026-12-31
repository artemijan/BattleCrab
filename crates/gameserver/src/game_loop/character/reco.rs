use crate::game_loop::helpers::player_and_fields;
use crate::game_loop::helpers::player_name_or_empty;
use crate::game_loop::helpers::send_to_player;

use crate::game_loop::helpers::send_sm_to_player as send_sm;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::Player;
use network::server_packets::{self, SmParam, sm_ids};

pub(crate) const RECO_GIVE_INITIAL_DELAY: u64 = 72_000;
const RECO_GIVE_PERIOD: u64 = 36_000;

pub(crate) fn clamp_reco(value: i32) -> i32 {
    value.clamp(0, 255)
}

fn update_user_info(world: &World, object_id: i32) {
    super::player_info::send_user_info(world, object_id);
}

pub(crate) fn send_ex_vote(world: &World, object_id: i32) {
    let Some(p) = world.objects.get_component::<Player>(&object_id) else {
        return;
    };
    let (rec_left, rec_have) = (p.rec_left, p.rec_have);
    send_to_player(
        world,
        object_id,
        server_packets::ex_vote_system_info(rec_left, rec_have),
    );
}

/// Tells the player when there are none left, and returns `None`.
fn recommendations_left(world: &World, player: i32) -> Option<i32> {
    let left = world.comp_or(player, 0, |p: &Player| p.rec_left);
    if left <= 0 {
        send_sm(
            world,
            player,
            sm_ids::YOU_ARE_OUT_OF_RECOMMENDATIONS_TRY_AGAIN_LATER,
            &[],
        );
        return None;
    }
    Some(left)
}

pub(crate) fn handle_request_vote_new(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, target_id)) = player_and_fields::<i32>(world, client_id, body) else {
        return;
    };

    let target = crate::game_loop::combat::target::current(world, player);
    let Some(target) = target else {
        send_sm(world, player, sm_ids::SELECT_TARGET, &[]);
        return;
    };
    // Recommending a talkable fake player spends a recommendation that credits
    // no one.
    if crate::game_loop::npc::fake_player::info(world, target).is_some()
        && let Some(name) = crate::game_loop::npc::fake_player::object_name(world, target)
            .and_then(|n| crate::game_loop::npc::fake_player::talkable_name(world, &n))
    {
        let Some(rec_left) = recommendations_left(world, player) else {
            return;
        };
        send_sm(
            world,
            player,
            sm_ids::YOU_HAVE_RECOMMENDED_C1_YOU_HAVE_S2_RECOMMENDATIONS_LEFT,
            &[SmParam::Text(name), SmParam::Int(rec_left - 1)],
        );
        if let Some(p) = world.objects.get_component_mut::<Player>(&player) {
            p.rec_left -= 1;
        }
        update_user_info(world, player);
        send_ex_vote(world, player);
        return;
    }
    if world.objects.get_component::<Player>(&target).is_none() {
        send_sm(world, player, sm_ids::THAT_IS_AN_INCORRECT_TARGET, &[]);
        return;
    }

    if target != target_id {
        return;
    }
    if target == player {
        send_sm(world, player, sm_ids::YOU_CANNOT_RECOMMEND_YOURSELF, &[]);
        return;
    }
    if recommendations_left(world, player).is_none() {
        return;
    }
    let target_rec_have = world
        .objects
        .get_component::<Player>(&target)
        .map_or(0, |p| p.rec_have);
    if target_rec_have >= 255 {
        send_sm(
            world,
            player,
            sm_ids::YOUR_SELECTED_TARGET_CAN_NO_LONGER_RECEIVE_A_RECOMMENDATION,
            &[],
        );
        return;
    }

    if let Some(t) = world.objects.get_component_mut::<Player>(&target)
        && t.rec_have < 255
    {
        t.rec_have += 1;
    }
    let player_rec_left = {
        let p = world
            .objects
            .get_component_mut::<Player>(&player)
            .expect("player online");
        if p.rec_left > 0 {
            p.rec_left -= 1;
        }
        p.rec_left
    };

    let target_name = player_name_or_empty(world, target);
    send_sm(
        world,
        player,
        sm_ids::YOU_HAVE_RECOMMENDED_C1_YOU_HAVE_S2_RECOMMENDATIONS_LEFT,
        &[
            SmParam::PlayerName(target_name),
            SmParam::Int(player_rec_left),
        ],
    );
    let player_name = player_name_or_empty(world, player);
    send_sm(
        world,
        target,
        sm_ids::YOU_HAVE_BEEN_RECOMMENDED_BY_C1,
        &[SmParam::PlayerName(player_name)],
    );

    update_user_info(world, player);
    super::player_info::broadcast_user_info(world, target);
    send_ex_vote(world, player);
    send_ex_vote(world, target);
}

pub(crate) fn apply_give_recommendation(
    world: &mut World,
    effector_oid: i32,
    effected_oid: i32,
    amount: i32,
) {
    let Some(rec_have) = world
        .objects
        .get_component::<Player>(&effected_oid)
        .map(|p| p.rec_have)
    else {
        return;
    };
    let recommendations_given = if rec_have + amount >= 255 {
        255 - rec_have
    } else {
        amount
    };
    if recommendations_given > 0 {
        if let Some(p) = world.objects.get_component_mut::<Player>(&effected_oid) {
            p.rec_have = clamp_reco(p.rec_have + recommendations_given);
        }
        send_sm(
            world,
            effected_oid,
            sm_ids::YOU_OBTAINED_S1_RECOMMENDATION_S,
            &[SmParam::Int(recommendations_given)],
        );
        update_user_info(world, effected_oid);
        send_ex_vote(world, effected_oid);
    } else if world
        .objects
        .get_component::<Player>(&effector_oid)
        .is_some()
    {
        send_sm(world, effector_oid, sm_ids::NOTHING_HAPPENED, &[]);
    }
}

pub(crate) fn handle_reco_give(world: &mut World, player_object_id: i32, seq: u64) {
    let Some(p) = world.objects.get_component::<Player>(&player_object_id) else {
        return;
    };
    if p.reco_give_seq != seq {
        return;
    }

    let reco_to_give = {
        let p = world
            .objects
            .get_component_mut::<Player>(&player_object_id)
            .expect("checked");
        let amount = if p.reco_two_hours_given {
            1
        } else {
            p.reco_two_hours_given = true;
            10
        };
        p.rec_left = clamp_reco(p.rec_left + amount);
        amount
    };

    send_sm(
        world,
        player_object_id,
        sm_ids::YOU_OBTAINED_S1_RECOMMENDATION_S,
        &[SmParam::Int(reco_to_give)],
    );
    update_user_info(world, player_object_id);

    world.scheduler.schedule(
        world.tick + RECO_GIVE_PERIOD,
        ScheduledTask::RecoGive {
            player_object_id,
            seq,
        },
    );
}

pub(crate) fn start_reco_give_task(world: &mut World, player_object_id: i32) {
    let seq = world.next_reco_give_seq();
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_object_id) {
        p.reco_give_seq = seq;
    }
    world.scheduler.schedule(
        world.tick + RECO_GIVE_INITIAL_DELAY,
        ScheduledTask::RecoGive {
            player_object_id,
            seq,
        },
    );
}

pub(crate) fn reset_recommends(world: &mut World) {
    let _ = world.db.send(db::DbCommand::ResetRecommends);

    let online: Vec<i32> = world.in_game_player_oids().collect();
    for oid in online {
        if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
            p.rec_left = 0;
            p.rec_have = clamp_reco(p.rec_have - 20);
        }
        send_ex_vote(world, oid);
        super::player_info::broadcast_user_info(world, oid);
    }
}
