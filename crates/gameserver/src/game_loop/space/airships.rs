use crate::game_loop::helpers;
use crate::game_loop::net::broadcast;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::boats::{self, riders};
use crate::game_loop::space::position::{maybe_position, set_position};
use crate::game_loop::world::World;
use bevy_ecs::component::Component;
use commons::number::ToNumber;
use data::model::Player;
use data::model::boat::InVehicle;
use data::model::components::space::{Position, RegionCell};
use data::model::region::region_of;
use data::model::ticks::ms_to_ticks;
use network::server_packets::{self as sp, sm_ids};

const MOVE_SPEED: i32 = 280;
const ROTATION_SPEED: i32 = 2000;
const PATH_MOVE_SPEED: i32 = 350;
const PATH_ROTATION_SPEED: i32 = 4000;
const NPC_SHOUT: i32 = 23;

/// With `speed` 0 the point is a jump, facing `heading`; on a point flown to,
/// `heading` is the rotation speed.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PathPoint {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub speed: i32,
    pub heading: i32,
}

const fn p(x: i32, y: i32, z: i32) -> PathPoint {
    PathPoint {
        x,
        y,
        z,
        speed: PATH_MOVE_SPEED,
        heading: PATH_ROTATION_SPEED,
    }
}

const fn jump(x: i32, y: i32, z: i32, heading: i32) -> PathPoint {
    PathPoint {
        x,
        y,
        z,
        speed: 0,
        heading,
    }
}

#[derive(Component, Debug, Clone, Default)]
pub(crate) struct AirShip {
    /// 0 in flight.
    pub dock_id: i32,
    pub oust: (i32, i32, i32),
    pub path: Option<&'static [PathPoint]>,
    pub run_state: usize,
    /// Speed before the empty-tank penalty.
    pub speed: i32,
    pub rotation: i32,
    /// The flight in progress; `move_seq` names it, so that a retargeted ship
    /// ignores the old arrival.
    pub moving_to: Option<(i32, i32, i32)>,
    pub from: (i32, i32, i32),
    pub start_tick: u64,
    pub travel_ticks: u64,
    pub move_seq: u32,
    /// Mid-jump: riders teleported with the ship stay aboard.
    pub teleporting: bool,
    pub cycle: Option<u8>,
    /// The owning clan or player; 0 for the scheduled ship.
    pub owner_id: i32,
    pub helm_id: i32,
    pub captain: i32,
    pub fuel: i32,
    pub max_fuel: i32,
    /// One bit per `clan_airships::DOCKS` zone the ship is in.
    pub zones: u8,
}

impl AirShip {
    pub(crate) fn is_controllable(&self) -> bool {
        self.owner_id != 0
    }

    pub(crate) fn move_speed(&self) -> f64 {
        let speed = f64::from(self.speed);
        if self.is_controllable() && self.dock_id == 0 && self.fuel <= 0 {
            speed * 0.05
        } else {
            speed
        }
    }
}

