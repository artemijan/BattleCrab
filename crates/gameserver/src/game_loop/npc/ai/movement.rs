use super::clear_aggro;
use super::stop_npc;
use crate::game_loop::combat;
use crate::game_loop::helpers::instance_of;
use crate::game_loop::net::broadcast;
use crate::game_loop::npc::minions;
use crate::game_loop::npc::walkers::WalkState;
use crate::game_loop::skills::abnormal;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::space::position::region_cell_of;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::space::Movement;
use data::model::components::space::Position;
use data::model::components::stats::Speeds;
use data::model::components::stats::Vitals;
use data::model::movement::MoveData;
use data::model::npc::NpcAi;
use network::server_packets;
/// The leashed mob keeps its gait, `MoveTo` keeps the think from scanning on
/// the way home, and a hit re-aggroes it. HP/MP are restored once, when the
/// leash fires. Returns whether the leash fired.
pub(super) fn npc_leash_return_home(world: &mut World, npc_oid: i32) -> bool {
    let Some(spawn) = leash_home_point(world, npc_oid) else {
        return false;
    };
    leash_send_home(world, npc_oid, spawn);
    // The escort walks to the leader's spawn point, not each minion's own.
    for minion_oid in minions::live_pack(world, npc_oid) {
        leash_send_home(world, minion_oid, spawn);
    }
    true
}

fn leash_home_point(world: &World, npc_oid: i32) -> Option<(i32, i32, i32)> {
    let npc = world
        .objects
        .get_component::<data::model::npc::Npc>(&npc_oid)?;
    let spawn = npc.spawn_loc;
    let chase_range = npc.chase_range;
    let t = npc.template(&world.data)?;
    if !t.is_monster() || t.type_name == "GrandBoss" {
        return None;
    }
    let is_raid = t.is_raid();
    // A route walker's home is wherever its route has it; a minion has no spawn
    // and comes home with its leader.
    if world.objects.has_component::<WalkState>(&npc_oid)
        || world.objects.has_component::<minions::MinionOf>(&npc_oid)
    {
        return None;
    }
    if is_raid && !world.cfg.npc.aggro_distance_check_raids {
        return None;
    }
    if instance_of(world, npc_oid) != 0 && !world.cfg.npc.aggro_distance_check_instances {
        return None;
    }
    let range = f64::from(if chase_range > 0 {
        chase_range.max(world.cfg.npc.max_drift_range)
    } else if is_raid {
        world.cfg.npc.aggro_distance_check_raid_range
    } else {
        world.cfg.npc.aggro_distance_check_range
    });
    let pos = world.objects.get_component::<Position>(&npc_oid)?;
    let dist_sq = f64::from(spawn.0 - pos.x).powi(2) + f64::from(spawn.1 - pos.y).powi(2);
    (dist_sq > range * range).then_some(spawn)
}

fn leash_send_home(world: &mut World, npc_oid: i32, spawn: (i32, i32, i32)) {
    if world.cfg.npc.aggro_distance_check_restore_life
        && let Some(v) = world.objects.get_component_mut::<Vitals>(&npc_oid)
    {
        v.cur_hp = f64::from(v.max_hp);
        v.cur_mp = f64::from(v.max_mp);
    }
    combat::abort_attack(world, npc_oid);
    clear_aggro(world, npc_oid);
    super::set_move_to_intention(world, npc_oid, spawn.0, spawn.1, spawn.2);
}

/// A chase goes through the same geodata clamp and path search as any walk, or
/// mobs glide through tower floors. `MoveToPawn` is sent only when the move is
/// not on a geodata route.
pub(crate) fn chase(world: &mut World, npc_oid: i32, target_oid: i32, reach: f64) {
    let Some(mover) = combat::combatant(world, npc_oid) else {
        return;
    };
    let Some(target) = combat::combatant(world, target_oid) else {
        return;
    };
    let offset = reach.to_i32().max(10);
    let pawn = PawnRef {
        target_oid,
        offset,
        target_pos: (target.x, target.y, target.z),
    };
    let Some((dest_x, dest_y, dest_z, _heading)) =
        combat::pawn_destination(&mover, &target, f64::from(offset))
    else {
        chase_arrived_in_place(world, npc_oid, &pawn);
        return;
    };
    npc_geo_move(world, npc_oid, (dest_x, dest_y, dest_z), Some(pawn));
}

