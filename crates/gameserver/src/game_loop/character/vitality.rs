use crate::game_loop::helpers::send_to_player;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::social::PartyRef;
use data::model::stats::Stat;
use data::model::{MAX_VITALITY_POINTS, MIN_VITALITY_POINTS, Player};
use network::server_packets::sm_ids;

use crate::game_loop::combat::death::is_lucky;
use crate::game_loop::helpers::send_sm_bare_to_player as send_sm;

pub(crate) fn vitality_points(world: &World, object_id: i32) -> i32 {
    world
        .objects
        .get_component::<Player>(&object_id)
        .map_or(0, |p| {
            p.vitality_points
                .clamp(MIN_VITALITY_POINTS, MAX_VITALITY_POINTS)
        })
}

/// A `VITALITY_EXP_RATE` buff scales the config rate; it does not replace it.
pub(crate) fn vitality_exp_bonus(world: &World, object_id: i32) -> f64 {
    if vitality_points(world, object_id) > 0 {
        crate::game_loop::helpers::stat_mul(world, object_id, Stat::VitalityExpRate)
            * world.cfg.rates.rate_vitality_exp_multiplier
    } else {
        1.0
    }
}

pub(crate) fn exp_bonus_multiplier(world: &World, object_id: i32) -> f64 {
    let max = world.cfg.character.max_bonus_exp;
    bonus_multiplier(world, object_id, Stat::BonusExp, max)
}

pub(crate) fn sp_bonus_multiplier(world: &World, object_id: i32) -> f64 {
    let max = world.cfg.character.max_bonus_sp;
    bonus_multiplier(world, object_id, Stat::BonusSp, max)
}

fn bonus_multiplier(world: &World, object_id: i32, stat: Stat, max: f64) -> f64 {
    let vitality = vitality_exp_bonus(world, object_id);
    let skills = 1.0 + crate::game_loop::helpers::stat_value(world, object_id, stat, 0.0) / 100.0;
    let mut bonus = 1.0;
    if vitality > 1.0 {
        bonus += vitality - 1.0;
    }
    if skills > 1.0 {
        bonus += skills - 1.0;
    }
    bonus = bonus.max(1.0);
    if max > 0.0 {
        bonus = bonus.min(max);
    }
    bonus
}

/// The "vitality has decreased" line is deliberately not sent: it would fire on
/// nearly every kill.
pub(crate) fn set_vitality_points(
    world: &mut World,
    object_id: i32,
    value: i32,
    quiet: bool,
) -> bool {
    let points = value.clamp(MIN_VITALITY_POINTS, MAX_VITALITY_POINTS);
    let current = vitality_points(world, object_id);
    if points == current {
        return false;
    }

    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.vitality_points = points;
    } else {
        return false;
    }

    if !quiet {
        if points > current {
            send_sm(world, object_id, sm_ids::YOUR_VITALITY_HAS_INCREASED);
        }
        if points == MIN_VITALITY_POINTS {
            send_sm(world, object_id, sm_ids::YOUR_VITALITY_IS_FULLY_EXHAUSTED);
        } else if points == MAX_VITALITY_POINTS {
            send_sm(world, object_id, sm_ids::YOUR_VITALITY_IS_AT_MAXIMUM);
        }
    }

    // Sent even when `quiet`: the client's vitality gauge must track the pool.
    send_to_player(
        world,
        object_id,
        network::enter_world::ex_vitality_point_info(points),
    );
    super::player_info::broadcast_user_info_of(
        world,
        object_id,
        &[data::enums::UserInfoType::VitaFame],
    );
    notify_party_vitality(world, object_id);
    true
}

/// `value` is signed: negative consumes, positive restores. Returns true if the
/// pool moved.
pub(crate) fn update_vitality_points(
    world: &mut World,
    object_id: i32,
    value: i32,
    use_rates: bool,
    quiet: bool,
) -> bool {
    if value == 0 || !world.cfg.character.enable_vitality {
        return false;
    }

    let mut points = f64::from(value);
    if use_rates {
        if is_lucky(world, object_id) {
            return false;
        }
        if points < 0.0 {
            let rate = consume_rate(world, object_id);
            if rate <= 0.0 {
                return false;
            }
            points *= rate;
        }
        if points > 0.0 {
            points *= world.cfg.rates.rate_vitality_gain;
        } else {
            points *= world.cfg.rates.rate_vitality_lost;
        }
    }

    let current = vitality_points(world, object_id);
    let target = if points > 0.0 {
        (f64::from(current) + points).min(f64::from(MAX_VITALITY_POINTS))
    } else {
        (f64::from(current) + points).max(f64::from(MIN_VITALITY_POINTS))
    };
    if (target - f64::from(current)).abs() <= 1e-6 {
        return false;
    }
    set_vitality_points(world, object_id, target.to_i32(), quiet)
}

/// Returns what a kill costs as a negative delta; 0 means no change.
pub(crate) fn kill_vitality_delta(
    world: &World,
    npc_level: i32,
    npc_exp_reward: f64,
    player_level: i32,
    exp: f64,
    is_boss: bool,
) -> i32 {
    let consume_by_boss = world.cfg.npc.vitality_consume_by_boss;
    if npc_level <= 0 || npc_exp_reward <= 0.0 || (is_boss && consume_by_boss == 0) {
        return 0;
    }
    let level_gap = f64::from((player_level - npc_level).max(1));
    let divisor = if player_level < 85 {
        1000.0
    } else if is_boss {
        f64::from(consume_by_boss)
    } else {
        f64::from(world.cfg.npc.vitality_consume_by_mob)
    };
    let points = ((exp / divisor) * level_gap).to_i32();
    -points.max(1)
}

fn notify_party_vitality(world: &World, object_id: i32) {
    if world
        .objects
        .get_component::<PartyRef>(&object_id)
        .is_none()
    {
        return;
    }
    crate::game_loop::party::notify_party_vitality_points(world, object_id);
}

const VITALITY_DAILY_ADD: i32 = MAX_VITALITY_POINTS / 4;

pub(crate) fn reset_vitality(world: &mut World, weekly: bool) {
    if !world.cfg.character.enable_vitality {
        return;
    }

    let online: Vec<i32> = world.in_game_player_oids().collect();
    for oid in online {
        let target = if weekly {
            MAX_VITALITY_POINTS
        } else {
            vitality_points(world, oid) + VITALITY_DAILY_ADD
        };
        set_vitality_points(world, oid, target, false);
        if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
            let refill = |v: i32| {
                if weekly {
                    MAX_VITALITY_POINTS
                } else {
                    (v + VITALITY_DAILY_ADD).min(MAX_VITALITY_POINTS)
                }
            };
            let active = p.class_index;
            if active != 0 {
                p.base_vitality_points = refill(p.base_vitality_points);
            }
            for s in p.subclasses.iter_mut().filter(|s| s.class_index != active) {
                s.vitality_points = refill(s.vitality_points);
            }
        }
    }

    let _ = world.db.send(db::DbCommand::ResetVitality { weekly });
}

fn consume_rate(world: &World, object_id: i32) -> f64 {
    let stat = Stat::VitalityConsumeRate;
    crate::game_loop::helpers::stat_value(world, object_id, stat, 1.0)
}