pub(crate) const CONTROLLERS: [i32; 2] = [32607, 32609];
const GLUDIO_DOCK_ID: i32 = 10;
const GRACIA_DOCK_ID: i32 = 11;
const OUST_GLUDIO: (i32, i32, i32) = (-149_379, 255_246, -80);
const OUST_GRACIA: (i32, i32, i32) = (-186_563, 243_590, 2608);
const GLUDIO_TO_WARPGATE: &[PathPoint] = &[
    p(-151_202, 252_556, 231),
    p(-160_403, 256_144, 222),
    jump(-167_874, 256_731, -509, 41035),
];
const WARPGATE_TO_GRACIA: &[PathPoint] = &[
    p(-169_763, 254_815, 282),
    p(-171_822, 250_061, 425),
    p(-172_595, 247_737, 398),
    p(-174_538, 246_185, 39),
    p(-179_440, 243_651, 1337),
    p(-182_365, 245_266, 2739),
    p(-185_128, 245_268, 2694),
    p(-186_914, 244_746, 2694),
];
const GRACIA_TO_WARPGATE: &[PathPoint] = &[
    p(-187_801, 244_997, 2672),
    p(-188_520, 245_932, 2465),
    p(-189_932, 245_243, 1682),
    p(-191_192, 242_969, 1523),
    p(-190_408, 239_088, 1706),
    p(-187_475, 237_113, 2768),
    p(-184_673, 238_433, 2802),
    p(-184_524, 241_119, 2816),
    p(-182_129, 243_385, 2733),
    p(-179_440, 243_651, 1337),
    p(-174_538, 246_185, 39),
    p(-172_595, 247_737, 398),
    p(-171_822, 250_061, 425),
    p(-169_763, 254_815, 282),
    p(-168_067, 256_626, 343),
    jump(-157_261, 255_664, 221, 64781),
];
const WARPGATE_TO_GLUDIO: &[PathPoint] = &[
    p(-153_414, 255_385, 221),
    p(-149_548, 258_172, 221),
    p(-146_884, 257_097, 221),
    p(-146_672, 254_239, 221),
    p(-147_855, 252_712, 206),
    p(-149_378, 252_552, 198),
];
const ARRIVED_FOR_ADEN: i32 = 1_800_220;
const DEPARTED_FOR_ADEN: i32 = 1_800_221;
const ARRIVED_FOR_GRACIA: i32 = 1_800_222;
const DEPARTED_FOR_GRACIA: i32 = 1_800_223;

pub(crate) fn spawn_gludio_gracia(world: &mut World) -> i32 {
    let ship = new_ship(world, (-149_378, 252_552, 198), 33837);
    if let Some(a) = world.objects.get_component_mut::<AirShip>(&ship) {
        a.oust = OUST_GLUDIO;
        a.dock_id = GLUDIO_DOCK_ID;
        a.cycle = Some(0);
    }
    show(world, ship);
    run_engine(world, ship, 60_000);
    ship
}

pub(crate) fn run_schedule(world: &mut World, ship: i32) {
    let Some(cycle) = world
        .objects
        .get_component::<AirShip>(&ship)
        .and_then(|a| a.cycle)
    else {
        return;
    };
    let set = |world: &mut World, f: &dyn Fn(&mut AirShip)| {
        if let Some(a) = world.objects.get_component_mut::<AirShip>(&ship) {
            f(a);
        }
    };
    match cycle {
        0 => {
            shout_at_dock(world, ship, DEPARTED_FOR_GRACIA);
            set(world, &|a| a.dock_id = 0);
            execute_path(world, ship, GLUDIO_TO_WARPGATE);
        }
        1 => {
            set(world, &|a| a.oust = OUST_GRACIA);
            run_engine(world, ship, 5000);
        }
        2 => execute_path(world, ship, WARPGATE_TO_GRACIA),
        3 => {
            shout_at_dock(world, ship, ARRIVED_FOR_ADEN);
            set(world, &|a| a.dock_id = GRACIA_DOCK_ID);
            oust_players(world, ship);
            run_engine(world, ship, 60_000);
        }
        4 => {
            shout_at_dock(world, ship, DEPARTED_FOR_ADEN);
            set(world, &|a| a.dock_id = 0);
            execute_path(world, ship, GRACIA_TO_WARPGATE);
        }
        5 => {
            set(world, &|a| a.oust = OUST_GLUDIO);
            run_engine(world, ship, 5000);
        }
        6 => execute_path(world, ship, WARPGATE_TO_GLUDIO),
        _ => {
            shout_at_dock(world, ship, ARRIVED_FOR_GRACIA);
            set(world, &|a| a.dock_id = GLUDIO_DOCK_ID);
            oust_players(world, ship);
            run_engine(world, ship, 60_000);
        }
    }
    set(world, &|a| a.cycle = Some((cycle + 1) % 8));
}

