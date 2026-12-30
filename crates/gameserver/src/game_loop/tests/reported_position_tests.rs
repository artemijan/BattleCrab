//! How far the server believes a client about where it stands
//! (`space::position::reported`): `ValidatePosition` and
//! `CannotMoveAnymore`. Half of these are forged packets, which the old code
//! took at their word; the other half are honest clients that must never be
//! put back.

use super::*;
use crate::game_loop::space::position::set_position;
use data::model::PlayerIntent;
use data::model::components::space::PathWait;
use data::model::skill::effect_flag;
use network::server_packets::opcodes;

const P: i32 = 4_601;
const SPEED: f64 = 120.0;
/// The client's report interval while its character runs, in ticks.
const REPORT_TICKS: u64 = 12;
/// What `SPEED` covers in that time.
const STEP: i32 = 144;

fn set_speed(world: &mut World, speed: f64) {
    let speeds = world.objects.get_component_mut::<Speeds>(&P).unwrap();
    speeds.run_spd = speed;
    speeds.running = true;
}

fn player_at(world: &mut World, x: i32, y: i32) -> UnboundedReceiver<bytes::Bytes> {
    let mut rx = ingame_player(world, 1, P, x, y, 0);
    set_speed(world, SPEED);
    drain(&mut rx);
    rx
}

fn report(world: &mut World, x: i32, y: i32, z: i32) {
    handle_validate_position(world, 1, &validate_position_body(x, y, z, 0));
}

fn x_of(world: &World) -> i32 {
    world.objects.get_component::<Position>(&P).unwrap().x
}

fn corrections(rx: &mut UnboundedReceiver<bytes::Bytes>) -> usize {
    drain(rx)
        .iter()
        .filter(|p| p[0] == opcodes::VALIDATE_LOCATION)
        .count()
}

/// Old code: the player stands at x 60000.
#[test]
fn a_forged_jump_is_refused_and_corrected() {
    let (mut world, ..) = test_world();
    let mut rx = player_at(&mut world, 1000, 1000);
    report(&mut world, 60_000, 1000, 0);
    assert_eq!(x_of(&world), 1000);
    assert_eq!(corrections(&mut rx), 1);

    // Asking again at once moves nothing and is not answered again.
    report(&mut world, 60_000, 1000, 0);
    report(&mut world, i32::MIN, i32::MAX, 0);
    assert_eq!(x_of(&world), 1000);
    assert_eq!(corrections(&mut rx), 0);
}

/// Old code: straight up is as free as sideways.
#[test]
fn a_forged_climb_is_refused() {
    let (mut world, ..) = test_world();
    let _rx = player_at(&mut world, 1000, 1000);
    report(&mut world, 1000, 1000, 9_000);
    assert_eq!(world.objects.get_component::<Position>(&P).unwrap().z, 0);
}

/// Old code: ten steps in one tick are ten steps, 4000 units.
#[test]
fn small_jumps_do_not_add_up() {
    let (mut world, ..) = test_world();
    let _rx = player_at(&mut world, 1000, 1000);
    for i in 1..=10 {
        report(&mut world, 1000 + i * 400, 1000, 0);
    }
    assert!(x_of(&world) <= 1800, "5 s of running and the slack at most");
}

/// The server stands still (a path it could not find, say) while the client
/// runs on for a minute: it follows, and never puts the player back.
#[test]
fn an_honest_run_is_followed_without_a_correction() {
    let (mut world, ..) = test_world();
    let mut rx = player_at(&mut world, 1000, 1000);
    for i in 1..=50 {
        world.tick += REPORT_TICKS;
        report(&mut world, 1000 + i * STEP, 1000, 0);
        assert_eq!(x_of(&world), 1000 + i * STEP);
    }
    assert_eq!(corrections(&mut rx), 0);
}

/// Four seconds of reports held up on the way and delivered together.
#[test]
fn a_stalled_connection_catches_up() {
    let (mut world, ..) = test_world();
    let mut rx = player_at(&mut world, 1000, 1000);
    report(&mut world, 1000, 1000, 0);
    world.tick += 40;
    for x in [1144, 1288, 1432, 1480] {
        report(&mut world, x, 1000, 0);
    }
    assert!(x_of(&world) >= 1480 - SPEED as i32);
    assert_eq!(corrections(&mut rx), 0);
}

/// A speed buff that ends between two reports still covers the first part.
#[test]
fn a_speed_buff_running_out_does_not_pull_the_player_back() {
    let (mut world, ..) = test_world();
    let mut rx = player_at(&mut world, 1000, 1000);
    set_speed(&mut world, 300.0);
    for i in 1..=10 {
        world.tick += REPORT_TICKS;
        report(&mut world, 1000 + i * 360, 1000, 0);
    }
    set_speed(&mut world, SPEED);
    world.tick += REPORT_TICKS;
    report(&mut world, 4960, 1000, 0);
    assert_eq!(x_of(&world), 4960);
    assert_eq!(corrections(&mut rx), 0);
}

