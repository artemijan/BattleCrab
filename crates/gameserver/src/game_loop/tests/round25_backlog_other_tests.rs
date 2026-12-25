//! Round 25 backlog, "other" slice
//! (`docs/salvation/parity-audit-2026-12-24-round25-backlog-other.md`).
//! Deterministic: no roll, no wall clock.

use super::*;

const ME: i32 = 25_101;
const MOB: i32 = 25_201;

fn lobby(world: &mut World) -> UnboundedReceiver<bytes::Bytes> {
    let (out, rx) = tokio::sync::mpsc::unbounded_channel();
    let s = lobby_session(9, out, "acct", vec![]);
    world.clients.insert(9, ClientSession::InLobby(s));
    rx
}

fn create(world: &mut World, name: &str) -> Vec<Vec<u8>> {
    let mut rx = lobby(world);
    crate::game_loop::client::lobby::create::handle_character_create(
        world,
        9,
        &character_create_body(name, 0),
    );
    drain(&mut rx)
}

// --- §1: character names -------------------------------------------------------

/// `CharacterCreate`: `StringUtil.isAlphaNumeric` (letters and decimal
/// digits of the BMP), then `CnameTemplate` in full; the 16 limit counts
/// UTF-16 units.
#[test]
fn character_names_take_is_alpha_numeric_and_the_name_template() {
    use network::server_packets::char_create_fail as fail;
    let (mut world, ..) = combat_test_world();
    assert_eq!(create(&mut world, "Ⅻking"), vec![fail(4)], "Nl is no digit");
    assert_eq!(create(&mut world, "x²"), vec![fail(4)], "No is no digit");
    assert_eq!(
        create(&mut world, &"𝐀".repeat(9)),
        vec![fail(3)],
        "18 UTF-16 units"
    );
    assert_eq!(create(&mut world, "𝐀"), vec![fail(4)], "outside the BMP");
    assert!(
        create(&mut world, "名前2").is_empty(),
        "on to the DB thread"
    );

    world.cfg.server.char_name_template = "[A-Z][a-z]*".into();
    assert_eq!(create(&mut world, "lower"), vec![fail(4)]);
    assert!(create(&mut world, "Upper").is_empty());
    // A broken pattern falls back to `.*`.
    world.cfg.server.char_name_template = "[".into();
    assert!(create(&mut world, "lower").is_empty());
}

/// `RequestCharacterNameCreatable` runs the same two checks.
#[test]
fn the_name_creatable_probe_takes_the_same_checks() {
    let (mut world, ..) = combat_test_world();
    let probe = |world: &mut World, name: &str| {
        let mut rx = lobby(world);
        let mut w = PacketWriter::new();
        w.write_string(name);
        crate::game_loop::client::lobby::create::handle_request_character_name_creatable(
            world,
            9,
            &w.into_bytes(),
        );
        drain(&mut rx)
    };
    let invalid = server_packets::ex_is_char_name_creatable(4);
    assert_eq!(probe(&mut world, "Ⅻ"), vec![invalid.clone()]);
    assert_eq!(probe(&mut world, ""), vec![invalid.clone()]);
    world.cfg.server.char_name_template = "[A-Z][a-z]*".into();
    assert_eq!(probe(&mut world, "lower"), vec![invalid]);
    assert!(probe(&mut world, "Upper").is_empty(), "asked of the DB");
}

// --- §3: movement --------------------------------------------------------------

/// `updatePosition`: each tick the mover covers `speed / 10` divided by the
/// distance left minus its collision radius, as a fraction of what is left,
/// truncating the accurate position; it arrives once that fraction passes 1,
/// a collision radius early.
#[test]
fn a_walk_closes_by_a_fraction_of_what_is_left_and_arrives_early() {
    use data::model::components::space::Collision;
    use data::model::components::stats::Speeds;
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, ME, 1000, 1000, 0);
    let speed = world
        .objects
        .get_component::<Speeds>(&ME)
        .map(Speeds::move_speed)
        .expect("speeds");
    // The test template has no collision radius; give it one, so the
    // early arrival shows.
    let radius = 9.0;
    world
        .objects
        .get_component_mut::<Collision>(&ME)
        .expect("collision")
        .radius = radius;
    crate::game_loop::space::position::requests::handle_move_to_location(
        &mut world,
        1,
        &move_body((1300, 1000, 0), (1000, 1000, 0), 1),
    );
    // Java's arithmetic, step by step.
    let mut acc = 1000.0_f64;
    let mut ticks = 0;
    loop {
        ticks += 1;
        advance_world(&mut world, 1);
        let dx = 1300.0 - acc;
        let delta = (dx.abs() - radius).max(0.00001);
        let fraction = if delta > 1.0 {
            speed / 10.0 / delta
        } else {
            f64::MAX
        };
        let x = world.objects.get_component::<Position>(&ME).unwrap().x;
        if fraction > 1.0 {
            assert_eq!(x, 1300, "placed on the destination");
            assert!(!world.objects.has_component::<Movement>(&ME), "arrived");
            break;
        }
        acc += dx * fraction;
        assert_eq!(x, acc as i32, "tick {ticks}");
        assert!(world.objects.has_component::<Movement>(&ME));
    }
    let linear = (3000.0 / speed).ceil() as u64;
    assert!(
        ticks < linear,
        "{ticks} ticks, the plain walk takes {linear}"
    );
}

/// `moveToLocation` with an offset: `x = curX + (int) (distance * cos)` —
/// the offset destination is truncated toward zero, not rounded.
#[test]
fn the_offset_destination_is_truncated() {
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, ME, 1000, 1000, 0);
    add_test_npc(&mut world, MOB, 25_901, "Monster", 10, 900, 993, 0);
    let mover = crate::game_loop::combat::combatant(&world, ME).unwrap();
    let target = crate::game_loop::combat::combatant(&world, MOB).unwrap();
    let (x, y, _, _) = crate::game_loop::combat::pawn_destination(&mover, &target, 50.0).unwrap();
    // distance √10049 ≈ 100.24, walked 55.24: (−55.11, −3.86).
    assert_eq!((x, y), (945, 997), "rounding would give y 996");
}

// --- §5: boot order --------------------------------------------------------------

/// Java loads `ClanTable` before `ClanHallData`: a lease already due at boot
/// is checked against a known clan. The port arms the lease checks (and the
/// other residence payments) when the clans land, not with the halls.
#[test]
fn a_hall_lease_check_waits_for_the_clans() {
    let (mut world, _db, _l) = combat_test_world();
    world.data.clan_halls = data::clan_hall_data::load_clan_halls(data::DIST_GAME).into();
    let lease_checks = |world: &World| {
        world
            .scheduler
            .pending_tasks_for_test()
            .into_iter()
            .filter(|t| {
                matches!(
                    t,
                    crate::game_loop::scheduler::ScheduledTask::ClanHallLeaseCheck { hall_id: 27 }
                )
            })
            .count()
    };
    handle_db_event(
        &mut world,
        DbEvent::ClanHallsLoaded {
            rows: vec![db::ClanHallRow {
                id: 27,
                owner_id: 500,
                paid_until: 1,
            }],
        },
    );
    assert_eq!(lease_checks(&world), 0, "not with the halls");
    handle_db_event(
        &mut world,
        DbEvent::ClansLoaded {
            clans: vec![],
            wars: vec![],
            crests: vec![],
            recruit_clans: vec![],
            recruit_waiting: vec![],
            recruit_applicants: vec![],
            notices: vec![],
        },
    );
    assert_eq!(lease_checks(&world), 1, "armed with the clans");
}
