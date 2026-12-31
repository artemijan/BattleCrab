use crate::game_loop::skills::skill_by_id;
use crate::game_loop::space::position::maybe_position;
use data::model::skill::active_buff::ActiveBuff;

use crate::game_loop::helpers::spend_mp;
use crate::game_loop::helpers::stat_add;
use crate::game_loop::world::World;
use data::model::components::space::{Position, ZoneFlags};
use data::model::components::stats::Vitals;
use data::model::ticks::ms_to_ticks;
use data::zone_data::ZoneKind;

pub(crate) const SWEEP_PERIOD: u64 = 10;

/// Returns the (ALTERED, `DANGER_AREA`) flags; only zones that affect this player
/// count.
pub(crate) fn altered_and_danger_at(
    world: &World,
    object_id: i32,
    pos: (i32, i32, i32),
) -> (bool, bool) {
    let mut altered = false;
    let mut danger = false;
    for params in world
        .data
        .zone_data
        .zones_at(pos.0, pos.1, pos.2)
        .filter(|z| super::zones::is_affected(world, object_id, z))
        .filter_map(|z| z.effect.as_ref())
    {
        altered = true;
        danger |= params.show_danger_icon;
    }
    (altered, danger)
}

pub(crate) fn effect_zone_tick(world: &mut World) {
    let occupants = zone_occupants(world, ZoneKind::Effect);

    for (idx, players) in occupants {
        let now = world.tick;
        if let Some(&due) = world.effect_zone_next_tick.get(&idx)
            && due > now
        {
            continue;
        }
        let Some(mut params) = world.data.zone_data.zones[idx].effect.clone() else {
            continue;
        };
        if params.skills.is_empty() {
            let zone_id = world.data.zone_data.zones[idx].id;
            params
                .skills
                .extend((world.script_hooks.zone_energy)(world, zone_id));
        }
        if !params.enabled || !params.casts_on_players || params.skills.is_empty() {
            continue;
        }

        if !arm_timer(world, idx, now, params.initial_delay, params.reuse) {
            continue;
        }

        for oid in players {
            // The chance is rolled once per creature, not once per skill.
            if world.draw(100) >= params.chance {
                continue;
            }
            for &(skill_id, skill_level) in &params.skills {
                let Some(skill) = skill_by_id(world, skill_id, skill_level) else {
                    continue;
                };
                // Do not refresh a buff already held at this level or better,
                // or the Hot Springs buffs would re-cast forever.
                if let Err(refusal) =
                    crate::game_loop::skills::conditions::check_cast(world, oid, &skill, oid)
                {
                    if let Some(client_id) =
                        crate::game_loop::helpers::client_for_player(world, oid)
                    {
                        crate::game_loop::skills::conditions::send_refusal_lines(
                            world, client_id, oid, &skill, oid, &refusal,
                        );
                    }
                    continue;
                }
                if already_affected_at_least(world, oid, skill_id, skill_level) {
                    continue;
                }
                crate::game_loop::skills::effects::apply_skill_effects(world, oid, oid, &skill);
            }
        }
    }
}

fn zone_occupants(world: &mut World, kind: ZoneKind) -> Vec<(usize, Vec<i32>)> {
    let mut occupants: Vec<(usize, Vec<i32>)> = Vec::new();
    let mut pairs: Vec<(usize, i32)> = Vec::new();
    let World { objects, data, .. } = &mut *world;
    objects.for_each_mut::<(&data::model::Player, &Position, &Vitals, &ZoneFlags)>(
        |(p, pos, v, flags)| {
            if v.dead || flags.mask & kind.bit() == 0 {
                return;
            }
            for idx in data.zone_data.zone_indices_at(pos.x, pos.y, pos.z) {
                if data.zone_data.zones[idx].kind == kind {
                    pairs.push((idx, p.object_id));
                }
            }
        },
    );
    pairs.retain(|&(idx, oid)| {
        super::zones::is_affected(world, oid, &world.data.zone_data.zones[idx])
    });
    pairs.sort_unstable();
    for (idx, oid) in pairs {
        match occupants.last_mut() {
            Some((i, list)) if *i == idx => list.push(oid),
            _ => occupants.push((idx, vec![oid])),
        }
    }
    occupants
}

