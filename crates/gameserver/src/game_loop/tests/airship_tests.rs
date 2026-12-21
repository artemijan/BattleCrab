//! The regularly scheduled Gludio–Gracia airship (`AirShip`, `Vehicle`,
//! `AirShipGludioGracia`), from Salvation's Java.

use super::*;
use crate::game_loop::client::dispatch::on_packet;
use crate::game_loop::space::airships::{self, AirShip};
use crate::model::boat::InVehicle;
use crate::model::skill::condition::SkillCondition as C;
use crate::network::server_packets::sm_ids;

const RIDER: i32 = 3001;
const WATCHER: i32 = 3002;
const GLUDIO_DEVICE: i32 = 32609;
const GRACIA_DEVICE: i32 = 32607;
/// By the Gludio Flight Device.
const AT_GLUDIO: (i32, i32) = (-149360, 252900);
const GET_ON: i16 = 0x64;
const GET_OFF: i16 = 0x65;
const SHIP_MOVE: i16 = 0x66;
const SHIP_INFO: i16 = 0x61;
const WALK_ON_DECK: i16 = 0x6E;

struct Fixture {
    world: World,
    rider: UnboundedReceiver<bytes::Bytes>,
    ship: i32,
}

fn fixture() -> Fixture {
    let (mut world, ..) = combat_test_world();
    for id in [GLUDIO_DEVICE, GRACIA_DEVICE] {
        let t = dist::npcs().get(id).unwrap().clone();
        world.data.npc_data.insert_for_test(t);
    }
    crate::game_loop::npc::spawn_npc_at(&mut world, GLUDIO_DEVICE, -149360, 252936, -136, 16384)
        .unwrap();
    crate::game_loop::npc::spawn_npc_at(&mut world, GRACIA_DEVICE, -186809, 244435, 2671, 19409)
        .unwrap();
    let rider = ingame_caster(&mut world, 1, RIDER, AT_GLUDIO.0, AT_GLUDIO.1);
    let ship = airships::spawn_gludio_gracia(&mut world);
    Fixture { world, rider, ship }
}

fn cycle(world: &World, ship: i32) -> u8 {
    world
        .objects
        .get_component::<AirShip>(&ship)
        .and_then(|a| a.cycle)
        .unwrap()
}

/// Run the world until the schedule reaches `step`, collecting what the
/// rider was sent.
fn run_until(f: &mut Fixture, step: u8) -> Vec<Vec<u8>> {
    let mut seen = Vec::new();
    for _ in 0..200_000 {
        if cycle(&f.world, f.ship) == step {
            return seen;
        }
        advance_ticks(&mut f.world, 1);
        seen.extend(drain(&mut f.rider));
    }
    panic!("the airship never reached step {step}");
}

fn says(out: &[Vec<u8>], npc_string: i32) -> bool {
    let id = npc_string.to_le_bytes();
    out.iter().any(|p| p.windows(4).any(|w| w == id))
}

fn aboard(world: &World, oid: i32) -> bool {
    world.objects.get_component::<InVehicle>(&oid).is_some()
}

#[test]
fn boarding_at_gludio_and_landing_in_gracia() {
    let mut f = fixture();
    drain(&mut f.rider);
    airships::board_from_device(&mut f.world, RIDER);
    assert!(aboard(&f.world, RIDER));
    assert!(airships::in_air_ship(&f.world, RIDER));
    let out = drain(&mut f.rider);
    assert!(out.iter().any(|p| is_ex(p, GET_ON)), "ExGetOnAirShip");

    // A minute later it leaves, and the Gludio device says so.
    let out = run_until(&mut f, 1);
    assert!(says(&out, 1800223), "departed for Gracia");
    assert!(out.iter().any(|p| is_ex(p, SHIP_MOVE)));

    // The warp-gate jump keeps everyone aboard.
    let out = run_until(&mut f, 2);
    assert!(aboard(&f.world, RIDER), "the jump does not drop riders");
    let ship_at = maybe_position(&f.world, f.ship).unwrap();
    assert_eq!((ship_at.x, ship_at.y), (-167874, 256731));
    let me = maybe_position(&f.world, RIDER).unwrap();
    assert_eq!(
        (me.x, me.y),
        (ship_at.x, ship_at.y),
        "riders go with the ship"
    );
    assert!(
        out.iter().any(|p| is_ex(p, SHIP_INFO)),
        "the ship reappears"
    );

    // Gracia: the device announces it, and the riders are set down.
    let out = run_until(&mut f, 4);
    assert!(says(&out, 1800220), "arrived, leaving for Aden in a minute");
    assert!(!aboard(&f.world, RIDER));
    assert!(out.iter().any(|p| is_ex(p, GET_OFF)));
    let me = maybe_position(&f.world, RIDER).unwrap();
    assert_eq!((me.x, me.y), (-186563, 243590));
    let a = f.world.objects.get_component::<AirShip>(&f.ship).unwrap();
    assert_eq!(a.dock_id, 11);
}

#[test]
fn the_ship_returns_to_gludio() {
    let mut f = fixture();
    run_until(&mut f, 4);
    let out = run_until(&mut f, 0);
    assert!(
        says(&out, 1800222),
        "arrived, leaving for Gracia in a minute"
    );
    let at = maybe_position(&f.world, f.ship).unwrap();
    assert_eq!((at.x, at.y, at.z), (-149378, 252552, 198));
    let a = f.world.objects.get_component::<AirShip>(&f.ship).unwrap();
    assert_eq!((a.dock_id, a.oust), (10, (-149379, 255246, -80)));
}

