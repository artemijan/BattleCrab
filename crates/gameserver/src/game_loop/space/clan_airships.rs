//! Clan airships: `ControllableAirShip`, `AirShipManager`'s licences and
//! teleport lists, the four `AirShipController` docks of Gracia, the helm
//! (`AirshipAction`, `MoveToLocationAirShip`) and fuel (`RefuelAirship`,
//! `CanRefuelAirship`). Salvation's Java; Essence has none.
//!
//! A level 5 clan's leader buys an Airship Summon License (10 Energy Star
//! Stones, from Lekon) and registers it at a dock's controller. From then on
//! anyone with the clan's airship privilege can summon the ship there for 5
//! Energy Star Stones. It flies in empty, docks, and leaves by itself after
//! five minutes unless taken out. Anyone can board a docked ship. On board,
//! one rider at a time takes the helm and steers (`MoveToLocationAirShip`):
//! to a point, up, down, stop, or, docked, along one of the dock's
//! destination paths, which ends in a jump and costs fuel. A ship that enters
//! a dock zone with riders aboard lands: everyone watches the landing movie,
//! and a second later is set down at the dock and the ship is gone.
//!
//! The ship burns 10 fuel a minute, docked or not; with an empty tank it
//! flies at 5% speed. An empty ship away from a dock disappears within 10 s
//! (checked from its first minute). Energy Star Stones put fuel back.
//!
//! Java bugs fixed here (docs/PLAN_SALVATION.md):
//! - **F55** `AirShipManager.removeAirShip` writes the licence's fuel to the
//!   database *before* copying the ship's fuel into it, so the database
//!   always held the previous flight's fuel. The port stores the ship's.
//! - **F56** `AirShipController`'s "register" answers a missing licence with
//!   "you don't have enough Energy Star Stone": it reuses the summon line,
//!   item and all. The port names the licence.

use crate::game_loop::helpers;
use crate::game_loop::space::airships::{
    self, AirShip, PathPoint, add_passenger, current_position, is_moving, ship_of,
};
use crate::model::Player;
use crate::model::boat::InVehicle;
use crate::model::ticks::ms_to_ticks;
use crate::network::server_packets::{self as sp, SmParam, sm_ids};
use crate::scheduler::ScheduledTask;
use crate::world::World;

/// `ControllableAirShip`: `LOW_FUEL`, and `getNewAirShip`'s `setMaxFuel(600)`.
const LOW_FUEL: i32 = 40;
const MAX_FUEL: i32 = 600;
/// `AirShipController`: `LICENSE`, `STARSTONE`, `SUMMON_COST`,
/// `DEPART_INTERVAL`.
pub(crate) const LICENSE: i32 = 13559;
pub(crate) const STARSTONE: i32 = 13277;
const SUMMON_COST: i64 = 5;
const DEPART_INTERVAL_MS: u64 = 300_000;
/// `ClanAccess.ACCESS_AIRSHIP` (ordinal 10).
pub(crate) const ACCESS_AIRSHIP: i32 = 1 << 10;
/// `NpcStringId.THE_AIRSHIP_HAS_BEEN_SUMMONED_IT_WILL_AUTOMATICALLY_DEPART_IN_5_MINUTES`.
const SUMMONED: i32 = 1800219;
/// `ChatType.NPC_SHOUT`.
const NPC_SHOUT: i32 = 23;
/// `MoveToLocationAirShip`: `STEP`, and `World.GRACIA_MAX_X/MAX_Z/MIN_Z`.
const STEP: i32 = 300;
pub(crate) const GRACIA_MAX_X: i32 = -166168;
const GRACIA_MAX_Z: i32 = 6105;
const GRACIA_MIN_Z: i32 = -895;
/// The helm's seat on deck, and how close (squared) the steerer must stand.
const HELM_SEAT: (i32, i32, i32) = (0x16e, 0, 0x6b);
const HELM_REACH_SQ: i32 = 2500;

/// `VehiclePathPoint(x, y, z, moveSpeed, rotationSpeed)`; with speed 0 a
/// jump, facing `rotationSpeed`.
const fn pp(x: i32, y: i32, z: i32, speed: i32, rotation: i32) -> PathPoint {
    PathPoint {
        x,
        y,
        z,
        speed,
        heading: rotation,
    }
}

