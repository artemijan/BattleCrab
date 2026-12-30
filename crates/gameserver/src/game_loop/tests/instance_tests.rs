//! Instances (G27) slice 1: id allocation + cross-instance invisibility.

use super::*;

use data::model::components::space::InstanceId;
use network::server_packets::opcodes;

#[test]
fn instance_manager_allocates_unique_ids() {
    let (mut world, _tx, _db, _l) = test_world();
    let a = world.instances.create(0);
    let b = world.instances.create(0);
    assert_ne!(a, b, "distinct ids");
    assert!(a >= 1 && b >= 1, "0 is reserved for the overworld");
    assert!(world.instances.contains(a) && world.instances.contains(b));

    world.instances.destroy(a);
    assert!(!world.instances.contains(a), "destroyed");
    assert!(world.instances.contains(b), "the other survives");
}

fn saw_char_info(packets: &[Vec<u8>]) -> bool {
    packets
        .iter()
        .any(|p| p.first() == Some(&opcodes::CHAR_INFO))
}

#[test]
fn players_share_visibility_only_within_an_instance() {
    let (mut world, _tx, _db, _l) = test_world();
    // Two players standing on the exact same spot.
    let mut rx_a = ingame_player(&mut world, 1, 100, 1000, 1000, 0);
    let _rx_b = ingame_player(&mut world, 2, 200, 1000, 1000, 0);

    // Same instance (both overworld) → they see each other on enter.
    visibility::on_enter_world(&world, 1, 100);
    assert!(
        saw_char_info(&drain(&mut rx_a)),
        "same instance: CharInfo exchanged"
    );

    // Move A into a private instance → no cross-instance CharInfo.
    world.objects.add_components(&100, InstanceId(7));
    visibility::on_enter_world(&world, 1, 100);
    assert!(
        !saw_char_info(&drain(&mut rx_a)),
        "different instances: invisible to each other"
    );
}

fn saw_npc_info(packets: &[Vec<u8>]) -> bool {
    packets
        .iter()
        .any(|p| p.first() == Some(&opcodes::NPC_INFO))
}

#[test]
fn npcs_are_visible_only_within_their_instance() {
    let (mut world, _tx, _db, _l) = test_world();
    add_test_npc(&mut world, 800, 30001, "Folk", 5, 1000, 1000, 0);
    let mut rx = ingame_player(&mut world, 1, 100, 1000, 1000, 0);

    // Player in a private instance, NPC in the overworld → NPC hidden.
    world.objects.add_components(&100, InstanceId(3));
    visibility::on_enter_world(&world, 1, 100);
    assert!(
        !saw_npc_info(&drain(&mut rx)),
        "an instanced player doesn't see overworld NPCs"
    );

    // Move the NPC into the same instance → now visible.
    world.objects.add_components(&800, InstanceId(3));
    visibility::on_enter_world(&world, 1, 100);
    assert!(
        saw_npc_info(&drain(&mut rx)),
        "a same-instance NPC is visible"
    );
}

// ---- slice 4: instance lifecycle (create → enter → exit → destroy) ----

use crate::game_loop::helpers::instance_of;
use crate::game_loop::space::instances;
use data::instance_data::{ExitType, InstanceTemplate, SpawnGroup, TemplateSpawn};
use data::model::door::Door;