fn already_affected_at_least(world: &World, oid: i32, skill_id: i32, level: i32) -> bool {
    let fits = |b: &ActiveBuff| b.skill_id == skill_id && b.skill_level >= level;
    crate::game_loop::skills::abnormal::find_buff(world, oid, fits).is_some()
}

/// The first sight of a zone only schedules `initial_delay` and does not fire.
/// The `.max(1)` stops a zero `reuse` from re-arming on the same tick forever.
fn arm_timer(world: &mut World, idx: usize, now: u64, initial_delay: i32, reuse: i32) -> bool {
    use std::collections::hash_map::Entry;
    match world.effect_zone_next_tick.entry(idx) {
        Entry::Occupied(mut e) => {
            e.insert(now + ms_to_ticks(reuse).max(1));
            true
        }
        Entry::Vacant(e) => {
            e.insert(now + ms_to_ticks(initial_delay.max(reuse)).max(1));
            false
        }
    }
}

/// Castle traps act only during that castle's siege, and spare its defenders.
pub(crate) fn damage_zone_tick(world: &mut World) {
    let occupants = zone_occupants(world, ZoneKind::Damage);

    for (idx, players) in occupants {
        let now = world.tick;
        if let Some(&due) = world.effect_zone_next_tick.get(&idx)
            && due > now
        {
            continue;
        }
        let Some(params) = world.data.zone_data.zones[idx].damage.clone() else {
            continue;
        };
        if !params.enabled {
            continue;
        }
        let siege = params.castle_id > 0;
        if siege && !siege_in_progress(world, params.castle_id) {
            continue;
        }

        if !arm_timer(world, idx, now, params.initial_delay, params.reuse) {
            continue;
        }

        for oid in players {
            if siege && crate::game_loop::siege::is_siege_defender(world, params.castle_id, oid) {
                continue;
            }
            if params.hp_per_tick > 0 {
                // Zone damage is blocked by `HP_BLOCK`, unlike a DoT tick.
                // Buffs grant `DAMAGE_ZONE_VULN` as a negative value, so it
                // mitigates.
                let vuln =
                    1.0 + stat_add(world, oid, data::model::stats::Stat::DamageZoneVuln) / 100.0;
                crate::game_loop::combat::apply_physical_damage(
                    world,
                    oid,
                    oid,
                    f64::from(params.hp_per_tick) * vuln,
                    crate::game_loop::combat::DamageHit {
                        overload: true,
                        ..Default::default()
                    },
                );
            }
            if params.mp_per_tick > 0 {
                let vuln =
                    1.0 + stat_add(world, oid, data::model::stats::Stat::DamageZoneVuln) / 100.0;
                spend_mp(world, oid, f64::from(params.mp_per_tick) * vuln);
            }
        }
    }
}

/// (speed multiplier, event id); (1.0, 0) outside a swamp.
pub(crate) fn swamp_at(world: &World, oid: i32) -> (f64, i32) {
    let Some(pos) = maybe_position(world, oid) else {
        return (1.0, 0);
    };
    for idx in world.data.zone_data.zone_indices_at(pos.x, pos.y, pos.z) {
        let zone = &world.data.zone_data.zones[idx];
        if zone.kind != ZoneKind::Swamp {
            continue;
        }
        let Some(p) = zone.swamp.as_ref() else {
            continue;
        };
        if !p.enabled {
            continue;
        }
        if !super::zones::is_affected(world, oid, zone) {
            continue;
        }
        if p.castle_id > 0 {
            if !siege_in_progress(world, p.castle_id) {
                continue;
            }
            let player = crate::game_loop::servitor::owner_of(world, oid).unwrap_or(oid);
            if crate::game_loop::siege::is_siege_defender(world, p.castle_id, player) {
                continue;
            }
        }
        return (p.move_bonus, p.event_id);
    }
    (1.0, 0)
}

fn siege_in_progress(world: &World, castle_id: i32) -> bool {
    world.sieges.get(&castle_id).is_some_and(|s| s.in_progress)
}