fn shout_at_dock(world: &World, ship: i32, npc_string: i32) {
    let Some(at) = maybe_position(world, ship) else {
        return;
    };
    let Some(device) = world
        .npcs_visible_from(region_of(at.x, at.y, at.z))
        .into_iter()
        .find(|&oid| {
            crate::game_loop::npc::npc_template(world, oid)
                .is_some_and(|t| CONTROLLERS.contains(&t.id))
                && maybe_position(world, oid).is_some_and(|d| {
                    crate::game_loop::space::distance::dist3d_xyz(d.x, d.y, d.z, at.x, at.y, at.z)
                        <= 600.0
                })
        })
    else {
        return;
    };
    crate::game_loop::npc::say::npc_say_typed(world, device, NPC_SHOUT, npc_string);
}

pub(crate) fn board_from_device(world: &mut World, player: i32) {
    if refuse_boarding(world, player) {
        return;
    }
    let Some(region) = crate::game_loop::space::position::region_cell_of(world, player) else {
        return;
    };
    let ship = boats::seen_from(world, &world.air_ships, region)
        .into_iter()
        .find(|oid| {
            world
                .objects
                .get_component::<AirShip>(oid)
                .is_some_and(|a| a.cycle.is_some() && a.dock_id > 0)
        });
    if let Some(ship) = ship {
        add_passenger(world, player, ship);
    }
}

pub(crate) fn refuse_boarding(world: &World, player: i32) -> bool {
    let Some(sm) = boarding_refusal(world, player) else {
        return false;
    };
    helpers::send_sm_bare_to_player(world, player, sm);
    true
}

fn boarding_refusal(world: &World, player: i32) -> Option<i16> {
    let p = world.objects.get_component::<Player>(&player)?;
    if p.transform_id != 0 {
        return Some(sm_ids::YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_TRANSFORMED);
    }
    if crate::game_loop::skills::abnormal::is_blocked_from_actions(world, player)
        && crate::game_loop::skills::abnormal::has_abnormal_type(world, player, "PARALYZE")
    {
        return Some(sm_ids::YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_PETRIFIED);
    }
    if helpers::is_dead(world, player) || helpers::is_fake_death(world, player) {
        return Some(sm_ids::YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_DEAD);
    }
    if crate::game_loop::activities::fishing::is_fishing(world, player) {
        return Some(sm_ids::YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_FISHING);
    }
    if crate::game_loop::combat::has_attack_stance(world, player) {
        return Some(sm_ids::YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_IN_BATTLE);
    }
    if crate::game_loop::combat::duel::is_in_duel(world, player) {
        return Some(sm_ids::YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_IN_A_DUEL);
    }
    if crate::game_loop::character::sit_stand::is_sitting(world, player) {
        return Some(sm_ids::YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_SITTING);
    }
    if world
        .objects
        .has_component::<data::model::components::combat::Casting>(&player)
    {
        return Some(sm_ids::YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_CASTING);
    }
    if p.cursed_weapon_equipped_id != 0 {
        return Some(sm_ids::YOU_CANNOT_BOARD_AN_AIRSHIP_WHEN_A_CURSED_WEAPON_IS_EQUIPPED);
    }
    if crate::game_loop::npc::teleporter::has_combat_flag(world, player) {
        return Some(sm_ids::YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_HOLDING_A_FLAG);
    }
    let summoned = crate::game_loop::servitor::pet::pet_of(world, player).is_some()
        || !crate::game_loop::servitor::servitors_of(world, player).is_empty();
    if summoned || p.is_mounted() {
        return Some(sm_ids::YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_A_PET_OR_A_SERVITOR_IS_SUMMONED);
    }
    None
}

pub(crate) fn new_ship(world: &mut World, (x, y, z): (i32, i32, i32), heading: i32) -> i32 {
    let oid = world.next_npc_object_id;
    world.next_npc_object_id += 1;
    world.objects.spawn(
        oid,
        (
            AirShip {
                speed: MOVE_SPEED,
                rotation: ROTATION_SPEED,
                ..Default::default()
            },
            Position { x, y, z, heading },
            RegionCell(region_of(x, y, z)),
        ),
    );
    world.air_ships.push(oid);
    oid
}

