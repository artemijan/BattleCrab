use super::move_npc_to;
use super::target_reconsider_random;
use crate::game_loop::combat;
use crate::game_loop::helpers::hp_fraction;
use crate::game_loop::npc::minions::MinionOf;
use crate::game_loop::npc::minions::Minions;
use crate::game_loop::npc::npc_template;
use crate::game_loop::skills::abnormal;
use crate::game_loop::space::position::region_cell_of;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::space::Position;
use data::model::npc::AggroList;
use data::model::npc::NpcAi;
use data::npc_data::AiType;
pub(super) fn ai_type_of(world: &World, npc_oid: i32) -> AiType {
    npc_template(world, npc_oid).map_or(AiType::Fighter, |t| t.ai_type)
}

pub(in crate::game_loop::npc) fn movement_disabled(world: &World, npc_oid: i32) -> bool {
    abnormal::is_movement_disabled(world, npc_oid)
        || !npc_template(world, npc_oid).is_some_and(|t| t.can_move)
}

/// The think ends whenever a crowding neighbour was found, even if the chosen
/// spot was rejected.
pub(super) fn shuffle_off_a_stacked_mob(world: &mut World, npc_oid: i32, target_oid: i32) -> bool {
    if movement_disabled(world, npc_oid) || world.roll(100) > 3 {
        return false;
    }
    let (Some(me), Some(target)) = (
        combat::combatant(world, npc_oid),
        combat::combatant(world, target_oid),
    ) else {
        return false;
    };
    let collision = me.collision_radius;
    let combined = collision + target.collision_radius;

    if !crowded_on(world, npc_oid, target_oid, &me) {
        return false;
    }
    let (new_x, new_y) = shuffle_spot(world, &target, combined);
    let (dx, dy) = (f64::from(new_x - me.x), f64::from(new_y - me.y));
    if dx * dx + dy * dy > collision * collision {
        let new_z = me.z + 30;
        let (vx, vy, vz) = world
            .geo_of(npc_oid)
            .get_valid_location(me.x, me.y, me.z, new_x, new_y, new_z);
        move_npc_to(world, npc_oid, vx, vy, vz);
    }
    true
}

pub(super) fn crowded_on(
    world: &World,
    npc_oid: i32,
    target_oid: i32,
    me: &combat::Combatant,
) -> bool {
    let Some(region) = region_cell_of(world, npc_oid) else {
        return false;
    };
    let collision = me.collision_radius;
    world
        .npcs_visible_from(region)
        .into_iter()
        .filter(|&other| other != npc_oid && other != target_oid)
        .filter(|&other| !crate::game_loop::helpers::is_dead(world, other))
        .any(|other| {
            world
                .objects
                .get_component::<Position>(&other)
                .is_some_and(|p| {
                    let (dx, dy) = (f64::from(p.x - me.x), f64::from(p.y - me.y));
                    dx * dx + dy * dy <= collision * collision
                })
        })
}

pub(super) fn shuffle_spot(
    world: &mut World,
    target: &combat::Combatant,
    combined: f64,
) -> (i32, i32) {
    let (dx_step, step_y) = (
        combined.to_i32() + world.roll(40),
        combined.to_i32() + world.roll(40),
    );
    let (flip_x, flip_y) = (world.roll(2) == 0, world.roll(2) == 0);
    let new_x = if flip_x {
        target.x + dx_step
    } else {
        target.x - dx_step
    };
    let new_y = if flip_y {
        target.y + step_y
    } else {
        target.y - step_y
    };
    (new_x, new_y)
}

/// Returns `true` (think ends) whenever the mob is inside the trigger distance,
/// even if the retreat was not walkable.
pub(super) fn archer_backs_off(world: &mut World, npc_oid: i32, target_oid: i32) -> bool {
    if movement_disabled(world, npc_oid)
        || ai_type_of(world, npc_oid) != AiType::Archer
        || world.roll(100) >= 15
    {
        return false;
    }
    let (Some(me), Some(target)) = (
        combat::combatant(world, npc_oid),
        combat::combatant(world, target_oid),
    ) else {
        return false;
    };
    let combined = me.collision_radius + target.collision_radius;
    let (dx, dy) = (f64::from(target.x - me.x), f64::from(target.y - me.y));
    if dx * dx + dy * dy > (60.0 + combined) * (60.0 + combined) {
        return false;
    }

    retreat_from(world, npc_oid, &me, &target);
    true
}

pub(super) fn retreat_from(
    world: &mut World,
    npc_oid: i32,
    me: &combat::Combatant,
    target: &combat::Combatant,
) {
    let pos_x = if target.x < me.x {
        me.x + 300
    } else {
        me.x - 300
    };
    let pos_y = if target.y < me.y {
        me.y + 300
    } else {
        me.y - 300
    };
    let pos_z = me.z + 30;
    if world
        .geo_of(npc_oid)
        .can_move_to_target(me.x, me.y, me.z, pos_x, pos_y, pos_z)
    {
        super::set_move_to_intention(world, npc_oid, pos_x, pos_y, pos_z);
    }
}

pub(super) fn raid_target_chaos(world: &mut World, npc_oid: i32) -> bool {
    let Some(template) = npc_template(world, npc_oid) else {
        return false;
    };
    let (is_raid, is_grand) = (template.is_raid(), template.type_name == "GrandBoss");
    let is_minion = world.objects.has_component::<MinionOf>(&npc_oid);
    if !is_raid && !is_grand && !is_minion {
        return false;
    }

    let chaos_time = {
        let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) else {
            return false;
        };
        ai.chaos_time += 1;
        ai.chaos_time
    };
    let hp_fraction = hp_fraction(world, npc_oid).unwrap_or(1.0);

    let cfg = &world.cfg.npc;
    let change = if is_grand && chaos_time > cfg.grand_chaos_time {
        let chaos_rate = 100.0 - hp_fraction * 300.0;
        (chaos_rate <= 10.0 && world.roll(100) <= 10)
            || (chaos_rate > 10.0 && f64::from(world.roll(100)) <= chaos_rate)
    } else if is_raid && chaos_time > cfg.raid_chaos_time {
        let multiplier = if world
            .objects
            .get_component::<Minions>(&npc_oid)
            .is_some_and(|m| !m.0.is_empty())
        {
            200.0
        } else {
            100.0
        };
        f64::from(world.roll(100)) <= 100.0 - hp_fraction * multiplier
    } else if is_minion && chaos_time > cfg.minion_chaos_time {
        f64::from(world.roll(100)) <= 100.0 - hp_fraction * 200.0
    } else {
        return false;
    };
    if !change {
        return false;
    }

    // A random valid attacker, not the most hated one.
    let Some(new_target) = target_reconsider_random(world, npc_oid) else {
        return false;
    };
    // An NPC's target is its most hated entry, so the new pick must be made
    // dominant in the aggro list.
    let top = world
        .objects
        .get_component::<AggroList>(&npc_oid)
        .and_then(|a| {
            a.0.values()
                .map(|i| i.hate)
                .fold(None, |m: Option<f64>, h| Some(m.map_or(h, |m| m.max(h))))
        })
        .unwrap_or(0.0);
    if let Some(aggro) = world.objects.get_component_mut::<AggroList>(&npc_oid) {
        aggro.0.entry(new_target).or_default().hate = top + 1.0;
    }
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
        ai.chaos_time = 0;
    }
    true
}