/// `VehiclePathPoint(x, y, z)`: 350, 4000.
const fn pp3(x: i32, y: i32, z: i32) -> PathPoint {
    pp(x, y, z, 350, 4000)
}

/// One `AirShipController` subclass.
pub(crate) struct DockDef {
    pub name: &'static str,
    pub npc_id: i32,
    pub zone_id: i32,
    /// `_locationId`, the teleport list's id.
    pub location_id: i32,
    pub spawn: (i32, i32, i32),
    pub oust: (i32, i32, i32),
    pub arrival: &'static [PathPoint],
    pub depart: &'static [PathPoint],
    pub teleports: &'static [&'static [PathPoint]],
    pub fuel: &'static [i32],
    /// The landing `Movie`'s client id.
    pub movie: i32,
}

const KEUCEREUS_N_OUT: [PathPoint; 2] = [
    pp(-183218, 239494, 1700, 280, 2000),
    pp(-181974, 235358, 1700, 280, 2000),
];
const KEUCEREUS_S_OUT: [PathPoint; 2] = [
    pp(-185312, 246544, 1700, 280, 2000),
    pp(-186900, 251699, 1700, 280, 2000),
];
const SOD_OUT: PathPoint = pp(-245245, 251040, 4359, 280, 2000);
const SOI_OUT: [PathPoint; 2] = [
    pp(-214422, 211396, 5000, 280, 2000),
    pp(-215877, 209709, 5000, 280, 2000),
];
const TO_KEUCEREUS: PathPoint = pp(-186373, 234000, 2500, 0, 0);
const TO_SOI: PathPoint = pp(-206692, 220997, 3000, 0, 0);
const TO_SOD: PathPoint = pp(-235693, 248843, 5100, 0, 0);
const TO_KEUCEREUS_FROM_SEEDS: PathPoint = pp(-195357, 233430, 2500, 0, 0);

/// `SoIController`, `SoDController`, `KeucereusNorthController`,
/// `KeucereusSouthController`.
pub(crate) static DOCKS: [DockDef; 4] = [
    DockDef {
        name: "SoIController",
        npc_id: 32604,
        zone_id: 50600,
        location_id: 101,
        spawn: (-212719, 213348, 5000),
        oust: (-213401, 210401, 4408),
        arrival: &[
            pp(-214422, 211396, 5000, 280, 2000),
            pp(-214422, 211396, 4422, 280, 2000),
        ],
        depart: &SOI_OUT,
        teleports: &[
            &[SOI_OUT[0], SOI_OUT[1], TO_SOI],
            &[SOI_OUT[0], SOI_OUT[1], TO_KEUCEREUS_FROM_SEEDS],
        ],
        fuel: &[0, 50],
        movie: 1002,
    },
    DockDef {
        name: "SoDController",
        npc_id: 32605,
        zone_id: 50601,
        location_id: 102,
        spawn: (-247702, 253631, 4359),
        oust: (-247746, 251079, 4328),
        arrival: &[pp(-246445, 252331, 4359, 280, 2000)],
        depart: &[SOD_OUT],
        teleports: &[&[SOD_OUT, TO_SOD], &[SOD_OUT, TO_KEUCEREUS_FROM_SEEDS]],
        fuel: &[0, 100],
        movie: 1003,
    },
    DockDef {
        name: "KeucereusNorthController",
        npc_id: 32606,
        zone_id: 50602,
        location_id: 100,
        spawn: (-184145, 242373, 3000),
        oust: (-183900, 239384, 1320),
        arrival: &[
            pp(-183218, 239494, 2500, 280, 2000),
            pp(-183218, 239494, 1336, 280, 2000),
        ],
        depart: &KEUCEREUS_N_OUT,
        teleports: &[
            &[KEUCEREUS_N_OUT[0], KEUCEREUS_N_OUT[1], TO_KEUCEREUS],
            &[KEUCEREUS_N_OUT[0], KEUCEREUS_N_OUT[1], TO_SOI],
            &[KEUCEREUS_N_OUT[0], KEUCEREUS_N_OUT[1], TO_SOD],
        ],
        fuel: &[0, 50, 100],
        movie: 1001,
    },
    DockDef {
        name: "KeucereusSouthController",
        npc_id: 32517,
        zone_id: 50603,
        location_id: 100,
        spawn: (-184527, 243611, 3000),
        oust: (-186148, 246296, 1360),
        arrival: &[pp3(-185312, 246544, 2500), pp3(-185312, 246544, 1336)],
        depart: &KEUCEREUS_S_OUT,
        teleports: &[
            &[KEUCEREUS_S_OUT[0], KEUCEREUS_S_OUT[1], TO_KEUCEREUS],
            &[KEUCEREUS_S_OUT[0], KEUCEREUS_S_OUT[1], TO_SOI],
            &[KEUCEREUS_S_OUT[0], KEUCEREUS_S_OUT[1], TO_SOD],
        ],
        fuel: &[0, 50, 100],
        movie: 1000,
    },
];