pub(crate) fn show(world: &mut World, ship: i32) {
    let Some(at) = maybe_position(world, ship) else {
        return;
    };
    broadcast::broadcast_near_region(world, region_of(at.x, at.y, at.z), &info(world, ship));
    apply_zones(world, ship);
}

pub(crate) fn is_teleporting(world: &World, ship: i32) -> bool {
    world.comp_is::<AirShip>(ship, |a| a.teleporting)
}

pub(crate) fn is_air_ship(world: &World, oid: i32) -> bool {
    world.objects.has_component::<AirShip>(&oid)
}

pub(crate) fn in_air_ship(world: &World, player: i32) -> bool {
    ship_of(world, player).is_some()
}

pub(crate) fn ship_of(world: &World, player: i32) -> Option<i32> {
    boats::vehicle_of(world, player).filter(|&v| is_air_ship(world, v))
}

pub(crate) fn helm_ship(world: &World, player: i32, oid: i32) -> Option<i32> {
    let ship = ship_of(world, player)?;
    world
        .objects
        .get_component::<AirShip>(&ship)
        .is_some_and(|a| a.helm_id != 0 && a.helm_id == oid)
        .then_some(ship)
}

pub(crate) fn captain_of(world: &World, ship: i32) -> Option<i32> {
    let captain = world.objects.get_component::<AirShip>(&ship)?.captain;
    (captain != 0).then_some(captain)
}

pub(crate) fn info(world: &World, ship: i32) -> Vec<u8> {
    let (x, y, z, heading) = world
        .objects
        .get_component::<Position>(&ship)
        .map_or((0, 0, 0, 0), |p| (p.x, p.y, p.z, p.heading));
    let a = world.objects.get_component::<AirShip>(&ship);
    sp::ex_air_ship_info(
        ship,
        (x, y, z),
        heading,
        a.map_or(0, |a| a.captain),
        a.map_or(f64::from(MOVE_SPEED), AirShip::move_speed)
            .to_i32(),
        a.map_or(ROTATION_SPEED, |a| a.rotation),
        a.map_or(0, |a| a.helm_id),
        a.map_or((0, 0), |a| (a.fuel, a.max_fuel)),
    )
}

pub(crate) fn broadcast_info(world: &World, ship: i32) {
    if let Some(at) = maybe_position(world, ship) {
        broadcast::broadcast_near_region(world, region_of(at.x, at.y, at.z), &info(world, ship));
    }
}

pub(crate) fn description(world: &World, ship: i32) -> Vec<Vec<u8>> {
    let mut out = vec![info(world, ship)];
    if let (Some(to), Some(from)) = (
        world
            .objects
            .get_component::<AirShip>(&ship)
            .and_then(|a| a.moving_to),
        current_position(world, ship),
    ) {
        out.push(sp::ex_move_to_location_air_ship(ship, to, from));
    }
    out
}

pub(crate) fn rider_packet(world: &World, player: i32) -> Option<Vec<u8>> {
    let v = world.objects.get_component::<InVehicle>(&player)?;
    if crate::game_loop::space::shuttles::is_shuttle(world, v.boat_object_id) {
        return None;
    }
    Some(if is_air_ship(world, v.boat_object_id) {
        sp::ex_get_on_air_ship(player, v.boat_object_id, v.seat())
    } else {
        sp::get_on_vehicle(player, v.boat_object_id, v.seat())
    })
}

fn run_engine(world: &mut World, ship: i32, ms: u64) {
    if world
        .objects
        .get_component::<AirShip>(&ship)
        .is_some_and(|a| a.cycle.is_some())
    {
        world.scheduler.schedule(
            world.tick + ms_to_ticks(ms),
            ScheduledTask::AirShipEngine { ship },
        );
    }
}

