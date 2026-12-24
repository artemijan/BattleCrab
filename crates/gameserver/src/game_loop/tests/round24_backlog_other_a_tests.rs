//! Round 24 backlog, first half of "Other"
//! (`docs/salvation/parity-audit-2026-12-24-round24-backlog-other-a.md`).

use super::*;

use crate::data::item_data::kinds::{ItemKind, WeaponType};
use crate::model::components::combat::AttackState;
use crate::model::components::space::InstanceId;
use crate::model::inventory::Inventory;
use crate::network::server_packets::sm_ids;

/// An aggressive monster that would notice anyone in range.
fn watcher(world: &mut World, id: i32) {
    let mut t = crate::data::npc_data::default_template(id);
    t.type_name = "Monster".into();
    t.name = "Watcher".into();
    t.level = 20;
    t.base_hp_max = 500.0;
    t.is_aggressive = true;
    t.aggro_range = 450;
    t.collision_radius = 10.0;
    world.data.npc_data.insert_for_test(t);
}

/// The aggro scan uses the object form of `canSeeTarget` (and Java's
/// `forEachVisibleObjectInRange` skips other instances): a player standing
/// in range but in another instance is not noticed.
#[test]
fn the_aggro_scan_does_not_see_into_another_instance() {
    const MOB_ID: i32 = 45100;
    for (instance, noticed) in [(0, true), (7, false)] {
        let (mut world, _db, _l) = combat_test_world();
        watcher(&mut world, MOB_ID);
        let _out = ingame_caster(&mut world, 1, 5001, 0, 0);
        if instance != 0 {
            world.objects.add_components(&5001, InstanceId(instance));
        }
        add_test_npc(&mut world, NPC_OID, MOB_ID, "Monster", 20, 300, 0, 0);
        // `global_aggro` starts at -10 and climbs once a think.
        advance_world(&mut world, 120);
        assert_eq!(
            hate_on(&world, NPC_OID, 5001) > 0.0,
            noticed,
            "instance {instance}"
        );
    }
}

/// `stopAllTasks` → `stopFameTask`: a firing of the siege fame chain whose
/// generation is no longer the armed one (an earlier session's) does
/// nothing, not even end the current chain.
#[test]
fn a_stale_siege_fame_firing_does_nothing() {
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, 5002, 0, 0, 0);
    world.siege_fame_armed.insert(5002, 9);
    crate::game_loop::siege::handle_siege_fame(&mut world, 5002, 8);
    assert_eq!(
        world.siege_fame_armed.get(&5002),
        Some(&9),
        "the current chain is untouched by the old one's firing"
    );
    // The current chain's own firing, out of the siege, ends it.
    crate::game_loop::siege::handle_siege_fame(&mut world, 5002, 9);
    assert!(!world.siege_fame_armed.contains_key(&5002));
}

const ARCHER: i32 = 5003;
const BOW_ID: i32 = 8300;

/// A player holding a bow, mid-swing (seq 5), hit for 10 by an NPC.
fn archer_hit(cancel_by_hit: (bool, bool)) -> (World, Vec<Vec<u8>>) {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, ARCHER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 45101, "Monster", 20, 50, 0, 0);
    world
        .data
        .item_data
        .insert_for_test(super::skill_shield_tests::gear(
            BOW_ID,
            ItemKind::Weapon,
            crate::data::item_data::SLOT_LR_HAND,
        ));
    world
        .data
        .item_data
        .set_weapon_type_for_test(BOW_ID, WeaponType::Bow);
    {
        let World { objects, data, .. } = &mut world;
        let inv = objects.get_component_mut::<Inventory>(&ARCHER).unwrap();
        let oid = inv.add_item(&data.item_data, 0x5100_0003, BOW_ID, 1);
        inv.equip_item(
            &data.item_data,
            oid,
            crate::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
        );
    }
    let tick = world.tick;
    world.objects.add_components(
        &ARCHER,
        AttackState {
            attack_end_tick: tick + 10,
            swing_seq: 5,
            ..Default::default()
        },
    );
    world.cfg.character.alt_game_cancel_cast = cancel_by_hit.0;
    world.cfg.character.alt_game_cancel_bow = cancel_by_hit.1;
    *world.rng.borrow_mut() = rand::SeedableRng::seed_from_u64(7);
    // Every roll the hit makes lands low, the break roll included.
    world.force_rolls([0; 8]);
    drain(&mut rx);
    crate::game_loop::combat::apply_attack_hit(
        &mut world,
        NPC_OID,
        ARCHER,
        10.0,
        crate::game_loop::combat::DamageHit::default(),
    );
    let pkts = drain(&mut rx);
    (world, pkts)
}