/// One dock's state (`AirShipController._dockedShip`, `_isBusy`,
/// `_departSchedule`).
#[derive(Debug, Clone, Default)]
pub struct Dock {
    pub docked: Option<i32>,
    pub busy: bool,
    /// Names the docking a scheduled departure belongs to.
    pub depart_seq: u32,
}

fn ship(world: &World, ship: i32) -> Option<&AirShip> {
    world.objects.get_component::<AirShip>(&ship)
}

/// `ControllableAirShip.isOwner`.
fn is_owner(world: &World, ship_oid: i32, player: i32) -> bool {
    let Some(owner) = ship(world, ship_oid)
        .map(|a| a.owner_id)
        .filter(|&o| o != 0)
    else {
        return false;
    };
    world
        .objects
        .get_component::<Player>(&player)
        .is_some_and(|p| p.clan_id == owner || p.object_id == owner)
}

/// `AirShipManager.hasAirShip`: the owner's ship is out.
pub(crate) fn has_air_ship(world: &World, owner: i32) -> bool {
    world
        .air_ships
        .iter()
        .any(|s| ship(world, *s).is_some_and(|a| a.owner_id == owner))
}

/// `AirShipManager.removeAirShip` (F55: the ship's fuel is what is stored).
pub(crate) fn store(world: &mut World, owner: i32, fuel: i32) {
    if let Some(f) = world.air_ship_licenses.get_mut(&owner) {
        *f = fuel;
        let _ = world.db.send(crate::db::DbCommand::SaveAirShip {
            owner_id: owner,
            fuel,
        });
    }
}

/// `AirShipManager.registerLicense`: a full tank.
fn register_license(world: &mut World, owner: i32) {
    if world.air_ship_licenses.contains_key(&owner) {
        return;
    }
    world.air_ship_licenses.insert(owner, MAX_FUEL);
    let _ = world.db.send(crate::db::DbCommand::SaveAirShip {
        owner_id: owner,
        fuel: MAX_FUEL,
    });
}

/// `getNewAirShip(x, y, z, heading, ownerId)`: the owner's ship with the
/// licence's fuel, and its check and fuel tasks running from a minute on.
pub(crate) fn spawn(world: &mut World, owner: i32, at: (i32, i32, i32)) -> Option<i32> {
    let fuel = *world.air_ship_licenses.get(&owner)?;
    let ship = airships::new_ship(world, at, 0);
    let helm = world.next_npc_object_id;
    world.next_npc_object_id += 1;
    if let Some(a) = world.objects.get_component_mut::<AirShip>(&ship) {
        a.owner_id = owner;
        a.helm_id = helm;
        a.max_fuel = MAX_FUEL;
        a.fuel = fuel.clamp(0, MAX_FUEL);
    }
    airships::show(world, ship);
    let first = world.tick + ms_to_ticks(60_000u64);
    world
        .scheduler
        .schedule(first, ScheduledTask::AirShipCheck { ship });
    world
        .scheduler
        .schedule(first, ScheduledTask::AirShipConsumeFuel { ship });
    Some(ship)
}