pub(crate) fn execute_path(world: &mut World, ship: i32, path: &'static [PathPoint]) {
    if let Some(a) = world.objects.get_component_mut::<AirShip>(&ship) {
        a.path = Some(path);
        a.run_state = 0;
        if let Some(first) = path.first() {
            take_point_speeds(a, first);
        }
    }
    if let Some(&first) = path.first() {
        fly_to(world, ship, (first.x, first.y, first.z));
    }
}

fn take_point_speeds(a: &mut AirShip, point: &PathPoint) {
    if point.speed > 0 {
        a.speed = point.speed;
        if point.heading > 0 {
            a.rotation = point.heading;
        }
    }
}

pub(crate) fn is_moving(world: &World, ship: i32) -> bool {
    world.comp_is::<AirShip>(ship, |a| a.moving_to.is_some())
}

pub(crate) fn current_position(world: &World, ship: i32) -> Option<(i32, i32, i32)> {
    let pos = maybe_position(world, ship)?;
    let Some(a) = world.objects.get_component::<AirShip>(&ship) else {
        return Some((pos.x, pos.y, pos.z));
    };
    Some(match a.moving_to {
        Some(to) => along(a, to, world.tick),
        None => (pos.x, pos.y, pos.z),
    })
}

fn along(a: &AirShip, to: (i32, i32, i32), tick: u64) -> (i32, i32, i32) {
    let t = if a.travel_ticks == 0 {
        1.0
    } else {
        (tick.saturating_sub(a.start_tick).to_f64() / a.travel_ticks.to_f64()).min(1.0)
    };
    let lerp = |from: i32, to: i32| from + (f64::from(to - from) * t).round().to_i32();
    (
        lerp(a.from.0, to.0),
        lerp(a.from.1, to.1),
        lerp(a.from.2, to.2),
    )
}

pub(crate) fn fly_to(world: &mut World, ship: i32, to: (i32, i32, i32)) {
    let Some(from) = current_position(world, ship) else {
        return;
    };
    place(world, ship, from);
    let dist =
        crate::game_loop::space::distance::dist3d_xyz(from.0, from.1, from.2, to.0, to.1, to.2);
    if crate::game_loop::space::distance::distance_2d_xy(from.0, from.1, to.0, to.1) > 1.0
        && let Some(p) = world.objects.get_component_mut::<Position>(&ship)
    {
        p.heading = data::model::movement::calculate_heading(
            f64::from(to.0 - from.0),
            f64::from(to.1 - from.1),
        );
    }
    let tick = world.tick;
    let Some(seq) = world.objects.get_component_mut::<AirShip>(&ship).map(|a| {
        a.from = from;
        a.moving_to = Some(to);
        a.start_tick = tick;
        a.travel_ticks = travel_ticks(a, dist);
        a.move_seq += 1;
        a.move_seq
    }) else {
        return;
    };
    let travel = world
        .objects
        .get_component::<AirShip>(&ship)
        .map_or(1, |a| a.travel_ticks);
    let pkt = sp::ex_move_to_location_air_ship(ship, to, from);
    broadcast::broadcast_near_region(world, region_of(from.0, from.1, from.2), &pkt);
    world
        .scheduler
        .schedule(tick + travel, ScheduledTask::AirShipArrive { ship, seq });
    schedule_zone_edge(world, ship);
}

fn travel_ticks(a: &AirShip, dist: f64) -> u64 {
    let travel_ms = dist / a.move_speed().max(0.01) * 1000.0;
    ms_to_ticks(travel_ms.max(100.0).to_i64()).max(1)
}

/// Call when the speed may have changed mid-flight (fuel, dock zone), so the
/// rest is flown at the new speed. Sends nothing.
pub(crate) fn retime(world: &mut World, ship: i32) {
    if !is_moving(world, ship) {
        return;
    }
    let Some(from) = current_position(world, ship) else {
        return;
    };
    place(world, ship, from);
    let tick = world.tick;
    let Some((seq, travel)) = world
        .objects
        .get_component_mut::<AirShip>(&ship)
        .and_then(|a| {
            let to = a.moving_to?;
            let dist = crate::game_loop::space::distance::dist3d_xyz(
                from.0, from.1, from.2, to.0, to.1, to.2,
            );
            a.from = from;
            a.start_tick = tick;
            a.travel_ticks = travel_ticks(a, dist);
            a.move_seq += 1;
            Some((a.move_seq, a.travel_ticks))
        })
    else {
        return;
    };
    world
        .scheduler
        .schedule(tick + travel, ScheduledTask::AirShipArrive { ship, seq });
    schedule_zone_edge(world, ship);
}