/// `calcAtkBreak`'s bow branch: with `AltGameCancelByHit = bow` a hit on an
/// archer mid-swing breaks the swing (`breakAttack`: aborted, "Your attack
/// has failed"); with the dist's `cast` the bow swing is never broken.
#[test]
fn a_hit_breaks_a_bow_swing_only_with_the_bow_setting() {
    let seq = |w: &World| {
        w.objects
            .get_component::<AttackState>(&ARCHER)
            .unwrap()
            .swing_seq
    };

    let (world, pkts) = archer_hit((false, true));
    assert_eq!(seq(&world), 6, "the swing in flight is aborted");
    assert!(has_system_message(&pkts, sm_ids::YOUR_ATTACK_HAS_FAILED));

    let (world, pkts) = archer_hit((true, false));
    assert_eq!(seq(&world), 5, "`cast` leaves a bow swing alone");
    assert!(!has_system_message(&pkts, sm_ids::YOUR_ATTACK_HAS_FAILED));
}

/// "Verify destination": a player's direct walk takes the geodata floor's
/// z, not the client's.
#[test]
fn a_players_walk_takes_the_geodata_floor() {
    let (mut world, ..) = test_world();
    install_wall_region(&mut world);
    let _rx = ingame_player(&mut world, 1, 5004, 8, 16008, 0);
    world
        .objects
        .get_component_mut::<Speeds>(&5004)
        .unwrap()
        .run_spd = 100.0;
    world
        .objects
        .get_component_mut::<Speeds>(&5004)
        .unwrap()
        .running = true;
    handle_move_to_location(
        &mut world,
        1,
        &move_body((100, 16008, 50), (8, 16008, 0), 1),
    );
    let md = world
        .objects
        .get_component::<Movement>(&5004)
        .map(|m| m.0.clone())
        .expect("the walk started");
    assert_eq!((md.dest_x, md.dest_y, md.dest_z), (100, 16008, 0));
}

/// `updatePosition`: "Broadcast MoveToLocation on arrived" — the walker and
/// everyone around get one more `MoveToLocation` whose start and end are
/// the spot reached.
#[test]
fn arriving_broadcasts_a_move_to_location_sync() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, 5005, 0, 0, 0);
    world
        .objects
        .get_component_mut::<Speeds>(&5005)
        .unwrap()
        .run_spd = 100.0;
    world
        .objects
        .get_component_mut::<Speeds>(&5005)
        .unwrap()
        .running = true;
    handle_move_to_location(&mut world, 1, &move_body((200, 0, 0), (0, 0, 0), 1));
    assert!(world.objects.has_component::<Movement>(&5005));
    drain(&mut rx);
    advance_world(&mut world, 40);
    assert!(!world.objects.has_component::<Movement>(&5005), "arrived");
    let sync = server_packets::move_to_location(5005, 200, 0, 0, 200, 0, 0);
    assert!(
        drain(&mut rx).contains(&sync.to_vec()),
        "the arrival sync reached the walker"
    );
}

/// "Prevent attackables teleporting to another ground layer while moving":
/// a monster whose step would change z by more than 300 is put back on its
/// spawn instead, its aggro list cleared.
#[test]
fn a_monster_jumping_layers_mid_walk_goes_home() {
    let (mut world, ..) = test_world();
    add_test_npc(&mut world, NPC_OID, 45102, "Monster", 20, 1000, 1000, 0);
    add_hate(&mut world, NPC_OID, 77, 5.0, 5.0);
    let tick = world.tick;
    world.objects.add_components(
        &NPC_OID,
        Movement(crate::model::movement::MoveData {
            start_x: 1000,
            start_y: 1000,
            start_z: 0,
            dest_x: 1100,
            dest_y: 1000,
            dest_z: 2000,
            start_tick: tick,
            total_ticks: 4,
            speed: 100.0,
            geo_path: None,
            progress: None,
            last_broadcast_tick: None,
        }),
    );
    // Halfway along the leg the z would jump by 1000.
    if let Some(pos) = world.objects.get_component_mut::<Position>(&NPC_OID) {
        pos.x = 1050;
        pos.z = 0;
    }
    world.tick += 2;
    crate::game_loop::space::visibility::movement_tick(&mut world);
    let pos = *world.objects.get_component::<Position>(&NPC_OID).unwrap();
    assert_eq!(
        (pos.x, pos.y, pos.z),
        (1000, 1000, 5),
        "back on the spawn (teleToLocation's z + 5)"
    );
    assert!(!world.objects.has_component::<Movement>(&NPC_OID));
    assert_eq!(
        hate_on(&world, NPC_OID, 77),
        0.0,
        "the aggro list is cleared"
    );
}
