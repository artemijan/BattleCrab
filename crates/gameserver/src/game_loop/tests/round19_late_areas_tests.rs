//! Round 19: the late areas — Four Sepulchers, Venom, the Seed of
//! Annihilation's Maguens, Krateis' Cube's respawn
//! (`parity-audit-2026-12-24-round19-late-areas.md`).

use super::area_scripts_tests::{FS_HALL, fs_party, fs_world};
use super::arena_event_tests::{clock, cube};
use super::talking_island_tests::{PLAYER, SPOT, npc_here, ti_world};
use super::*;
use crate::game_loop::activities::four_sepulchers as fs;
use crate::game_loop::combat::death::player_do_die;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::quests;
use crate::scripts::ai::areas::rune::rune_castle::venom;
use data::model::components::skills::DisabledSkills;
use data::model::components::stats::Vitals;
use data::model::event::KrateisClock;

fn alive(world: &World, id: i32) -> Vec<i32> {
    let all = world.npcs_with_id(id).iter().copied();
    all.filter(|&oid| !is_dead(world, oid)).collect()
}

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
    world
        .objects
        .get_component_mut::<data::model::npc::Npc>(&keeper)
        .unwrap()
        .script_value = 1;

    assert!(matches!(
        fs::try_enter(&mut world, MANAGER, 5001, SIX_TO),
        fs::EnterOutcome::NotTime
    ));
    assert!(matches!(
        fs::try_enter(&mut world, MANAGER, 5001, FIVE_TO),
        fs::EnterOutcome::Ok
    ));
    let opened = world
        .objects
        .get_component::<data::model::npc::Npc>(&keeper)
        .unwrap()
        .script_value;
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
    let first = alive(&world, 18120);
    assert_eq!(first.len(), 1);
    world
        .objects
        .get_component_mut::<Vitals>(&first[0])
        .unwrap()
        .dead = true;
    world.force_rolls([0]);
    fs::handle_wave_check(&mut world, 1);
    assert_eq!(alive(&world, 18120).len(), 1, "the room fills again");
    assert_eq!(npc_count(&mut world, fs::KEY_CHEST), 0);
}

/// The goblet goes to each member on the quest, by their own quest, and not
/// twice.
#[test]
fn a_hall_boss_pays_goblets_by_each_members_own_quest() {
    let (mut world, _rxs) = sepulcher();
    for oid in [5001, 5002, 5003, 5004] {
        let p = world.objects.get_component_mut::<Position>(&oid).unwrap();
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
    let v = world.objects.get_component::<Vitals>(&b).unwrap();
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

fn venom_world() -> (World, i32) {
    let (mut world, _rx) = ti_world(80);
    let mut siege = data::model::siege::Siege::new(8);
    siege.control_tower_count = 5;
    world.sieges.insert(8, siege);
    venom::start(&mut world);
    let prisoner = alive(&world, 29054)[0];
    (world, prisoner)
}

fn locked(world: &World, venom: i32, skill: i32) -> bool {
    let key = crate::game_loop::skills::skill_by_id(world, skill, 1)
        .unwrap()
        .reuse_key();
    world
        .objects
        .get_component::<DisabledSkills>(&venom)
        .is_some_and(|d| d.0.get(&key).is_some_and(|&until| until > world.tick))
}

/// His teleports are his only in a siege, and after it he goes back to his
/// prison as he is.
#[test]
fn venom_teleports_only_in_a_siege_and_goes_back_wounded() {
    let (mut world, prisoner) = venom_world();
    assert!(locked(&world, prisoner, 4995) && locked(&world, prisoner, 4996));
    world.sieges.get_mut(&8).unwrap().in_progress = true;
    venom::on_siege_start(&mut world, 8);
    assert!(!locked(&world, prisoner, 4995) && !locked(&world, prisoner, 4996));

    let max = world
        .objects
        .get_component::<Vitals>(&prisoner)
        .unwrap()
        .max_hp;
    world
        .objects
        .get_component_mut::<Vitals>(&prisoner)
        .unwrap()
        .cur_hp = f64::from(max) / 2.0;
    world.sieges.get_mut(&8).unwrap().in_progress = false;
    venom::on_siege_finish(&mut world, 8);
    assert_eq!(alive(&world, 29054), vec![prisoner], "the same Venom");
    let hp = world
        .objects
        .get_component::<Vitals>(&prisoner)
        .unwrap()
        .cur_hp;
    assert!(hp < f64::from(max), "still wounded");
    assert!(locked(&world, prisoner, 4995));
}

/// Those marked as they came into his sight go with the target of the mass
/// teleport when they stand by him.
#[test]
fn venoms_mass_teleport_takes_the_marked_along() {
    let (mut world, prisoner) = venom_world();
    world.sieges.get_mut(&8).unwrap().in_progress = true;
    venom::on_siege_start(&mut world, 8);
    let other = PLAYER + 1;
    let _rx = ingame_player(&mut world, 2, other, SPOT.0 + 100, SPOT.1, SPOT.2);
    world.force_rolls([0]);
    quests::dispatch::notify_aggro_range_enter(&mut world, prisoner, 29054, other);
    quests::notify_spell_finished(&mut world, prisoner, 29054, 4996, PLAYER);
    let far = |world: &World, oid: i32| {
        let (x, y, _) = crate::game_loop::space::position::pos_of(world, oid).unwrap();
        f64::from(x - SPOT.0).hypot(f64::from(y - SPOT.1)) > 1000.0
    };
    assert!(far(&world, PLAYER), "the target is sent away");
    assert!(far(&world, other), "and the marked one beside him");
}

/// Nemo's Maguen comes as one summoned (`isSummonSpawn`).
#[test]
fn a_maguen_appears_as_one_summoned() {
    let (mut world, _rx) = ti_world(85);
    let nemo = npc_here(&mut world, 32735);
    event(&mut world, nemo, "Nemo", "summonMaguen");
    let maguen = alive(&world, 18839)[0];
    let npc = world
        .objects
        .get_component::<data::model::npc::Npc>(&maguen)
        .unwrap();
    assert!(npc.show_summon_animation);
}