pub(crate) fn stop(world: &mut World, ship: i32) {
    let Some(at) = current_position(world, ship) else {
        return;
    };
    let was_moving = world
        .objects
        .get_component_mut::<AirShip>(&ship)
        .is_some_and(|a| {
            a.move_seq += 1;
            a.moving_to.take().is_some()
        });
    place(world, ship, at);
    if was_moving {
        broadcast_stop(world, ship, at);
    }
    apply_zones(world, ship);
}

fn broadcast_stop(world: &World, ship: i32, at: (i32, i32, i32)) {
    let heading = world.comp_or(ship, 0, |p: &Position| p.heading);
    broadcast::broadcast_near_region(
        world,
        region_of(at.0, at.1, at.2),
        &sp::ex_stop_move_air_ship(ship, at, heading),
    );
}

pub(crate) fn handle_arrive(world: &mut World, ship: i32, seq: u32) {
    let Some(to) = world
        .objects
        .get_component_mut::<AirShip>(&ship)
        .filter(|a| a.move_seq == seq)
        .and_then(|a| a.moving_to.take())
    else {
        return;
    };
    place(world, ship, to);
    apply_zones(world, ship);
    next_route_point(world, ship);
}

fn place(world: &mut World, ship: i32, to: (i32, i32, i32)) {
    boats::place_vehicle(world, ship, to, description);
    boats::carry_riders(world, ship, to);
}

fn next_route_point(world: &mut World, ship: i32) {
    let next = world
        .objects
        .get_component_mut::<AirShip>(&ship)
        .and_then(|a| {
            let path = a.path?;
            a.run_state += 1;
            let point = path.get(a.run_state).copied();
            if point.is_none_or(|p| p.speed == 0) {
                a.path = None;
            }
            if let Some(p) = point.filter(|p| p.speed > 0) {
                take_point_speeds(a, &p);
            }
            point
        });
    match next {
        Some(point) if point.speed > 0 => {
            fly_to(world, ship, (point.x, point.y, point.z));
            return;
        }
        Some(point) => teleport(world, ship, point),
        None => {}
    }
    run_engine(world, ship, 10);
}

fn teleport(world: &mut World, ship: i32, to: PathPoint) {
    let Some(from) = maybe_position(world, ship) else {
        return;
    };
    let riders = riders(world, ship);
    set_teleporting(world, ship, true);
    for &rider in &riders {
        crate::game_loop::death::teleport_player(world, rider, to.x, to.y, to.z);
    }
    set_teleporting(world, ship, false);
    broadcast::broadcast_near_region(
        world,
        region_of(from.x, from.y, from.z),
        &sp::delete_object(ship),
    );
    place(world, ship, (to.x, to.y, to.z));
    if let Some(p) = world.objects.get_component_mut::<Position>(&ship) {
        p.heading = to.heading;
    }
    broadcast::broadcast_near_region(world, region_of(to.x, to.y, to.z), &info(world, ship));
    for rider in riders {
        let seat = seat_of(world, rider);
        broadcast::broadcast_including_self(
            world,
            rider,
            &sp::ex_get_on_air_ship(rider, ship, seat),
        );
    }
    apply_zones(world, ship);
}

fn set_teleporting(world: &mut World, ship: i32, on: bool) {
    world.comp_edit(ship, |a: &mut AirShip| a.teleporting = on);
}

pub(super) fn seat_of(world: &World, player: i32) -> (i32, i32, i32) {
    world.comp_or(player, (0, 0, 0), InVehicle::seat)
}