/// `ControllableAirShip.CheckTask`: an empty ship away from a dock goes.
pub(crate) fn handle_check(world: &mut World, ship_oid: i32) {
    let Some(docked) = ship(world, ship_oid).map(|a| a.dock_id > 0) else {
        return;
    };
    if !docked && airships::riders(world, ship_oid).is_empty() {
        airships::delete_ship(world, ship_oid);
        return;
    }
    world.scheduler.schedule(
        world.tick + ms_to_ticks(10_000u64),
        ScheduledTask::AirShipCheck { ship: ship_oid },
    );
}

/// `ControllableAirShip.ConsumeFuelTask`: 10 a minute.
pub(crate) fn handle_consume_fuel(world: &mut World, ship_oid: i32) {
    let Some(fuel) = ship(world, ship_oid).map(|a| a.fuel) else {
        return;
    };
    if fuel > 0 {
        set_fuel(world, ship_oid, (fuel - 10).max(0));
        airships::broadcast_info(world, ship_oid);
    }
    world.scheduler.schedule(
        world.tick + ms_to_ticks(60_000u64),
        ScheduledTask::AirShipConsumeFuel { ship: ship_oid },
    );
}

/// `ControllableAirShipStat.getMoveSpeed()` now.
fn speed(world: &World, ship_oid: i32) -> f64 {
    ship(world, ship_oid).map_or(0.0, AirShip::move_speed)
}

/// `ControllableAirShip.setFuel`, with its word to the passengers. A tank
/// running dry (or refilled from dry) in flight changes the ship's speed for
/// the rest of the way.
fn set_fuel(world: &mut World, ship_oid: i32, fuel: i32) {
    let before = speed(world, ship_oid);
    let Some((old, new)) = world
        .objects
        .get_component_mut::<AirShip>(&ship_oid)
        .map(|a| {
            let old = a.fuel;
            a.fuel = fuel.clamp(0, a.max_fuel);
            (old, a.fuel)
        })
    else {
        return;
    };
    if speed(world, ship_oid) != before {
        airships::retime(world, ship_oid);
    }
    let sm = if new == 0 && old > 0 {
        sm_ids::THE_AIRSHIP_S_FUEL_EP_HAS_RUN_OUT_THE_AIRSHIP_S_SPEED_WILL_BE_GREATLY_DECREASED_IN_THIS_CONDITION
    } else if new < LOW_FUEL {
        sm_ids::THE_AIRSHIP_S_FUEL_EP_WILL_SOON_RUN_OUT
    } else {
        return;
    };
    for rider in airships::riders(world, ship_oid) {
        helpers::send_sm_bare_to_player(world, rider, sm);
    }
}

/// `CanRefuelAirshipSkillCondition`: on a clan airship with room for
/// `amount`.
pub(crate) fn can_refuel(world: &World, player: i32, amount: i32) -> bool {
    ship_of(world, player)
        .and_then(|s| ship(world, s))
        .is_some_and(|a| a.is_controllable() && a.fuel + amount <= a.max_fuel)
}

/// `RefuelAirship.instant`.
pub(crate) fn refuel(world: &mut World, player: i32, value: i32) {
    let Some(ship_oid) = ship_of(world, player) else {
        return;
    };
    let Some(fuel) = ship(world, ship_oid).map(|a| a.fuel) else {
        return;
    };
    set_fuel(world, ship_oid, fuel + value);
    airships::broadcast_info(world, ship_oid);
}

// --- The docks -----------------------------------------------------------------

/// `AirShipController.onEvent`. Anything but summon, board and register is a
/// page.
pub(crate) fn on_controller_event(
    world: &mut World,
    dock: usize,
    player: i32,
    npc: i32,
    event: &str,
) -> Option<String> {
    if event.eq_ignore_ascii_case("summon") {
        summon(world, dock, player, npc);
        None
    } else if event.eq_ignore_ascii_case("board") {
        if !airships::refuse_boarding(world, player)
            && let Some(ship_oid) = world.air_ship_docks[dock].docked
        {
            add_passenger(world, player, ship_oid);
        }
        None
    } else if event.eq_ignore_ascii_case("register") {
        register(world, player);
        None
    } else {
        Some(event.to_string())
    }
}

