//! Round 15: residences, vehicles, minigames and the seasonal frame
//! (`parity-audit-2026-12-24-round15-residences-minigames-seasonal.md`).

use super::*;
use crate::game_loop::activities::monster_race;
use crate::game_loop::space::boats;
use crate::model::boat::{DockSchedule, DwellStage, Fare, RouteDef, VehiclePathPoint};
use crate::network::server_packets::opcodes;

/// `CastleManager.removeCirclet`: a member who is not logged in loses the
/// circlet from the database, as Java's offline branch does.
#[test]
fn an_offline_members_circlet_is_deleted_from_the_database() {
    let (mut world, _tx, mut db, _l) = test_world();
    const OFFLINE: i32 = 0x1000_0042;
    crate::game_loop::siege::treasury::remove_circlet(&mut world, OFFLINE, 1);
    assert!(drain_db(&mut db).iter().any(|c| matches!(
        c,
        db::DbCommand::DeleteOwnerItemsByItemId {
            owner_id: OFFLINE,
            item_id: 6838,
        }
    )));
    // No castle, no circlet, nothing sent.
    crate::game_loop::siege::treasury::remove_circlet(&mut world, OFFLINE, 0);
    assert!(drain_db(&mut db).is_empty());
}

fn harbor(x: i32, y: i32) -> VehiclePathPoint {
    VehiclePathPoint {
        x,
        y,
        z: -3600,
        move_speed: 200,
        rotation_speed: 800,
        dock: true,
        schedule: Some(0),
        starts_path: false,
    }
}

fn says(packets: &[Vec<u8>], msg_id: i32) -> bool {
    packets.iter().any(|p| {
        p.len() >= 17
            && p[0] == opcodes::SAY2
            && i32::from_le_bytes([p[13], p[14], p[15], p[16]]) == msg_id
    })
}

/// `BoatManager.broadcastPacketsToPlayers`: a harbor's announcements reach
/// everyone within `BoatBroadcastRadius` (20,000) of either harbor, not only
/// the regions next to it.
#[test]
fn ferry_announcements_reach_the_broadcast_radius() {
    let (mut world, _tx, _db, _l) = test_world();
    let mut near = ingame_player(&mut world, 41, 0x1000_0041, 13_000, 1000, -3600);
    let mut far = ingame_player(&mut world, 42, 0x1000_0043, 31_000, 1000, -3600);
    let route = world.boat_routes.register(RouteDef {
        waypoints: vec![harbor(-5000, 1000), harbor(1000, 1000)],
        schedules: vec![DockSchedule {
            char_id: 801,
            fare: Fare {
                ticket_item_id: 0,
                oust_x: 0,
                oust_y: 0,
                oust_z: 0,
            },
            voyage: vec![],
            busy: None,
            sound: None,
            stages: vec![DwellStage {
                messages: vec![7001],
                then_ms: 60_000,
            }],
        }],
    });
    boats::spawn_boat(&mut world, route, 0);
    assert!(says(&drain(&mut near), 7001), "12,000 from the harbor");
    assert!(
        !says(&drain(&mut far), 7001),
        "30,000 from the one, 36,000 from the other"
    );
}

/// The Monster Race reads a monster's lane as its index plus one, as Java's
/// every reader does: the dialog names `getMonsters()[lane - 1]`, so the
/// winner's lane must be the fastest index plus one (ties to the later lane).
#[test]
fn the_winning_lane_is_the_fastest_monsters_index_plus_one() {
    let (mut world, _tx, _db, _l) = test_world();
    world.cfg.general.allow_race = true;
    world.monster_race.race_number = 1;
    monster_race::tick(&mut world);
    let totals: Vec<i32> = world
        .monster_race
        .speeds
        .iter()
        .map(|s| s.iter().sum())
        .collect();
    let best = *totals.iter().max().unwrap();
    let index = totals.iter().rposition(|&t| t == best).unwrap();
    assert_eq!(world.monster_race.first, (index as i32 + 1, best));
}

fn system_messages(packets: &[Vec<u8>]) -> Vec<i16> {
    packets
        .iter()
        .filter(|p| p[0] == opcodes::SYSTEM_MESSAGE)
        .map(|p| i16::from_le_bytes([p[1], p[2]]))
        .collect()
}

/// The race track hears the race through system messages (816, 824, …) and
/// the start through the two sounds, as Java's `Announcement` sends them.
#[test]
fn the_race_track_hears_system_messages_and_the_start_sounds() {
    let (mut world, _db, _l) = quest_test_world();
    world.data = dist::game_data_owned();
    world.cfg.general.allow_race = true;
    world.monster_race.race_number = 1;
    let mut rx = ingame_player(&mut world, 1, 0x1000_0044, 13_000, 182_000, -3550);
    drain(&mut rx);

    monster_race::tick(&mut world);
    let out = drain(&mut rx);
    assert_eq!(system_messages(&out), [816]);
    assert!(out.iter().any(|p| p[0] == opcodes::MON_RACE_INFO));
    assert!(!out.iter().any(|p| p[0] == opcodes::SAY2));

    world.monster_race.countdown = 900;
    monster_race::tick(&mut world);
    assert_eq!(system_messages(&drain(&mut rx)), [816, 819]);

    world.monster_race.countdown = 1080;
    monster_race::tick(&mut world);
    let out = drain(&mut rx);
    assert_eq!(system_messages(&out), [824]);
    assert_eq!(
        out.iter().filter(|p| p[0] == opcodes::PLAY_SOUND).count(),
        2
    );
}
