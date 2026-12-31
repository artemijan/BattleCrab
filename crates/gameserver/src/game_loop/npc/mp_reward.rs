use crate::game_loop::combat::pvp;
use crate::game_loop::helpers;
use crate::game_loop::party;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::servitor;
use crate::game_loop::skills::effects::damage::broadcast_vitals;
use crate::game_loop::world::World;
use data::model::components::stats::Vitals;
use data::model::ticks::ms_to_ticks;
use data::npc_data::MpReward;

pub(crate) fn on_npc_death(world: &mut World, npc_oid: i32, killer_oid: i32) {
    let Some(reward) = super::npc_template(world, npc_oid).and_then(|t| t.mp_reward) else {
        return;
    };
    if reward.value <= 0 || reward.ticks <= 0 || !helpers::is_playable(world, killer_oid) {
        return;
    }
    let killer = pvp::acting_player(world, killer_oid);
    let mut receivers = vec![killer];
    if reward.party {
        let range = f64::from(world.cfg.character.alt_party_range);
        receivers.extend(
            party::party_members(world, killer)
                .unwrap_or_default()
                .into_iter()
                .filter(|&m| {
                    m != killer
                        && crate::game_loop::space::distance::within_3d(world, m, npc_oid, range)
                }),
        );
    }
    for player in receivers {
        start(world, player, reward);
        for summon in servitor::servitors_of(world, player) {
            start(world, summon, reward);
        }
    }
}

/// The per-tick amount is fixed at the start; `DIFF` uses integer division. All
/// N ticks are paid.
fn start(world: &mut World, receiver: i32, reward: MpReward) {
    let Some(max_mp) = world
        .objects
        .get_component::<Vitals>(&receiver)
        .map(|v| f64::from(v.max_mp))
    else {
        return;
    };
    let per_tick = if reward.percent {
        max_mp * f64::from(reward.value) / 100.0 / f64::from(reward.ticks)
    } else {
        f64::from(reward.value / reward.ticks)
    };
    schedule(world, receiver, reward.ticks, per_tick);
}

fn schedule(world: &mut World, receiver: i32, ticks_left: i32, per_tick: f64) {
    let period = ms_to_ticks(world.cfg.character.effect_tick_ratio_ms);
    world.scheduler.schedule(
        world.tick + period,
        ScheduledTask::MpReward {
            object_id: receiver,
            ticks_left,
            per_tick_bits: per_tick.to_bits(),
        },
    );
}

pub(crate) fn tick(world: &mut World, receiver: i32, ticks_left: i32, per_tick_bits: u64) {
    let per_tick = f64::from_bits(per_tick_bits);
    let Some(vitals) = world.objects.get_component_mut::<Vitals>(&receiver) else {
        return;
    };
    let cur_mp = (vitals.cur_mp + per_tick).min(f64::from(vitals.max_mp));
    #[expect(clippy::float_cmp, reason = "whether the capped sum moved at all")]
    let changed = cur_mp != vitals.cur_mp;
    if changed {
        vitals.cur_mp = cur_mp;
        broadcast_vitals(world, receiver);
    }
    if ticks_left > 1 {
        schedule(world, receiver, ticks_left - 1, per_tick);
    }
}