/// Register an NPC template so `spawn_npc_at` resolves it, then seed an
/// instance template with a default group (one NPC) and a non-default group
/// (one NPC) — plus an enter location and an ORIGIN exit.
fn seed_instance_template(world: &mut World, template_id: i32, npc_id: i32) {
    if world.data.npc_data.get(npc_id).is_none() {
        world
            .data
            .npc_data
            .insert_for_test(data::npc_data::default_template(npc_id));
    }
    world
        .data
        .instance_templates
        .insert_for_test(InstanceTemplate {
            id: template_id,
            name: Some("Test Instance".into()),
            max_worlds: -1,
            duration_min: -1,
            empty_destroy_min: 0,
            enter_type: data::instance_data::EnterType::Fixed,
            enter_locations: vec![(5000, 5000, 100, 0)],
            conditions: Vec::new(),
            reenter: Vec::new(),
            reenter_type: Default::default(),
            remove_buffs: false,
            is_pvp: false,
            params: Default::default(),
            exit: ExitType::Origin,
            doors: vec![],
            groups: vec![
                SpawnGroup {
                    name: "default".into(),
                    spawn_by_default: true,
                    territories: Vec::new(),
                    banned_territories: Vec::new(),
                    npcs: vec![TemplateSpawn {
                        npc_id,
                        x: 5000,
                        y: 5000,
                        z: 100,
                        heading: 0,
                        count: 1,
                        respawn_secs: 0,
                        respawn_random_secs: 0,
                        in_territory: false,
                        parameters: Default::default(),
                        minions: Vec::new(),
                        spawn_animation: false,
                    }],
                },
                SpawnGroup {
                    name: "onDemand".into(),
                    spawn_by_default: false,
                    territories: Vec::new(),
                    banned_territories: Vec::new(),
                    npcs: vec![TemplateSpawn {
                        npc_id,
                        x: 5100,
                        y: 5100,
                        z: 100,
                        heading: 0,
                        count: 1,
                        respawn_secs: 0,
                        respawn_random_secs: 0,
                        in_territory: false,
                        parameters: Default::default(),
                        minions: Vec::new(),
                        spawn_animation: false,
                    }],
                },
            ],
        });
}

use crate::game_loop::net::broadcast::broadcast_to_others;
use data::door_data::{DoorOpenMethod, DoorTemplate};
use data::model::components::space::InstanceDoorOpen;

const TEST_DOOR_ID: i32 = 24190001;

/// The copies shut the way each in its own instance from the start.
#[test]
fn an_instance_door_shuts_its_own_way_alone() {
    let (mut world, _tx, _db, _l) = test_world();
    seed_door_template(&mut world);
    let template = DoorTemplate {
        node_x: [998, 1002, 1002, 998],
        node_y: [950, 950, 1050, 1050],
        node_z: -50,
        open_by_default: true,
        ..world.data.door_data.get(TEST_DOOR_ID).unwrap().clone()
    };
    crate::game_loop::npc::doors::spawn_door_for_test(&mut world, template);
    let mut instance = door_template_with_door(912);
    instance.doors[0].open_by_default = Some(false);
    world.data.instance_templates.insert_for_test(instance);
    let a = instances::create_from_template(&mut world, 912).expect("instance a");
    let b = instances::create_from_template(&mut world, 912).expect("instance b");
    let free = |world: &World, instance| {
        let geo = world.geo.within(instance);
        geo.can_see_target(900, 1000, 0, 1100, 1000, 0)
    };
    assert!(free(&world, 0) && !free(&world, a) && !free(&world, b));
    instances::open_close_door(&mut world, a, TEST_DOOR_ID, true);
    assert!(free(&world, a) && !free(&world, b));
}

/// Register a door template (closed by default) so instance door copies resolve
/// their coordinates, and add it to instance template 910's doorlist.
fn seed_door_template(world: &mut World) {
    world.data.door_data.insert_for_test(DoorTemplate {
        id: TEST_DOOR_ID,
        name: "test_door".into(),
        node_x: [1000; 4],
        node_y: [1000; 4],
        node_z: 0,
        height: 150,
        collision_radius: 20,
        check_collision: true,
        x: 1000,
        y: 1000,
        z: 0,
        hp_max: 100,
        p_def: 0,
        m_def: 0,
        targetable: false,
        show_hp: false,
        open_by_default: false,
        open_method: DoorOpenMethod::None,
        open_time: 0,
        close_time: -1,
        random_time: 0,
        is_wall: false,
    });
}

fn door_template_with_door(template_id: i32) -> InstanceTemplate {
    InstanceTemplate {
        id: template_id,
        name: Some("Doored".into()),
        max_worlds: -1,
        duration_min: -1,
        empty_destroy_min: 0,
        enter_type: data::instance_data::EnterType::Fixed,
        enter_locations: vec![(1000, 1000, 0, 0)],
        conditions: Vec::new(),
        reenter: Vec::new(),
        reenter_type: Default::default(),
        remove_buffs: false,
        is_pvp: false,
        params: Default::default(),
        exit: ExitType::Origin,
        doors: vec![data::instance_data::TemplateDoor {
            id: TEST_DOOR_ID,
            open_by_default: None,
        }],
        groups: vec![],
    }
}