fn summon(world: &mut World, dock: usize, player: i32, npc: i32) {
    let sm = |world: &World, id| helpers::send_sm_bare_to_player(world, player, id);
    if let Some(docked) = world.air_ship_docks[dock].docked {
        if is_owner(world, docked, player) {
            sm(world, sm_ids::THE_CLAN_OWNED_AIRSHIP_ALREADY_EXISTS);
        }
        return;
    }
    if world.air_ship_docks[dock].busy {
        sm(
            world,
            sm_ids::ANOTHER_AIRSHIP_HAS_ALREADY_BEEN_SUMMONED_PLEASE_TRY_AGAIN_LATER,
        );
        return;
    }
    if !crate::game_loop::clans::has_clan_privilege(world, player, ACCESS_AIRSHIP) {
        sm(
            world,
            sm_ids::AIRSHIP_SUMMON_LICENSE_REGISTRATION_CAN_ONLY_BE_DONE_BY_THE_CLAN_LEADER,
        );
        return;
    }
    let owner = world
        .objects
        .get_component::<Player>(&player)
        .map_or(0, |p| p.clan_id);
    if !world.air_ship_licenses.contains_key(&owner) {
        sm(world, sm_ids::AN_AIRSHIP_CANNOT_BE_SUMMONED_BECAUSE_EITHER_YOU_HAVE_NOT_REGISTERED_YOUR_AIRSHIP_LICENSE_OR_THE_AIRSHIP_HAS_NOT_YET_BEEN_SUMMONED);
        return;
    }
    if has_air_ship(world, owner) {
        sm(
            world,
            sm_ids::YOUR_CLAN_S_AIRSHIP_IS_ALREADY_BEING_USED_BY_ANOTHER_CLAN_MEMBER,
        );
        return;
    }
    if !crate::game_loop::character::inventory::destroy_item_by_item_id(
        world,
        player,
        STARSTONE,
        SUMMON_COST,
    ) {
        need_more(world, player, STARSTONE);
        return;
    }
    world.air_ship_docks[dock].busy = true;
    let def = &DOCKS[dock];
    match spawn(world, owner, def.spawn) {
        Some(ship_oid) => {
            airships::execute_path(world, ship_oid, def.arrival);
            crate::game_loop::npc::say::npc_say_typed(world, npc, NPC_SHOUT, SUMMONED);
        }
        None => world.air_ship_docks[dock].busy = false,
    }
}

/// `AN_AIRSHIP_CANNOT_BE_SUMMONED_BECAUSE_YOU_DON_T_HAVE_ENOUGH_S1`.
fn need_more(world: &World, player: i32, item_id: i32) {
    helpers::send_sm_to_player(
        world,
        player,
        sm_ids::AN_AIRSHIP_CANNOT_BE_SUMMONED_BECAUSE_YOU_DON_T_HAVE_ENOUGH_S1,
        &[SmParam::ItemName(item_id)],
    );
}

fn register(world: &mut World, player: i32) {
    let sm = |world: &World, id| helpers::send_sm_bare_to_player(world, player, id);
    let Some((clan_id, leader)) = world
        .objects
        .get_component::<Player>(&player)
        .map(|p| (p.clan_id, p.clan_leader))
    else {
        return;
    };
    if world.clans.get(&clan_id).is_none_or(|c| c.level < 5) {
        sm(
            world,
            sm_ids::IN_ORDER_TO_ACQUIRE_AN_AIRSHIP_THE_CLAN_S_LEVEL_MUST_BE_LEVEL_5_OR_ABOVE,
        );
        return;
    }
    if !leader {
        sm(
            world,
            sm_ids::AIRSHIP_SUMMON_LICENSE_REGISTRATION_CAN_ONLY_BE_DONE_BY_THE_CLAN_LEADER,
        );
        return;
    }
    if world.air_ship_licenses.contains_key(&clan_id) {
        sm(
            world,
            sm_ids::THE_AIRSHIP_SUMMON_LICENSE_HAS_ALREADY_BEEN_ACQUIRED,
        );
        return;
    }
    if !crate::game_loop::character::inventory::destroy_item_by_item_id(world, player, LICENSE, 1) {
        // F56: Java names the Energy Star Stone here.
        need_more(world, player, LICENSE);
        return;
    }
    register_license(world, clan_id);
    sm(
        world,
        sm_ids::THE_AIRSHIP_SUMMON_LICENSE_HAS_BEEN_ENTERED_YOUR_CLAN_CAN_NOW_SUMMON_THE_AIRSHIP,
    );
}

