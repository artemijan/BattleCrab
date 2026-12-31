use crate::game_loop::helpers::is_dead;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::Player;
use data::model::components::space::WaterTask;
use data::model::components::stats::Vitals;
use data::zone_data::ZoneKind;
use network::server_packets::{self, SmParam, sm_ids};

use crate::game_loop::helpers::{send_sm_to_player, send_to_player};

const GAUGE_CYAN: i32 = 2;

pub(crate) const BREATH_BASE_MS: u64 = 60_000;

const DEFAULT_BASE_BREATH: i32 = 100;

/// `Stat::BREATH` is a percentage whose base is the class's `baseBreath`, not
/// milliseconds.
pub(crate) fn breath_ms(world: &World, object_id: i32) -> u64 {
    use data::model::stats::Stat;
    let base_breath = f64::from(
        world
            .objects
            .get_component::<Player>(&object_id)
            .and_then(|p| world.data.player_templates.get(p.base_template_class()))
            .map_or(DEFAULT_BASE_BREATH, |t| t.base_breath),
    );
    let percent = world
        .objects
        .get_component::<data::model::components::stats::StatModifiers>(&object_id)
        .map_or(base_breath, |mods| {
            data::model::stat_finalize::finalize(mods, Stat::Breath, base_breath)
        });
    (BREATH_BASE_MS.to_f64() * percent / 100.0)
        .to_i32()
        .to_u64()
}

const DAMAGE_PERIOD_TICKS: u64 = 10;

/// Whether the drowning task is running, which is not the same as standing in
/// water.
pub(crate) fn is_drowning_task_active(world: &World, object_id: i32) -> bool {
    world.objects.has_component::<WaterTask>(&object_id)
}

pub(crate) fn check_water_state(world: &mut World, object_id: i32) {
    let in_water_zone =
        crate::game_loop::space::zones::has_zone_flag(world, object_id, ZoneKind::Water);
    if in_water_zone {
        start_water_task(world, object_id);
    } else {
        stop_water_task(world, object_id);
    }
}

pub(crate) fn start_water_task(world: &mut World, object_id: i32) {
    if world.objects.has_component::<WaterTask>(&object_id) {
        return;
    }
    if is_dead(world, object_id) {
        return;
    }
    let breath = breath_ms(world, object_id);
    let next_damage_tick = world.tick + breath / 100;
    world
        .objects
        .add_components(&object_id, WaterTask { next_damage_tick });
    send_to_player(
        world,
        object_id,
        server_packets::setup_gauge(object_id, GAUGE_CYAN, breath.to_i32()),
    );
}

/// The zero-length gauge is what removes the bar, so every stop path must send
/// it.
pub(crate) fn stop_water_task(world: &mut World, object_id: i32) {
    if !world.objects.has_component::<WaterTask>(&object_id) {
        return;
    }
    world.objects.remove_component::<WaterTask>(&object_id);
    send_to_player(
        world,
        object_id,
        server_packets::setup_gauge(object_id, GAUGE_CYAN, 0),
    );
}

pub(crate) fn drown_tick(world: &mut World) {
    let now = world.tick;
    let mut due: Vec<i32> = Vec::new();
    world
        .objects
        .for_each_mut::<(&Player, &mut WaterTask)>(|(p, mut task)| {
            if task.next_damage_tick > now {
                return;
            }
            // Fixed rate: the next beat counts from the one just due, not from
            // now.
            task.next_damage_tick += DAMAGE_PERIOD_TICKS;
            due.push(p.object_id);
        });

    for oid in due {
        let Some(max_hp) = world
            .objects
            .get_component::<Vitals>(&oid)
            .filter(|v| !v.dead)
            .map(|v| v.max_hp)
        else {
            continue;
        };
        let reduce_hp = (f64::from(max_hp) / 100.0).max(1.0);
        // Straight to HP: through the normal damage path a full CP bar would
        // delay drowning indefinitely.
        super::falling::damage_self(world, oid, reduce_hp);
        send_sm_to_player(
            world,
            oid,
            sm_ids::YOU_HAVE_TAKEN_S1_DAMAGE_BECAUSE_YOU_WERE_UNABLE_TO_BREATHE,
            &[SmParam::Int(reduce_hp.to_i32())],
        );
    }
}
