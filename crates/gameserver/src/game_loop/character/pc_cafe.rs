use crate::game_loop::helpers::send_to_player;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::Player;
use network::server_packets::{self, SmParam, sm_ids};

use crate::game_loop::helpers::client_for_player;

pub(crate) fn points_of(world: &World, object_id: i32) -> i32 {
    world.comp_or(object_id, 0, |p: &Player| p.pccafe_points)
}

pub(crate) fn set_points(world: &mut World, object_id: i32, count: i32) {
    let before = points_of(world, object_id);
    let total = count.min(world.cfg.premium.pc_cafe_max_points);
    let Some(p) = world.objects.get_component_mut::<Player>(&object_id) else {
        return;
    };
    p.pccafe_points = total;
    send_to_player(
        world,
        object_id,
        server_packets::ex_pccafe_point_info(total, total - before, 1),
    );
}

fn award(world: &mut World, object_id: i32, mut points: i32, message_id: i16) {
    let max = world.cfg.premium.pc_cafe_max_points;
    let current = points_of(world, object_id);
    if current + points > max {
        points = max - current;
    }
    send_to_player(
        world,
        object_id,
        server_packets::system_message_with(message_id, &[SmParam::Int(points)]),
    );
    let total = current + points;
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.pccafe_points = total;
    }
    send_to_player(
        world,
        object_id,
        server_packets::ex_pccafe_point_info(total, points, 1),
    );
}

pub(crate) fn add_points(world: &mut World, object_id: i32, amount: i32) {
    if !world.objects.has_component::<Player>(&object_id) {
        return;
    }
    let total = (points_of(world, object_id) + amount).min(world.cfg.premium.pc_cafe_max_points);
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.pccafe_points = total;
    }
    send_to_player(
        world,
        object_id,
        server_packets::system_message_with(
            sm_ids::YOU_EARNED_S1_PA_POINT_S,
            &[SmParam::Int(amount)],
        ),
    );
    send_to_player(
        world,
        object_id,
        server_packets::ex_pccafe_point_info(total, amount, 1),
    );
}

fn maybe_double(world: &mut World, points: i32, single_message: i16) -> (i32, i16) {
    if world.cfg.premium.pc_cafe_enable_double_points
        && world.roll(100) < world.cfg.premium.pc_cafe_double_points_chance
    {
        (points * 2, sm_ids::DOUBLE_POINTS_YOU_EARNED_S1_PA_POINT_S)
    } else {
        (points, single_message)
    }
}

fn randomize(world: &mut World, points: i32) -> i32 {
    let low = points / 2;
    if points <= low {
        return points;
    }
    low + world.roll(points - low + 1)
}

/// A second call makes the older timer stale, so that buying premium again does
/// not double the payout rate.
pub(crate) fn run(world: &mut World, player_object_id: i32) {
    if !world.cfg.premium.pc_cafe_enabled || !world.cfg.premium.pc_cafe_retail_like {
        return;
    }
    if world
        .objects
        .get_component::<Player>(&player_object_id)
        .is_none()
    {
        return;
    }
    let seq = world.next_pc_cafe_seq();
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_object_id) {
        p.pc_cafe_seq = seq;
    }
    let period = reward_period_ticks(world);
    world.scheduler.schedule(
        world.tick + period,
        ScheduledTask::PcCafeReward {
            player_object_id,
            seq,
        },
    );
}

fn reward_period_ticks(world: &World) -> u64 {
    data::model::ticks::ms_to_ticks(world.cfg.premium.pc_cafe_reward_time).max(1)
}

pub(crate) fn handle_reward(world: &mut World, player_object_id: i32, seq: u64) {
    let Some(p) = world.objects.get_component::<Player>(&player_object_id) else {
        return;
    };
    if p.pc_cafe_seq != seq {
        return;
    }
    give_retail_point(world, player_object_id);
    let period = reward_period_ticks(world);
    world.scheduler.schedule(
        world.tick + period,
        ScheduledTask::PcCafeReward {
            player_object_id,
            seq,
        },
    );
}