/// `AirShipController.onEnterZone`: a clan airship entering a free dock
/// docks. With riders it lands (the movie, then gone in a second); empty, it
/// waits five minutes and leaves.
pub(crate) fn on_enter_dock(world: &mut World, dock: usize, ship_oid: i32) {
    if world.air_ship_docks[dock].docked.is_some() {
        return;
    }
    let def = &DOCKS[dock];
    world.air_ship_docks[dock].docked = Some(ship_oid);
    let before = speed(world, ship_oid);
    if let Some(a) = world.objects.get_component_mut::<AirShip>(&ship_oid) {
        a.dock_id = def.zone_id;
        a.oust = def.oust;
    }
    // Docked, an empty tank no longer slows it.
    if speed(world, ship_oid) != before {
        airships::retime(world, ship_oid);
    }
    let riders = airships::riders(world, ship_oid);
    if riders.is_empty() {
        let d = &mut world.air_ship_docks[dock];
        d.depart_seq += 1;
        let seq = d.depart_seq;
        world.scheduler.schedule(
            world.tick + ms_to_ticks(DEPART_INTERVAL_MS),
            ScheduledTask::AirShipDepart { dock, seq },
        );
    } else {
        // `playMovie(_dockedShip.getPassengers(), _movie)`: one shared movie.
        crate::game_loop::admin::effects::play_movie_group(world, &riders, def.movie);
        world.scheduler.schedule(
            world.tick + ms_to_ticks(1000u64),
            ScheduledTask::AirShipDockDecay { dock },
        );
    }
}

/// `AirShipController.onExitZone`: the dock is free again.
pub(crate) fn on_exit_dock(world: &mut World, dock: usize, ship_oid: i32) {
    if world.air_ship_docks[dock].docked != Some(ship_oid) {
        return;
    }
    let d = &mut world.air_ship_docks[dock];
    d.depart_seq += 1;
    d.docked = None;
    d.busy = false;
    let before = speed(world, ship_oid);
    if let Some(a) = world.objects.get_component_mut::<AirShip>(&ship_oid) {
        a.dock_id = 0;
    }
    if speed(world, ship_oid) != before {
        airships::retime(world, ship_oid);
    }
}

/// `AirShipController.DepartTask`: a ship still docked and standing leaves.
pub(crate) fn handle_depart(world: &mut World, dock: usize, seq: u32) {
    let d = &world.air_ship_docks[dock];
    let Some(ship_oid) = d.docked.filter(|_| d.depart_seq == seq) else {
        return;
    };
    if ship(world, ship_oid).is_some_and(|a| a.dock_id > 0) && !is_moving(world, ship_oid) {
        airships::execute_path(world, ship_oid, DOCKS[dock].depart);
    }
}

/// `AirShipController.DecayTask`: the landed ship is gone.
pub(crate) fn handle_dock_decay(world: &mut World, dock: usize) {
    if let Some(ship_oid) = world.air_ship_docks[dock].docked {
        airships::delete_ship(world, ship_oid);
    }
}

// --- The helm ------------------------------------------------------------------

/// `ControllableAirShip.setCaptain(player)`: the helm is free, the player is
/// aboard, stands at it and is fit to steer.
fn take_helm(world: &mut World, player: i32) -> bool {
    let Some(ship_oid) = ship_of(world, player) else {
        return false;
    };
    if !ship(world, ship_oid).is_some_and(|a| a.is_controllable() && a.captain == 0) {
        return false;
    }
    let Some(seat) = world.objects.get_component::<InVehicle>(&player).copied() else {
        return false;
    };
    let (x, y, z) = (
        seat.seat_x - HELM_SEAT.0,
        seat.seat_y - HELM_SEAT.1,
        seat.seat_z - HELM_SEAT.2,
    );
    if let Some(sm) = helm_refusal(world, player, x * x + y * y + z * z > HELM_REACH_SQ) {
        helpers::send_sm_bare_to_player(world, player, sm);
        return false;
    }
    if let Some(a) = world.objects.get_component_mut::<AirShip>(&ship_oid) {
        a.captain = player;
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, player);
    airships::broadcast_info(world, ship_oid);
    true
}