/// Old code: a root, death or a seat holds nobody who says they moved.
#[test]
fn a_player_who_cannot_move_stays() {
    let holds: [(&str, fn(&mut World)); 3] = [
        ("rooted", |w| {
            let mut buffs = Buffs::default();
            buffs.0.push(model::skill::active_buff::ActiveBuff {
                skill_id: 1,
                effect_flags: effect_flag::ROOTED,
                ..test_buff()
            });
            w.objects.add_components(&P, buffs);
        }),
        ("dead", |w| {
            w.objects.get_component_mut::<Vitals>(&P).unwrap().dead = true;
        }),
        ("sitting", |w| {
            w.objects.get_component_mut::<Player>(&P).unwrap().sitting = true;
        }),
    ];
    for (name, hold) in holds {
        let (mut world, ..) = test_world();
        let mut rx = player_at(&mut world, 1000, 1000);
        hold(&mut world);
        report(&mut world, 1400, 1000, 0);
        assert_eq!(x_of(&world), 1000, "{name}");
        assert_eq!(corrections(&mut rx), 1, "{name}");
        // The bit the client had run before it heard is not worth a snap.
        world.tick += 20;
        report(&mut world, 1150, 1000, 0);
        assert_eq!(x_of(&world), 1000, "{name}");
        assert_eq!(corrections(&mut rx), 0, "{name}");
    }
}

/// Old code: the report lands behind the shut door.
#[test]
fn a_shut_door_is_not_reported_through() {
    for open in [false, true] {
        let (mut world, ..) = test_world();
        std::sync::Arc::get_mut(&mut world.geo)
            .unwrap()
            .doors
            .register(
                1,
                [995, 1005, 1005, 995],
                [-300, -300, 300, 300],
                -100,
                300,
                open,
            );
        let _rx = player_at(&mut world, 900, 0);
        report(&mut world, 1100, 0, 0);
        assert_eq!(x_of(&world), if open { 1100 } else { 900 });
    }
}

/// The geodata wall at x 160 is wrong (the client's world has none): walking
/// on gets the player through it, one long jump does not.
#[test]
fn a_wall_only_the_geodata_knows_does_not_trap() {
    let (mut world, ..) = test_world();
    install_wall_region(&mut world);
    let mut rx = player_at(&mut world, 100, 1000);
    report(&mut world, 700, 1000, 0);
    assert_eq!(x_of(&world), 100, "600 units through a wall");
    assert_eq!(corrections(&mut rx), 1);

    for i in 1..=5 {
        world.tick += REPORT_TICKS;
        report(&mut world, 100 + i * STEP, 1000, 0);
    }
    assert_eq!(x_of(&world), 100 + 5 * STEP);
    assert_eq!(corrections(&mut rx), 0);
}

/// The server moved the player (a slide, a Sayune hop); the client is still
/// on its way. Its reports neither undo the move nor get it snapped, until
/// the flight must be over. Old code: back at x 1000.
#[test]
fn reports_from_before_a_server_move_are_dropped_quietly() {
    let (mut world, ..) = test_world();
    let mut rx = player_at(&mut world, 1000, 1000);
    report(&mut world, 1000, 1000, 0);
    set_position(&mut world, P, (9000, 1000, 0));
    report(&mut world, 1000, 1000, 0);
    assert_eq!(x_of(&world), 9000);
    assert_eq!(corrections(&mut rx), 0);

    world.tick += 31;
    report(&mut world, 1000, 1000, 0);
    assert_eq!(x_of(&world), 9000);
    assert_eq!(corrections(&mut rx), 1);
}

#[test]
fn a_gm_may_be_anywhere() {
    let (mut world, ..) = admin_world();
    let _rx = ingame_player_access(&mut world, 1, P, 100);
    assert!(crate::game_loop::helpers::is_gm(&world, P));
    report(&mut world, 60_000, 1000, 0);
    assert_eq!(x_of(&world), 60_000);
}

/// `CannotMoveAnymore` in a chase. Old code: the chaser stands at the named
/// point, any point.
#[test]
fn a_forged_stop_point_leaves_the_player_where_the_server_has_them() {
    for (x, lands) in [(50_000, 1000), (1300, 1300)] {
        let (mut world, ..) = test_world();
        let mut rx = player_at(&mut world, 1000, 1000);
        world.objects.add_components(
            &P,
            Intent(PlayerIntent::Attack {
                target_object_id: 1,
            }),
        );
        let seq = world.next_path_seq();
        world.objects.add_components(&P, PathWait { seq });

        let mut w = PacketWriter::new();
        for v in [x, 1000, 0, 0] {
            w.write_i32(v);
        }
        handle_cannot_move_anymore(&mut world, 1, &w.into_bytes());

        assert_eq!(x_of(&world), lands);
        assert!(!world.objects.has_component::<PathWait>(&P), "stopped");
        assert!(has_opcode(&drain(&mut rx), opcodes::STOP_MOVE));
    }
}