pub(crate) fn add_passenger(world: &mut World, player: i32, ship: i32) {
    if world.objects.has_component::<InVehicle>(&player) {
        return;
    }
    let Some(at) = current_position(world, ship) else {
        return;
    };
    world.objects.add_components(
        &player,
        InVehicle {
            boat_object_id: ship,
            seat_x: 0,
            seat_y: 0,
            seat_z: 0,
        },
    );
    broadcast::broadcast_including_self(
        world,
        player,
        &sp::ex_get_on_air_ship(player, ship, (0, 0, 0)),
    );
    set_position(world, player, at);
    crate::game_loop::space::zones::revalidate_zone(world, player, true);
    world
        .objects
        .remove_component::<data::model::components::space::Movement>(&player);
}

fn relieve(world: &mut World, ship: i32, player: i32) -> Option<(i32, i32, i32)> {
    let ship = world.objects.get_component_mut::<AirShip>(&ship)?;
    if ship.captain == player {
        ship.captain = 0;
    }
    Some(ship.oust)
}

pub(crate) fn oust_player(world: &mut World, ship: i32, rider: i32) {
    let oust = relieve(world, ship, rider);
    let Some(oust) = oust else {
        return;
    };
    world.objects.remove_component::<InVehicle>(&rider);
    broadcast::broadcast_including_self(world, rider, &sp::ex_get_off_air_ship(rider, ship, oust));
    crate::game_loop::death::teleport_player(world, rider, oust.0, oust.1, oust.2);
}

fn oust_players(world: &mut World, ship: i32) {
    let aboard = riders(world, ship);
    for rider in aboard {
        oust_player(world, ship, rider);
    }
}

pub(crate) fn on_logout(world: &mut World, player: i32) {
    let Some(ship) = ship_of(world, player) else {
        return;
    };
    world.objects.remove_component::<InVehicle>(&player);
    let oust = relieve(world, ship, player);
    if let Some(oust) = oust {
        set_position(world, player, oust);
    }
}

pub(crate) fn delete_ship(world: &mut World, ship: i32) {
    if !is_air_ship(world, ship) {
        return;
    }
    let at = current_position(world, ship);
    let was_moving = world
        .objects
        .get_component_mut::<AirShip>(&ship)
        .is_some_and(|a| {
            a.move_seq += 1;
            a.path = None;
            a.moving_to.take().is_some()
        });
    if let Some(at) = at.filter(|_| was_moving) {
        place(world, ship, at);
        broadcast_stop(world, ship, at);
    }
    oust_players(world, ship);
    if let Some(at) = maybe_position(world, ship) {
        let region = region_of(at.x, at.y, at.z);
        if let Some(helm) = world
            .objects
            .get_component::<AirShip>(&ship)
            .map(|a| a.helm_id)
            .filter(|&h| h != 0)
        {
            broadcast::broadcast_near_region(world, region, &sp::delete_object(helm));
        }
        broadcast::broadcast_near_region(world, region, &sp::delete_object(ship));
    }
    leave_zones(world, ship);
    let a = world.objects.get_component::<AirShip>(&ship).cloned();
    world.air_ships.retain(|&s| s != ship);
    world.objects.despawn(&ship);
    if let Some(a) = a.filter(AirShip::is_controllable) {
        crate::game_loop::space::clan_airships::store(world, a.owner_id, a.fuel);
    }
}

fn zones_at(zones: &[Option<&data::zone_data::Zone>], (x, y, z): (i32, i32, i32)) -> u8 {
    zones
        .iter()
        .enumerate()
        .filter(|(_, zone)| zone.is_some_and(|zone| zone.contains(x, y, z)))
        .fold(0, |mask, (i, _)| mask | (1 << i))
}

fn dock_zones(world: &World) -> Vec<Option<&data::zone_data::Zone>> {
    crate::game_loop::space::clan_airships::DOCKS
        .iter()
        .map(|d| world.data.zone_data.by_id(d.zone_id))
        .collect()
}