/// `setCaptain`'s refusals, in Java's order.
fn helm_refusal(world: &World, player: i32, too_far: bool) -> Option<i16> {
    let p = world.objects.get_component::<Player>(&player)?;
    if too_far {
        return Some(sm_ids::YOU_CANNOT_CONTROL_BECAUSE_YOU_ARE_TOO_FAR);
    }
    if crate::game_loop::combat::has_attack_stance(world, player) {
        return Some(sm_ids::YOU_CANNOT_CONTROL_THE_HELM_WHILE_IN_A_BATTLE);
    }
    if crate::game_loop::character::sit_stand::is_sitting(world, player) {
        return Some(sm_ids::YOU_CANNOT_CONTROL_THE_HELM_WHILE_IN_A_SITTING_POSITION);
    }
    if crate::game_loop::skills::abnormal::is_blocked_from_actions(world, player)
        && crate::game_loop::skills::abnormal::has_abnormal_type(world, player, "PARALYZE")
    {
        return Some(sm_ids::YOU_CANNOT_CONTROL_THE_HELM_WHILE_YOU_ARE_PETRIFIED);
    }
    if p.cursed_weapon_equipped_id != 0 {
        return Some(sm_ids::YOU_CANNOT_CONTROL_THE_HELM_WHILE_A_CURSED_WEAPON_IS_EQUIPPED);
    }
    if crate::game_loop::activities::fishing::is_fishing(world, player) {
        return Some(sm_ids::YOU_CANNOT_CONTROL_THE_HELM_WHILE_FISHING);
    }
    if helpers::is_dead(world, player) || helpers::is_fake_death(world, player) {
        return Some(sm_ids::YOU_CANNOT_CONTROL_THE_HELM_WHEN_YOU_ARE_DEAD);
    }
    if world
        .objects
        .has_component::<crate::model::components::combat::Casting>(&player)
    {
        return Some(sm_ids::YOU_CANNOT_CONTROL_THE_HELM_WHILE_USING_A_SKILL);
    }
    if p.transform_id != 0 {
        return Some(sm_ids::YOU_CANNOT_CONTROL_THE_HELM_WHILE_TRANSFORMED);
    }
    if crate::game_loop::npc::teleporter::has_combat_flag(world, player) {
        return Some(sm_ids::YOU_CANNOT_CONTROL_THE_HELM_WHILE_HOLDING_A_FLAG);
    }
    if crate::game_loop::combat::duel::is_in_duel(world, player) {
        return Some(sm_ids::YOU_CANNOT_CONTROL_THE_HELM_WHILE_IN_A_DUEL);
    }
    None
}

/// `setCaptain(null)`.
fn leave_helm(world: &mut World, ship_oid: i32) {
    if let Some(a) = world.objects.get_component_mut::<AirShip>(&ship_oid) {
        a.captain = 0;
    }
    airships::broadcast_info(world, ship_oid);
}

/// `isCaptain(player)`: the ship the player steers.
pub(crate) fn captained_by(world: &World, player: i32) -> Option<i32> {
    ship_of(world, player).filter(|&s| ship(world, s).is_some_and(|a| a.captain == player))
}

/// `AirshipAction` (actions 67–70): steer, let go, destinations, get off.
pub(crate) fn airship_action(world: &mut World, player: i32, option: i32) {
    let Some(ship_oid) = ship_of(world, player) else {
        return;
    };
    match option {
        1 => {
            if take_helm(world, player) {
                crate::game_loop::character::player_info::broadcast_user_info(world, player);
            }
        }
        2 => {
            if captained_by(world, player).is_some() {
                leave_helm(world, ship_oid);
                crate::game_loop::character::player_info::broadcast_user_info(world, player);
            }
        }
        3 => send_teleport_list(world, player),
        4 => {
            if captained_by(world, player).is_some() {
                leave_helm(world, ship_oid);
                crate::game_loop::character::player_info::broadcast_user_info(world, player);
            } else if ship(world, ship_oid).is_some_and(|a| a.dock_id > 0) {
                airships::oust_player(world, ship_oid, player);
            }
        }
        _ => {}
    }
}