#[test]
fn instance_doors_are_private_copies_toggled_independently() {
    let (mut world, _tx, _db, _l) = test_world();
    seed_door_template(&mut world);
    world
        .data
        .instance_templates
        .insert_for_test(door_template_with_door(910));

    let a = instances::create_from_template(&mut world, 910).expect("instance a");
    let b = instances::create_from_template(&mut world, 910).expect("instance b");

    // Each instance spawned its own private door copy, tagged into it and
    // closed by default.
    let door_a = world.instances.get(a).unwrap().doors[0];
    let door_b = world.instances.get(b).unwrap().doors[0];
    assert_ne!(door_a, door_b, "distinct door objects");
    assert_eq!(instance_of(&world, door_a), a);
    assert!(
        !world
            .objects
            .get_component::<InstanceDoorOpen>(&door_a)
            .unwrap()
            .0,
        "starts closed (template default)"
    );

    // Opening A's door leaves B's — and the shared collision grid — untouched.
    instances::open_close_door(&mut world, a, TEST_DOOR_ID, true);
    assert!(
        world
            .objects
            .get_component::<InstanceDoorOpen>(&door_a)
            .unwrap()
            .0,
        "A's door opened"
    );
    assert!(
        !world
            .objects
            .get_component::<InstanceDoorOpen>(&door_b)
            .unwrap()
            .0,
        "B's copy of the same door id stays closed"
    );
    assert!(
        !world.geo.doors.is_open(TEST_DOOR_ID),
        "the global collision grid is never touched by an instance door"
    );
}

#[test]
fn destroying_an_instance_despawns_its_doors() {
    let (mut world, _tx, _db, _l) = test_world();
    seed_door_template(&mut world);
    world
        .data
        .instance_templates
        .insert_for_test(door_template_with_door(911));

    let iid = instances::create_from_template(&mut world, 911).expect("instance");
    let door = world.instances.get(iid).unwrap().doors[0];
    assert!(world.objects.get_component::<Door>(&door).is_some());

    instances::destroy(&mut world, iid);
    assert!(
        world.objects.get_component::<Door>(&door).is_none(),
        "the instance's door copy was despawned"
    );
}

#[test]
fn create_from_template_spawns_only_the_default_group() {
    let (mut world, _tx, _db, _l) = test_world();
    seed_instance_template(&mut world, 900, 30001);

    let iid = instances::create_from_template(&mut world, 900).expect("template exists");
    let inst = world.instances.get(iid).expect("live");
    // Only the spawn_by_default group populated (1 NPC, not 2).
    assert_eq!(inst.npcs.len(), 1, "the on-demand group stays dormant");

    // The spawned NPC is tagged into this instance.
    let npc_oid = inst.npcs[0];
    assert_eq!(
        instance_of(&world, npc_oid),
        iid,
        "NPC lives in the instance"
    );

    // An unknown template id yields nothing.
    assert!(instances::create_from_template(&mut world, 99999).is_none());
}

#[test]
fn enter_then_exit_round_trips_position_and_membership() {
    let (mut world, _tx, _db, _l) = test_world();
    seed_instance_template(&mut world, 900, 30001);
    let _rx = ingame_player(&mut world, 1, 100, 1000, 1000, 0);

    let iid = instances::create_from_template(&mut world, 900).expect("template");

    instances::enter(&mut world, 100, iid);
    assert_eq!(instance_of(&world, 100), iid, "player is inside");
    assert_eq!(world.instances.member_count(iid), 1);
    let pos = world
        .objects
        .get_component::<Position>(&100)
        .expect("position");
    assert_eq!((pos.x, pos.y), (5000, 5000), "teleported to enter location");

    instances::exit(&mut world, 100);
    assert_eq!(instance_of(&world, 100), 0, "back in the overworld");
    assert_eq!(world.instances.member_count(iid), 0);
    let pos = world
        .objects
        .get_component::<Position>(&100)
        .expect("position");
    assert_eq!(
        (pos.x, pos.y),
        (1000, 1000),
        "ORIGIN exit returns to the entry spot"
    );
}