pub(crate) fn give_retail_point(world: &mut World, player_object_id: i32) {
    let cfg = &world.cfg.premium;
    if !cfg.pc_cafe_enabled || !cfg.pc_cafe_retail_like {
        return;
    }
    // An offline-shop character is still in the world but must not earn.
    if client_for_player(world, player_object_id).is_none()
        || world.offline_traders.contains_key(&player_object_id)
    {
        return;
    }
    if cfg.pc_cafe_only_premium
        && !crate::game_loop::admin::premium::has_premium_status(world, player_object_id)
    {
        return;
    }

    let mut points = world.cfg.premium.acquisition_pc_cafe_retail_like_points;
    // The award, not the balance, is compared with the cap, so a player at the
    // cap is still told they earned points. Kept on purpose.
    if points >= world.cfg.premium.pc_cafe_max_points {
        send_to_player(
            world,
            player_object_id,
            server_packets::system_message_with(
                sm_ids::YOU_HAVE_EARNED_THE_MAXIMUM_NUMBER_OF_PA_POINTS,
                &[],
            ),
        );
        return;
    }
    if world.cfg.premium.pc_cafe_random_point {
        points = randomize(world, points);
    }
    let (points, message_id) = maybe_double(world, points, sm_ids::YOU_EARNED_S1_PA_POINT_S);
    award(world, player_object_id, points, message_id);
}

pub(crate) fn give_point(world: &mut World, player_object_id: i32, exp: f64) {
    use data::zone_data::ZoneKind;

    let cfg = &world.cfg.premium;
    if cfg.pc_cafe_retail_like || !cfg.pc_cafe_enabled {
        return;
    }
    let in_zone = |kind: ZoneKind| {
        crate::game_loop::space::zones::has_zone_flag(world, player_object_id, kind)
    };
    if in_zone(ZoneKind::Peace) || in_zone(ZoneKind::Pvp) || in_zone(ZoneKind::Siege) {
        return;
    }
    if client_for_player(world, player_object_id).is_none()
        || world
            .objects
            .get_component::<Player>(&player_object_id)
            .is_some_and(|p| p.jailed)
    {
        return;
    }
    if world.cfg.premium.pc_cafe_only_premium
        && !crate::game_loop::admin::premium::has_premium_status(world, player_object_id)
    {
        return;
    }
    if points_of(world, player_object_id) >= world.cfg.premium.pc_cafe_max_points {
        send_to_player(
            world,
            player_object_id,
            server_packets::system_message_with(
                sm_ids::YOU_HAVE_EARNED_THE_MAXIMUM_NUMBER_OF_PA_POINTS,
                &[],
            ),
        );
        return;
    }

    let mut points = (exp * 0.0001 * world.cfg.premium.pc_cafe_point_rate).to_i32();
    if world.cfg.premium.pc_cafe_random_point {
        points = randomize(world, points);
    }
    if points == 0
        && exp > 0.0
        && world.cfg.premium.pc_cafe_reward_low_exp_kills
        && world.roll(100) < world.cfg.premium.pc_cafe_low_exp_kills_chance
    {
        points = 1;
    }
    if points <= 0 {
        return;
    }
    // Both branches use the double-points message on purpose.
    let (points, message_id) = maybe_double(
        world,
        points,
        sm_ids::DOUBLE_POINTS_YOU_EARNED_S1_PA_POINT_S,
    );
    award(world, player_object_id, points, message_id);
}

pub(crate) fn on_enter_world(world: &mut World, player_object_id: i32) {
    if world.cfg.premium.pc_cafe_enabled {
        let points = points_of(world, player_object_id);
        let packet = if points > 0 {
            server_packets::ex_pccafe_point_info(points, 0, 1)
        } else {
            server_packets::ex_pccafe_point_info_empty()
        };
        send_to_player(world, player_object_id, packet);
    }
    run(world, player_object_id);
}