/// The dock this docked ship is at.
fn dock_of(world: &World, ship_oid: i32) -> Option<&'static DockDef> {
    let dock_id = ship(world, ship_oid)?.dock_id;
    DOCKS.iter().find(|d| d.zone_id == dock_id)
}

/// `AirShipManager.sendAirShipTeleportList`: the captain of a docked,
/// standing ship sees where it can go from here.
fn send_teleport_list(world: &World, player: i32) {
    let Some(ship_oid) = captained_by(world, player) else {
        return;
    };
    if is_moving(world, ship_oid) {
        return;
    }
    let Some(def) = dock_of(world, ship_oid) else {
        return;
    };
    let entries: Vec<(i32, (i32, i32, i32))> = def
        .teleports
        .iter()
        .zip(def.fuel)
        .filter_map(|(path, &fuel)| path.last().map(|p| (fuel, (p.x, p.y, p.z))))
        .collect();
    helpers::send_to_player(
        world,
        player,
        sp::ex_air_ship_teleport_list(def.location_id, &entries),
    );
}

/// `canBeControlled()`: a clan airship away from a dock (none has an engine).
fn can_be_controlled(world: &World, ship_oid: i32) -> bool {
    ship(world, ship_oid).is_some_and(|a| a.is_controllable() && a.dock_id == 0)
}

/// `MoveToLocationAirShip` (ex 0x35): the captain steers.
pub(crate) fn handle_move_air_ship(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let mut r = commons::network::PacketReader::new(body);
    let (Some(command), Some(param1)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let param2 = r.read_i32().unwrap_or(0);
    let Some(ship_oid) = captained_by(world, player) else {
        return;
    };
    let Some((x, y, z)) = current_position(world, ship_oid) else {
        return;
    };
    match command {
        0 if can_be_controlled(world, ship_oid) => {
            if param1 < GRACIA_MAX_X {
                airships::fly_to(world, ship_oid, (param1, param2, z));
            }
        }
        1 if can_be_controlled(world, ship_oid) => airships::stop(world, ship_oid),
        2 if can_be_controlled(world, ship_oid) => {
            if z < GRACIA_MAX_Z {
                airships::fly_to(world, ship_oid, (x, y, (z + STEP).min(GRACIA_MAX_Z)));
            }
        }
        3 if can_be_controlled(world, ship_oid) => {
            if z > GRACIA_MIN_Z {
                airships::fly_to(world, ship_oid, (x, y, (z - STEP).max(GRACIA_MIN_Z)));
            }
        }
        4 => teleport_from_dock(world, player, ship_oid, param1),
        _ => {}
    }
}

/// Command 4: one of the dock's destination paths, paid in fuel.
fn teleport_from_dock(world: &mut World, player: i32, ship_oid: i32, index: i32) {
    if is_moving(world, ship_oid) {
        return;
    }
    let Some(def) = dock_of(world, ship_oid) else {
        return;
    };
    // `getTeleportDestination` / `getFuelConsumption`: entries count from -1.
    let Some(slot) = usize::try_from(index + 1)
        .ok()
        .filter(|&i| i < def.teleports.len())
    else {
        return;
    };
    let cost = def.fuel[slot];
    let fuel = ship(world, ship_oid).map_or(0, |a| a.fuel);
    if cost > 0 {
        if cost > fuel {
            helpers::send_sm_bare_to_player(
                world,
                player,
                sm_ids::YOUR_AIRSHIP_CANNOT_TELEPORT_BECAUSE_DUE_TO_LOW_FUEL,
            );
            return;
        }
        set_fuel(world, ship_oid, fuel - cost);
    }
    airships::execute_path(world, ship_oid, def.teleports[slot]);
}

/// `StartRotating`/`FinishRotating` from a captain turn the ship: the
/// object to rotate.
pub(crate) fn rotation_subject(world: &World, player: i32) -> i32 {
    captained_by(world, player).unwrap_or(player)
}