#[test]
fn destroy_ousts_members_and_despawns_npcs() {
    let (mut world, _tx, _db, _l) = test_world();
    seed_instance_template(&mut world, 900, 30001);
    let _rx = ingame_player(&mut world, 1, 100, 1000, 1000, 0);

    let iid = instances::create_from_template(&mut world, 900).expect("template");
    let npc_oid = world.instances.get(iid).unwrap().npcs[0];
    instances::enter(&mut world, 100, iid);

    instances::destroy(&mut world, iid);

    assert!(!world.instances.contains(iid), "instance is gone");
    assert_eq!(instance_of(&world, 100), 0, "member ousted to overworld");
    let pos = world
        .objects
        .get_component::<Position>(&100)
        .expect("position");
    assert_eq!((pos.x, pos.y), (1000, 1000), "ousted back to entry spot");
    assert!(
        world
            .objects
            .get_component::<model::npc::Npc>(&npc_oid)
            .is_none(),
        "the instance's NPC was despawned"
    );
}

fn saw_delete_object(packets: &[Vec<u8>]) -> bool {
    packets
        .iter()
        .any(|p| p.first() == Some(&opcodes::DELETE_OBJECT))
}

/// An instanced NPC's despawn `DeleteObject` reaches same-instance players only
/// — the overworld player standing on the same spot never learns of it (G27
/// slice 6: NPC-lifecycle broadcasts are instance-scoped).
#[test]
fn instanced_npc_despawn_reaches_only_the_instance() {
    let (mut world, _tx, _db, _l) = test_world();
    add_test_npc(&mut world, 800, 30001, "Folk", 5, 1000, 1000, 0);
    world.objects.add_components(&800, InstanceId(7));

    let mut rx_in = ingame_player(&mut world, 1, 100, 1000, 1000, 0);
    world.objects.add_components(&100, InstanceId(7));
    let mut rx_out = ingame_player(&mut world, 2, 200, 1000, 1000, 0); // overworld
    drain(&mut rx_in);
    drain(&mut rx_out);

    let region = world
        .objects
        .get_component::<model::components::space::RegionCell>(&800)
        .expect("npc region")
        .0;
    crate::game_loop::npc::death::despawn_npc(&mut world, 800, region);

    assert!(
        saw_delete_object(&drain(&mut rx_in)),
        "the same-instance player sees the despawn"
    );
    assert!(
        !saw_delete_object(&drain(&mut rx_out)),
        "the overworld player on the same spot does not"
    );
}

#[test]
fn empty_check_destroys_only_when_still_empty() {
    let (mut world, _tx, _db, _l) = test_world();
    seed_instance_template(&mut world, 900, 30001);
    let _rx = ingame_player(&mut world, 1, 100, 1000, 1000, 0);

    let iid = instances::create_from_template(&mut world, 900).expect("template");
    instances::enter(&mut world, 100, iid);
    instances::exit(&mut world, 100); // arms the empty check

    // A member re-entered during the grace period → the check spares it.
    instances::enter(&mut world, 100, iid);
    instances::handle_empty_check(&mut world, iid);
    assert!(world.instances.contains(iid), "occupied: not destroyed");

    // Empty again → the check tears it down.
    instances::exit(&mut world, 100);
    instances::handle_empty_check(&mut world, iid);
    assert!(!world.instances.contains(iid), "empty: destroyed");
}

#[test]
fn broadcast_is_scoped_to_the_instance() {
    let (mut world, _tx, _db, _l) = test_world();
    let mut rx_a = ingame_player(&mut world, 1, 100, 1000, 1000, 0);
    let mut rx_b = ingame_player(&mut world, 2, 200, 1000, 1000, 0);
    let mut rx_c = ingame_player(&mut world, 3, 300, 1000, 1000, 0);
    // A and C share instance 7; B stays in the overworld.
    world.objects.add_components(&100, InstanceId(7));
    world.objects.add_components(&300, InstanceId(7));
    for rx in [&mut rx_a, &mut rx_b, &mut rx_c] {
        drain(rx);
    }

    broadcast_to_others(&world, 100, &[0xAB, 0xCD]);

    assert_eq!(
        drain(&mut rx_c),
        [vec![0xAB, 0xCD]],
        "the other member of the instance hears it"
    );
    assert!(
        drain(&mut rx_b).is_empty(),
        "an overworld player receives nothing from an instanced broadcaster"
    );
    assert!(drain(&mut rx_a).is_empty(), "nor does the sender");
}