fn apply_zones(world: &mut World, ship: i32) {
    let Some(a) = world.objects.get_component::<AirShip>(&ship) else {
        return;
    };
    if !a.is_controllable() {
        return;
    }
    let old = a.zones;
    let Some(at) = current_position(world, ship) else {
        return;
    };
    let new = zones_at(&dock_zones(world), at);
    set_zones(world, ship, old, new);
}

fn leave_zones(world: &mut World, ship: i32) {
    let Some(old) = world
        .objects
        .get_component::<AirShip>(&ship)
        .filter(|a| a.is_controllable())
        .map(|a| a.zones)
    else {
        return;
    };
    set_zones(world, ship, old, 0);
}

fn set_zones(world: &mut World, ship: i32, old: u8, new: u8) {
    if let Some(a) = world.objects.get_component_mut::<AirShip>(&ship) {
        a.zones = new;
    }
    for dock in 0..crate::game_loop::space::clan_airships::DOCKS.len() {
        let bit = 1 << dock;
        if old & bit != 0 && new & bit == 0 {
            crate::game_loop::space::clan_airships::on_exit_dock(world, dock, ship);
        }
    }
    for dock in 0..crate::game_loop::space::clan_airships::DOCKS.len() {
        let bit = 1 << dock;
        if old & bit == 0 && new & bit != 0 {
            crate::game_loop::space::clan_airships::on_enter_dock(world, dock, ship);
        }
    }
}

const ZONE_SAMPLE_TICKS: u64 = 5;

fn schedule_zone_edge(world: &mut World, ship: i32) {
    let Some(a) = world.objects.get_component::<AirShip>(&ship) else {
        return;
    };
    let Some(to) = a.moving_to.filter(|_| a.is_controllable()) else {
        return;
    };
    let zones = dock_zones(world);
    let end = a.start_tick + a.travel_ticks;
    let mut tick = world.tick;
    let edge = loop {
        tick += ZONE_SAMPLE_TICKS;
        if tick >= end {
            break None;
        }
        if zones_at(&zones, along(a, to, tick)) != a.zones {
            break Some(tick);
        }
    };
    let seq = a.move_seq;
    if let Some(tick) = edge {
        world
            .scheduler
            .schedule(tick, ScheduledTask::AirShipZoneEdge { ship, seq });
    }
}

pub(crate) fn handle_zone_edge(world: &mut World, ship: i32, seq: u32) {
    if !world
        .objects
        .get_component::<AirShip>(&ship)
        .is_some_and(|a| a.move_seq == seq && a.moving_to.is_some())
    {
        return;
    }
    if let Some(at) = current_position(world, ship) {
        place(world, ship, at);
    }
    apply_zones(world, ship);
    if world
        .objects
        .get_component::<AirShip>(&ship)
        .is_some_and(|a| a.move_seq == seq)
    {
        schedule_zone_edge(world, ship);
    }
}

pub(crate) fn handle_move_in_air_ship(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, (ship, to, from))) =
        helpers::player_and_fields::<boats::DeckWalk>(world, client_id, body)
    else {
        return;
    };
    let heading = world
        .objects
        .get_component::<Position>(&player)
        .map_or(0, |p| p.heading);
    if to == from {
        let seat = seat_of(world, player);
        helpers::send_to_player(
            world,
            player,
            sp::stop_move_in_vehicle(player, ship, seat, heading),
        );
        return;
    }
    let aboard = ship_of(world, player) == Some(ship);
    if crate::game_loop::space::boats::deck_walk_refused(world, player) || !aboard {
        helpers::send_action_failed(world, client_id);
        return;
    }
    if let Some(v) = world.objects.get_component_mut::<InVehicle>(&player) {
        (v.seat_x, v.seat_y, v.seat_z) = to;
    }
    broadcast::broadcast_including_self(
        world,
        player,
        &sp::ex_move_to_location_in_air_ship(player, ship, to, heading),
    );
}