/// A target already inside the offset counts as arrived at once, but the move
/// is still announced.
fn chase_arrived_in_place(world: &mut World, npc_oid: i32, pawn: &PawnRef) {
    if abnormal::is_movement_disabled(world, npc_oid) {
        return;
    }
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
        ai.target = pawn.target_oid;
        ai.pawn_offset = pawn.offset;
    }
    let speed = world
        .objects
        .get_component::<Speeds>(&npc_oid)
        .map_or(0.0, Speeds::move_speed);
    if speed <= 0.0 {
        return;
    }
    super::on_npc_arrived_in_place(world, npc_oid);
    let on_route = world
        .objects
        .get_component::<Movement>(&npc_oid)
        .is_some_and(Movement::has_next_point);
    if on_route {
        crate::game_loop::space::visibility::broadcast_move_to_location(world, npc_oid);
        if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
            ai.pawn_offset = 0;
        }
        return;
    }
    let (Some(pos), Some(region)) = (
        maybe_position(world, npc_oid),
        region_cell_of(world, npc_oid),
    ) else {
        return;
    };
    broadcast_move_to_pawn(world, npc_oid, region, (pos.x, pos.y, pos.z), pawn);
}

struct PawnRef {
    target_oid: i32,
    offset: i32,
    target_pos: (i32, i32, i32),
}

pub(crate) fn walk_if_clear(world: &mut World, npc_oid: i32, from: &Position, x: i32, y: i32) {
    let z = from.z;
    if world
        .geo_of(npc_oid)
        .can_move_to_target(from.x, from.y, z, x, y, z)
    {
        move_npc_to(world, npc_oid, x, y, z);
    }
}

pub(crate) fn move_npc_to(world: &mut World, npc_oid: i32, x: i32, y: i32, z: i32) {
    npc_geo_move(world, npc_oid, (x, y, z), None);
}

