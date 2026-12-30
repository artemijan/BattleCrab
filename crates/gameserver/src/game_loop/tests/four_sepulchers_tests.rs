//! The Four Sepulchers, and Krateis' Cube's respawn.

use super::area_scripts_tests::{FS_HALL, fs_party, fs_world};
use super::arena_event_tests::{clock, cube};
use super::*;
use crate::game_loop::activities::four_sepulchers as fs;
use crate::game_loop::combat::death::player_do_die;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::quests;
use data::model::event::KrateisClock;

/// 12:55 on some day, and a minute earlier.
const FIVE_TO: i64 = 470_000 * 3_600_000 + 55 * 60_000;
const SIX_TO: i64 = FIVE_TO - 60_000;

const MANAGER: i32 = NPC_OID + 800;

fn sepulcher() -> (World, Vec<UnboundedReceiver<bytes::Bytes>>) {
    let (mut world, _db, _l) = fs_world();
    add_test_npc(
        &mut world,
        MANAGER,
        fs::CONQUEROR_MANAGER,
        "Folk",
        70,
        130,
        0,
        0,
    );
    let rxs = fs_party(&mut world, [5001, 5002, 5003, 5004]);
    (world, rxs)
}

/// Salvation's halls open in the last five minutes of the hour, and only
/// then; the chapel gatekeepers of the hall can open their gates again.
#[test]
fn the_sepulchers_let_people_in_at_five_to_the_hour() {
    let (mut world, _rxs) = sepulcher();
    world
        .data
        .npc_data
        .insert_for_test(data::npc_data::default_template(31925));
    let keeper = crate::game_loop::npc::spawn::spawn_npc_at(
        &mut world, 31925, FS_HALL.0, FS_HALL.1, -7218, 0,
    )
    .unwrap();
    world.comp_mut::<data::model::npc::Npc>(keeper).script_value = 1;

    assert!(matches!(
        fs::try_enter(&mut world, MANAGER, 5001, SIX_TO),
        fs::EnterOutcome::NotTime
    ));
    assert!(matches!(
        fs::try_enter(&mut world, MANAGER, 5001, FIVE_TO),
        fs::EnterOutcome::Ok
    ));
    let opened = world.comp::<data::model::npc::Npc>(keeper).script_value;
    assert_eq!(opened, 0, "the gatekeeper opens again");
    // The chest comes on the hour, five minutes on.
    advance_ticks(&mut world, 5 * 60 * 10 - 5);
    assert_eq!(npc_count(&mut world, fs::MYSTERIOUS_CHEST), 0);
    advance_ticks(&mut world, 10);
    assert_eq!(npc_count(&mut world, fs::MYSTERIOUS_CHEST), 1);
}

/// A cleared wave 2 fills the room again one time in two.
#[test]
fn a_cleared_second_room_may_fill_again() {
    let (mut world, _rxs) = sepulcher();
    world.four_sepulchers.progress[0] = 2;
    fs::spawn_next_wave(&mut world, 1);
    let first = living(&world, 18120);
    assert_eq!(first.len(), 1);
    world.vitals_mut(first[0]).dead = true;
    world.force_rolls([0]);
    fs::handle_wave_check(&mut world, 1);
    assert_eq!(living(&world, 18120).len(), 1, "the room fills again");
    assert_eq!(npc_count(&mut world, fs::KEY_CHEST), 0);
}

/// The goblet goes to each member on the quest, by their own quest, and not
/// twice.
#[test]
fn a_hall_boss_pays_goblets_by_each_members_own_quest() {
    let (mut world, _rxs) = sepulcher();
    for oid in [5001, 5002, 5003, 5004] {
        let p = world.position_mut(oid);
        (p.x, p.y, p.z) = (FS_HALL.0, FS_HALL.1, -7218);
    }
    // 5003 has no quest under way; 5004 already has the goblet.
    world
        .objects
        .get_component_mut::<model::components::social::Quests>(&5003)
        .unwrap()
        .0
        .clear();
    crate::game_loop::character::inventory::give_item_with_earned_message(
        &mut world, 13, 5004, 7256, 1,
    );
    add_test_npc(
        &mut world,
        NPC_OID + 801,
        25346,
        "RaidBoss",
        80,
        FS_HALL.0,
        FS_HALL.1,
        -7218,
    );
    quests::notify_kill(&mut world, 5001, NPC_OID + 801, 25346, false);
    assert_eq!(item_count(&world, 5001, 7256), 1);
    assert_eq!(item_count(&world, 5002, 7256), 1);
    assert_eq!(item_count(&world, 5003, 7256), 0, "not on the quest");
    assert_eq!(item_count(&world, 5004, 7256), 1, "not twice");
}

/// `respawnEffects`: the fallen get up with the config respawn shares, not
/// whole.
#[test]
fn the_cube_raises_the_fallen_by_the_respawn_shares() {
    let (mut world, _, who, _rx) = cube(2);
    clock(&mut world, KrateisClock::Close);
    clock(&mut world, KrateisClock::Prepare);
    advance_ticks(&mut world, 111);
    let (a, b) = (who[0], who[1]);
    player_do_die(&mut world, b, a);
    // Tick by tick, so that no regeneration comes between.
    let land = |world: &mut World| {
        let client = crate::game_loop::helpers::client_for_player(world, b).unwrap();
        crate::game_loop::death::handle_appearing(world, client);
    };
    land(&mut world);
    for _ in 0..200 {
        advance_ticks(&mut world, 1);
        land(&mut world);
        if !is_dead(&world, b) {
            break;
        }
    }
    assert!(!is_dead(&world, b), "up");
    let v = world.vitals(b);
    let share = world.cfg.character.respawn_restore_hp / 100.0;
    assert!(share < 0.9);
    let max = f64::from(v.max_hp);
    assert!(
        v.cur_hp >= max * share - 1.0 && v.cur_hp < max * 0.9,
        "{} of {}, not whole",
        v.cur_hp,
        v.max_hp
    );
}