#[test]
fn boarding_refusals() {
    let mut f = fixture();
    f.world
        .objects
        .get_component_mut::<Player>(&RIDER)
        .unwrap()
        .sitting = true;
    drain(&mut f.rider);
    airships::board_from_device(&mut f.world, RIDER);
    assert!(!aboard(&f.world, RIDER));
    assert!(has_sm(
        &drain(&mut f.rider),
        sm_ids::YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_SITTING
    ));
    f.world
        .objects
        .get_component_mut::<Player>(&RIDER)
        .unwrap()
        .sitting = false;

    // In flight there is nothing to board, and nothing is said.
    run_until(&mut f, 1);
    drain(&mut f.rider);
    airships::board_from_device(&mut f.world, RIDER);
    assert!(!aboard(&f.world, RIDER));
    assert!(!drain(&mut f.rider).iter().any(|p| is_ex(p, GET_ON)));
}

#[test]
fn no_skills_or_summons_on_board() {
    let mut f = fixture();
    airships::board_from_device(&mut f.world, RIDER);
    drain(&mut f.rider);
    crate::game_loop::skills::cast::use_magic(&mut f.world, 1, RIDER, 1177, false, false);
    assert!(has_sm(
        &drain(&mut f.rider),
        sm_ids::THIS_ACTION_IS_PROHIBITED_WHILE_MOUNTED_OR_ON_AN_AIRSHIP
    ));
    assert!(
        !f.world
            .objects
            .has_component::<crate::model::components::combat::Casting>(&RIDER)
    );
    let check =
        |w: &World, c: C| crate::game_loop::skills::conditions::check_for_test(w, RIDER, 0, &[c]);
    assert!(!check(&f.world, C::NotOnAirShip));

    run_until(&mut f, 4);
    assert!(
        check(&f.world, C::NotOnAirShip),
        "set down, the condition passes"
    );
}

#[test]
fn walking_on_deck() {
    let mut f = fixture();
    airships::board_from_device(&mut f.world, RIDER);
    drain(&mut f.rider);
    let walk = |ship: i32| {
        let mut w = PacketWriter::new();
        for v in [ship, 10, 20, 5, 0, 0, 0] {
            w.write_i32(v);
        }
        ex_packet(0x20, &w.into_bytes())
    };
    on_packet(&mut f.world, 1, walk(f.ship));
    let v = *f.world.objects.get_component::<InVehicle>(&RIDER).unwrap();
    assert_eq!((v.seat_x, v.seat_y, v.seat_z), (10, 20, 5));
    assert!(drain(&mut f.rider).iter().any(|p| is_ex(p, WALK_ON_DECK)));

    // Another ship id is refused.
    on_packet(&mut f.world, 1, walk(f.ship + 1));
    let v = *f.world.objects.get_component::<InVehicle>(&RIDER).unwrap();
    assert_eq!((v.seat_x, v.seat_y), (10, 20));
    assert!(
        drain(&mut f.rider)
            .iter()
            .any(|p| p == &server_packets::action_failed())
    );
}

#[test]
fn others_see_the_ship_and_its_riders() {
    let mut f = fixture();
    airships::board_from_device(&mut f.world, RIDER);
    let mut watcher = ingame_caster(&mut f.world, 2, WATCHER, AT_GLUDIO.0, AT_GLUDIO.1);
    drain(&mut watcher);
    crate::game_loop::space::visibility::on_enter_world(&f.world, 2, WATCHER);
    let out = drain(&mut watcher);
    assert!(out.iter().any(|p| is_ex(p, SHIP_INFO)), "the ship");
    let char_info = out
        .iter()
        .position(|p| p[0] == server_packets::opcodes::CHAR_INFO)
        .expect("the rider's CharInfo");
    assert!(
        is_ex(&out[char_info + 1], GET_ON),
        "drawn aboard right after"
    );
}

#[test]
fn a_rider_teleported_away_is_off_the_ship() {
    let mut f = fixture();
    airships::board_from_device(&mut f.world, RIDER);
    crate::game_loop::death::teleport_player(&mut f.world, RIDER, -84318, 244579, -3730);
    assert!(!aboard(&f.world, RIDER));
}

#[test]
fn logging_out_aboard_wakes_at_the_oust_point() {
    let mut f = fixture();
    airships::board_from_device(&mut f.world, RIDER);
    run_until(&mut f, 2);
    airships::on_logout(&mut f.world, RIDER);
    assert!(!aboard(&f.world, RIDER));
    let me = maybe_position(&f.world, RIDER).unwrap();
    assert_eq!(
        (me.x, me.y, me.z),
        (-186563, 243590, 2608),
        "Gracia, past the gate"
    );
}

#[test]
fn cancelling_a_target_aboard_is_broadcast() {
    let mut f = fixture();
    let unselected = |out: &[Vec<u8>]| {
        out.iter()
            .any(|p| p[0] == server_packets::opcodes::TARGET_UNSELECTED)
    };
    drain(&mut f.rider);
    crate::game_loop::combat::target::handle_request_target_canceld(&mut f.world, 1, &[0, 0]);
    assert!(!unselected(&drain(&mut f.rider)), "on the ground, nothing");
    airships::board_from_device(&mut f.world, RIDER);
    drain(&mut f.rider);
    crate::game_loop::combat::target::handle_request_target_canceld(&mut f.world, 1, &[0, 0]);
    assert!(
        unselected(&drain(&mut f.rider)),
        "aboard, even without a lost target"
    );
}