fn npc_geo_move(world: &mut World, npc_oid: i32, dest: (i32, i32, i32), pawn: Option<PawnRef>) {
    if abnormal::is_movement_disabled(world, npc_oid) {
        return;
    }
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
        if let Some(p) = &pawn {
            ai.target = p.target_oid;
        }
        ai.pawn_offset = pawn.as_ref().map_or(0, |p| p.offset);
    }
    let (speed, start, region) = {
        let Some(speed) = world
            .objects
            .get_component::<Speeds>(&npc_oid)
            .map(Speeds::move_speed)
        else {
            return;
        };
        let Some(pos) = maybe_position(world, npc_oid) else {
            return;
        };
        let Some(region) = region_cell_of(world, npc_oid) else {
            return;
        };
        (speed, (pos.x, pos.y, pos.z), region)
    };
    if speed <= 0.0 {
        return;
    }

    if pawn.is_none() {
        let (dx, dy) = (f64::from(dest.0 - start.0), f64::from(dest.1 - start.1));
        let vertical_only = dx == 0.0
            && dy == 0.0
            && dest.2 != start.2
            && crate::game_loop::npc::npc_is_flying(world, npc_oid);
        if !vertical_only && dx.hypot(dy) < 1.0 {
            super::on_npc_arrived_in_place(world, npc_oid);
            return;
        }
    }

    let (mut x, mut y, mut z) = dest;
    let in_water = npc_in_water(world, npc_oid, start);
    if in_water {
        let (dx, dy, dz) = (
            f64::from(x - start.0),
            f64::from(y - start.1),
            f64::from(z - start.2),
        );
        let distance = dx.hypot(dy);
        if distance > 700.0 {
            let divider = 700.0 / distance;
            x = start.0 + (divider * dx).to_i32();
            y = start.1 + (divider * dy).to_i32();
            z = start.2 + (divider * dz).to_i32();
        }
    }

    let (original_x, original_y, original_z) = (x, y, z);
    let original_distance = {
        let dx = f64::from(x - start.0);
        let dy = f64::from(y - start.1);
        (dx * dx + dy * dy).sqrt()
    };
    // A monster's chase is clamped even across a z gap over 100, or it glides
    // through floors. Flying and swimming NPCs and NPCs in regions without
    // active neighbours skip geodata; a `FriendlyNpc` skips the clamp and path
    // search.
    let template = crate::game_loop::npc::npc_template(world, npc_oid);
    let flying = crate::game_loop::npc::npc_is_flying(world, npc_oid);
    let friendly = template.is_some_and(|t| t.type_name == "FriendlyNpc");
    let monster = template.is_some_and(data::npc_data::NpcTemplate::is_monster);
    let attackable = template.is_some_and(data::npc_data::NpcTemplate::is_attackable_class);
    let neighbors_active =
        world.cfg.general.grids_always_on || super::region_active(world, npc_oid);
    let geo_block = !flying && !in_water && neighbors_active;
    let geodata = world.path_finding > 0 && geo_block && !friendly;
    // A re-path to the cell the current route already heads for is refused; any
    // other takes the walker off its route.
    if geodata && same_route_cell(world, npc_oid, (original_x, original_y)) {
        rebroadcast_route(world, npc_oid);
        return;
    }
    if geodata && original_distance <= 3000.0 && !(start.2 - z > 300 && original_distance < 300.0) {
        let (vx, vy, vz) = world
            .geo_of(npc_oid)
            .get_valid_location(start.0, start.1, start.2, x, y, z);
        x = vx;
        y = vy;
        // Unlike a player, an NPC takes the geodata's corrected z.
        z = vz;
    }

    let dx = f64::from(x - start.0);
    let dy = f64::from(y - start.1);
    let distance = (dx * dx + dy * dy).sqrt();

    // The dangerous-fall test uses the requested destination, since the move is
    // always clamped.
    let dangerous_fall = monster && (original_z - start.2).abs() > 100 && original_distance < 500.0;
    if geodata
        && ((original_distance - distance) > 15.0 || dangerous_fall)
        && !abnormal::is_control_blocked(world, npc_oid)
    {
        // One outstanding path request at a time, or the 1 s chase floods the
        // worker with duplicates.
        if world
            .objects
            .has_component::<data::model::components::space::PathWait>(&npc_oid)
        {
            return;
        }
        let seq = world.next_path_seq();
        world
            .objects
            .add_components(&npc_oid, data::model::components::space::PathWait { seq });
        let _ = world.path.send(geo::worker::PathRequest {
            seq,
            client_id: 0,
            object_id: npc_oid,
            from: start,
            to: (original_x, original_y, original_z),
            playable: false,
            attackable,
            instance: crate::game_loop::helpers::instance_of(world, npc_oid),
        });
        return;
    }

    if distance < 1.0 {
        if geo_block
            && (world.path_finding > 0 || crate::game_loop::helpers::is_playable(world, npc_oid))
        {
            npc_move_goes_idle(world, npc_oid);
        }
        return;
    }
    begin_npc_move(
        world,
        npc_oid,
        start,
        (x, y, z),
        speed,
        flying || in_water,
        pawn,
        region,
    );
}

fn same_route_cell(world: &mut World, npc_oid: i32, (x, y): (i32, i32)) -> bool {
    let gtx = world.geo.get_geo_x(x);
    let gty = world.geo.get_geo_y(y);
    let Some(Movement(m)) = world.objects.get_component_mut::<Movement>(&npc_oid) else {
        return false;
    };
    let Some(gp) = m.geo_path.as_ref().filter(|gp| gp.has_next()) else {
        return false;
    };
    if gp.gtx == gtx && gp.gty == gty {
        return true;
    }
    m.geo_path = None;
    false
}

fn rebroadcast_route(world: &mut World, npc_oid: i32) {
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
        ai.pawn_offset = 0;
    }
    let due = world
        .objects
        .get_component::<Movement>(&npc_oid)
        .is_some_and(|Movement(m)| match m.last_broadcast_tick {
            Some(last) => world.tick.saturating_sub(last) >= 10,
            None => world.tick != m.start_tick,
        });
    if !due {
        return;
    }
    crate::game_loop::space::visibility::broadcast_move_to_location(world, npc_oid);
    if let Some(Movement(m)) = world.objects.get_component_mut::<Movement>(&npc_oid) {
        m.last_broadcast_tick = Some(world.tick);
    }
}

fn npc_move_goes_idle(world: &mut World, npc_oid: i32) {
    if let Some(owner) = crate::game_loop::servitor::owner_of(world, npc_oid) {
        let target = world
            .objects
            .get_component::<NpcAi>(&npc_oid)
            .map_or(0, |ai| ai.target);
        if target != owner {
            crate::game_loop::servitor::summon_idle(world, npc_oid);
        }
        return;
    }
    super::follow::give_up(world, npc_oid);
    stop_npc(world, npc_oid);
}

