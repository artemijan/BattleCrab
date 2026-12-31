use commons::number::ToNumber;
use data::model::Player;
use data::model::components;
use data::zone_data::ZoneKind;

use crate::game_loop::world::World;
use data::model::stats::Stat;
use network::server_packets::{self, SmParam, sm_ids};

use crate::game_loop::helpers::{is_dead, send_sm_to_player, send_to_player};

pub(crate) const SAFE_FALL_HEIGHT: i32 = 333;

fn safe_fall_height(world: &World, player: &Player) -> i32 {
    world
        .data
        .player_templates
        .get(player.base_template_class())
        .map_or(SAFE_FALL_HEIGHT, |t| t.base_safe_fall)
}

const FALLING_VALIDATION_DELAY_TICKS: u64 = 10;

const DAMAGE_DELAY_TICKS: u64 = 15;

/// `Stat::Fall` reduces the damage, not the safe height. The result may be
/// negative; only positive values are applied.
pub(crate) fn calc_fall_dam(world: &World, object_id: i32, fall_height: i32) -> f64 {
    if !world.cfg.general.enable_falling_damage || fall_height < 0 {
        return 0.0;
    }
    let Some(max_hp) = world
        .objects
        .get_component::<components::stats::Vitals>(&object_id)
        .map(|v| v.max_hp)
    else {
        return 0.0;
    };
    let base = (f64::from(fall_height) * f64::from(max_hp)) / 1000.0;
    match world
        .objects
        .get_component::<data::model::components::stats::StatModifiers>(&object_id)
    {
        Some(mods) => data::model::stat_finalize::finalize(mods, Stat::Fall, base),
        None => base,
    }
}

/// True means "swallow this position report", not "is airborne". The report
/// that starts a fall returns false and is still reconciled.
pub(crate) fn is_falling(world: &mut World, object_id: i32, client_z: i32) -> bool {
    if is_dead(world, object_id) {
        return false;
    }
    let Some(player) = world.objects.get_component::<Player>(&object_id) else {
        return false;
    };
    if player.is_flying() {
        return false;
    }
    if crate::game_loop::space::zones::has_zone_flag(world, object_id, ZoneKind::Water) {
        return false;
    }

    let falling_until = player.falling_until_tick;
    let safe_fall = safe_fall_height(world, player);
    if falling_until != 0 && world.tick < falling_until {
        return true;
    }

    let Some(pos) = world
        .objects
        .get_component::<components::space::Position>(&object_id)
        .copied()
    else {
        return false;
    };
    let delta_z = pos.z.saturating_sub(client_z);

    if delta_z <= safe_fall {
        clear_falling(world, object_id);
        return false;
    }

    // Without geodata the server's Z is a guess, so a large delta says nothing
    // about a fall.
    if !world.geo.has_geo(pos.x, pos.y) {
        clear_falling(world, object_id);
        return false;
    }

    // Only the height of the first report of a fall counts.
    let existing = world
        .objects
        .get_component::<components::space::FallingDamage>(&object_id)
        .map_or(0, |f| f.damage);
    let damage = if existing == 0 {
        calc_fall_dam(world, object_id, delta_z).to_i32()
    } else {
        existing
    };
    world.objects.add_components(
        &object_id,
        components::space::FallingDamage {
            due_tick: world.tick + DAMAGE_DELAY_TICKS,
            damage,
        },
    );

    send_to_player(
        world,
        object_id,
        server_packets::validate_location(object_id, pos.x, pos.y, pos.z, pos.heading),
    );
    set_falling(world, object_id);

    false
}

pub(crate) fn set_falling(world: &mut World, object_id: i32) {
    let until = world.tick + FALLING_VALIDATION_DELAY_TICKS;
    set_falling_until(world, object_id, until);
}

fn set_falling_until(world: &mut World, object_id: i32, tick: u64) {
    world.comp_edit(object_id, |p: &mut Player| p.falling_until_tick = tick);
}

fn clear_falling(world: &mut World, object_id: i32) {
    set_falling_until(world, object_id, 0);
}

/// An invulnerable player's pending fall is discarded, not deferred. Damage is
/// capped at HP - 1, so falling cannot kill, but the message shows the uncapped
/// number.
pub(crate) fn falling_damage_tick(world: &mut World) {
    let now = world.tick;
    let due = world
        .objects
        .filter_map::<(&Player, &components::space::FallingDamage), _>(|(p, fall)| {
            (fall.due_tick <= now).then_some((p.object_id, fall.damage))
        });

    for (oid, damage) in due {
        world
            .objects
            .remove_component::<components::space::FallingDamage>(&oid);
        if damage <= 0 {
            continue;
        }
        if crate::game_loop::combat::damage_message::is_invul(world, oid) {
            continue;
        }
        let Some(cur_hp) = world
            .objects
            .get_component::<components::stats::Vitals>(&oid)
            .filter(|v| !v.dead)
            .map(|v| v.cur_hp)
        else {
            continue;
        };
        damage_self(world, oid, f64::from(damage).min(cur_hp - 1.0));
        send_sm_to_player(
            world,
            oid,
            sm_ids::YOU_RECEIVED_S1_FALLING_DAMAGE,
            &[SmParam::Int(damage)],
        );
    }
}

/// Falling and drowning damage goes straight to HP: CP does not absorb it.
pub(super) fn damage_self(world: &mut World, oid: i32, amount: f64) {
    crate::game_loop::combat::player_receive_damage_ex(
        world,
        oid,
        oid,
        amount,
        crate::game_loop::combat::DamageHit {
            direct_to_hp: true,
            ..Default::default()
        },
    );
    crate::game_loop::combat::send_damage_message(
        world,
        oid,
        oid,
        amount.to_i32(),
        crate::game_loop::combat::DamageHit::default(),
    );
}