fn npc_in_water(world: &World, npc_oid: i32, (x, y, z): (i32, i32, i32)) -> bool {
    world
        .objects
        .get_component::<data::model::components::space::NpcZoneCheck>(&npc_oid)
        .is_some_and(|c| c.in_water)
        && !world.data.zone_data.in_castle_zone(x, y, z)
}

#[allow(clippy::too_many_arguments)]
fn begin_npc_move(
    world: &mut World,
    npc_oid: i32,
    start: (i32, i32, i32),
    (x, y, z): (i32, i32, i32),
    speed: f64,
    floating: bool,
    pawn: Option<PawnRef>,
    region: data::model::region::RegionKey,
) {
    let dx = f64::from(x - start.0);
    let dy = f64::from(y - start.1);
    let distance = (dx * dx + dy * dy).sqrt();
    let travel = if floating {
        let dz = f64::from(z - start.2);
        (distance * distance + dz * dz).sqrt()
    } else {
        distance
    };
    let total_ticks = (10.0 * travel / speed).round().to_u64().max(1);
    let revalidate_ticks = (10.0 * travel / speed).to_u64();
    let heading = data::model::movement::calculate_heading(dx, dy);
    let start_tick = world.tick;
    if let Some(pos) = world.objects.get_component_mut::<Position>(&npc_oid) {
        pos.heading = heading;
    }
    world.objects.add_components(
        &npc_oid,
        Movement(MoveData {
            start_x: start.0,
            start_y: start.1,
            start_z: start.2,
            dest_x: x,
            dest_y: y,
            dest_z: z,
            start_tick,
            total_ticks,
            speed,
            geo_path: None,
            progress: None,
            // Only a `moveTo` broadcast stamps the move; a chase's direct
            // `MoveToPawn` does not.
            last_broadcast_tick: pawn.is_none().then_some(start_tick),
        }),
    );
    crate::game_loop::combat::arm_arrived_revalidate(world, npc_oid, revalidate_ticks);
    let Some(p) = pawn else {
        crate::game_loop::space::visibility::broadcast_move_to_location(world, npc_oid);
        return;
    };
    broadcast_move_to_pawn(world, npc_oid, region, start, &p);
}

fn broadcast_move_to_pawn(
    world: &World,
    npc_oid: i32,
    region: data::model::region::RegionKey,
    start: (i32, i32, i32),
    p: &PawnRef,
) {
    let pkt = server_packets::move_to_pawn(
        npc_oid,
        p.target_oid,
        p.offset,
        start.0,
        start.1,
        start.2,
        p.target_pos.0,
        p.target_pos.1,
        p.target_pos.2,
    );
    broadcast::broadcast_near_region_in(world, region, instance_of(world, npc_oid), &pkt);
}

pub(crate) fn npc_no_path_move(world: &mut World, npc_oid: i32, to: (i32, i32, i32)) {
    if abnormal::is_movement_disabled(world, npc_oid) {
        return;
    }
    let (Some(speed), Some(pos), Some(region)) = (
        world
            .objects
            .get_component::<Speeds>(&npc_oid)
            .map(Speeds::move_speed),
        maybe_position(world, npc_oid),
        region_cell_of(world, npc_oid),
    ) else {
        return;
    };
    if speed <= 0.0 {
        return;
    }
    let start = (pos.x, pos.y, pos.z);
    if f64::from(to.0 - start.0).hypot(f64::from(to.1 - start.1)) < 1.0 {
        return;
    }
    // The offset is never below 10 for a chase and zero for a plain walk.
    let pawn = world
        .objects
        .get_component::<NpcAi>(&npc_oid)
        .filter(|ai| ai.pawn_offset != 0 && ai.target != 0)
        .map(|ai| (ai.target, ai.pawn_offset))
        .and_then(|(target_oid, offset)| {
            maybe_position(world, target_oid).map(|t| PawnRef {
                target_oid,
                offset,
                target_pos: (t.x, t.y, t.z),
            })
        });
    begin_npc_move(world, npc_oid, start, to, speed, false, pawn, region);
}
