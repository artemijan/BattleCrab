use super::*;

#[test]
fn siege_doors_close_on_start_and_breach_on_damage() {
    use data::door_data::DoorOpenMethod;
    use model::door::Door;
    let (mut world, ..) = test_world();
    insert_siege_zone(&mut world, 3, 0, 1000, -1000, 1000);
    world.sieges.insert(3, siege_with_attacker(3));
    let door = crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(24_190_001, DoorOpenMethod::None),
    );
    crate::game_loop::npc::doors::open_door(&mut world, door);
    assert!(world.geo.doors.is_open(24_190_001), "door starts open");

    crate::game_loop::siege::start_siege(&mut world, 3, 0);
    assert!(
        !world.geo.doors.is_open(24_190_001),
        "siege closes the gate"
    );
    assert_eq!(world.comp::<Door>(door).current_hp, 1000, "gate at full HP");

    assert!(
        crate::game_loop::siege::damage_door(&mut world, door, 1000),
        "breached this hit"
    );
    assert_eq!(world.comp::<Door>(door).current_hp, 0, "gate destroyed");
    assert!(
        !world.geo.doors.is_open(24_190_001),
        "a broken gate is not opened"
    );
    assert!(
        !world
            .geo
            .doors
            .check_doors_between(0, (90, 0, -50), (110, 0, -50), false),
        "a broken gate lets everyone through"
    );
    assert!(
        !crate::game_loop::siege::damage_door(&mut world, door, 500),
        "already breached"
    );

    crate::game_loop::siege::end_siege(&mut world, 3);
    let d = world.comp::<Door>(door);
    assert_eq!(d.current_hp, 1000, "revived to full HP");
    assert!(!world.geo.doors.is_open(24_190_001), "and closed");
}

fn gate_in_the_siege_zone(siege_runs: bool, hp: i32) -> (World, i32) {
    let (mut world, ..) = combat_test_world();
    insert_siege_zone(&mut world, 3, 0, 2000, -1000, 1000);
    if siege_runs {
        let mut siege = model::siege::Siege::new(3);
        siege.in_progress = true;
        world.sieges.insert(3, siege);
    }
    let gate = crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(24_190_001, data::door_data::DoorOpenMethod::None),
    );
    world.comp_mut::<model::door::Door>(gate).current_hp = hp;
    (world, gate)
}

#[track_caller]
fn gate_selected_from(x: i32) -> (World, i32, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, gate) = gate_in_the_siege_zone(true, 50);
    let mut rx = ingame_caster(&mut world, 1, 3001, x, 0);
    select_the_gate(&mut world, gate);
    drain(&mut rx);
    (world, gate, rx)
}

#[track_caller]
fn select_the_gate(world: &mut World, gate: i32) {
    handle_action(world, 1, &action_body(gate, 0));
    assert_eq!(world.comp::<TargetRef>(3001).0, Some(gate), "door targeted");
}

#[test]
fn siege_door_can_be_targeted_and_breached_by_attack() {
    use model::door::Door;
    let (mut world, door, mut rx) = gate_selected_from(80);

    handle_attack_request(&mut world, 1, &attack_request_body(door));
    let pkts = drain(&mut rx);
    assert!(
        pkts.iter().any(|p| p[0] == server_packets::opcodes::ATTACK),
        "swing broadcast"
    );
    advance_ticks(&mut world, 20);
    assert!(
        world.comp::<Door>(door).current_hp < 50,
        "gate took damage at hit time"
    );

    let broken = |world: &World| world.comp::<Door>(door).current_hp == 0;
    for _ in 0..40 {
        if broken(&world) {
            break;
        }
        advance_world(&mut world, 20);
    }
    assert_eq!(world.comp::<Door>(door).current_hp, 0, "gate destroyed");
    assert!(
        !world.geo.doors.is_open(24_190_001),
        "a gate broken in a siege stays shut"
    );
}

#[test]
fn siege_door_out_of_reach_chases_and_breaches() {
    use model::components::space::Movement;
    use model::door::Door;
    let (mut world, door, mut rx) = gate_selected_from(900);

    handle_attack_request(&mut world, 1, &attack_request_body(door));
    let start_x = world.position(3001).x;
    assert!(
        world.objects.has_component::<Movement>(&3001),
        "a chase leg starts toward the gate"
    );
    let pkts = drain(&mut rx);
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::MOVE_TO_PAWN),
        "MoveToPawn broadcast"
    );
    assert!(
        !pkts
            .iter()
            .any(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && sm_id(p) == server_packets::sm_ids::YOUR_TARGET_IS_OUT_OF_RANGE),
        "no out-of-range message — the player walks instead",
    );

    for _ in 0..80 {
        if world.comp::<Door>(door).current_hp == 0 {
            break;
        }
        advance_world(&mut world, 20);
    }
    let end_x = world.position(3001).x;
    assert!(
        end_x < start_x,
        "the player closed distance to the gate ({start_x} → {end_x})"
    );
    assert_eq!(
        world.comp::<Door>(door).current_hp,
        0,
        "gate breached after the chase"
    );
}

#[test]
fn a_second_click_attacks_a_door_only_under_siege() {
    use model::door::Door;
    for siege_runs in [true, false] {
        let (mut world, door) = gate_in_the_siege_zone(siege_runs, 5000);
        let hp = |world: &World| world.comp::<Door>(door).current_hp;
        let mut rx = ingame_caster(&mut world, 1, 3001, 80, 0);

        select_the_gate(&mut world, door);
        assert_eq!(hp(&world), 5000, "selecting doesn't damage");
        let swung = |pkts: &[Vec<u8>]| pkts.iter().any(|p| p[0] == server_packets::opcodes::ATTACK);
        assert!(!swung(&drain(&mut rx)), "nor swings");
        assert_eq!(
            crate::game_loop::combat::target::attackable::is_auto_attackable(&world, 3001, door),
            siege_runs,
            "fair game only with a siege on: {siege_runs}"
        );

        handle_action(&mut world, 1, &action_body(door, 0));
        assert_eq!(
            swung(&drain(&mut rx)),
            siege_runs,
            "a swing on the second click only with a siege on: {siege_runs}"
        );
        assert_eq!(hp(&world), 5000, "nothing lands at swing start");
        advance_ticks(&mut world, 20);
        assert_eq!(
            hp(&world) < 5000,
            siege_runs,
            "damage at hit time only with a siege on: {siege_runs}"
        );
    }
}

fn castle_with_a_tower(npc_id: i32, type_name: &str) -> World {
    let (mut world, ..) = test_world();
    insert_siege_zone(&mut world, 3, -1000, 1000, -1000, 1000);
    world.sieges.insert(3, siege_with_attacker(3));
    register_npc_hp(&mut world, npc_id, type_name, 85, 100.0);
    world.data.siege_towers.insert(
        3,
        vec![model::siege::SiegeSpawn {
            npc_id,
            x: 100,
            y: 0,
            z: 0,
            heading: 0,
        }],
    );
    world
}

#[test]
fn siege_control_tower_destruction_decrements_the_count() {
    use crate::game_loop::npc;
    let mut world = castle_with_a_tower(13002, "ControlTower");

    crate::game_loop::siege::start_siege(&mut world, 3, 0);
    assert_eq!(
        world.sieges[&3].control_tower_count, 1,
        "one control tower counted at spawn"
    );
    let tower = *world.sieges[&3].spawned_npcs.last().expect("tower spawned");
    let _rx = ingame_player(&mut world, 77, 0x1000_0077, 50, 0, 0);
    world.player_mut(0x1000_0077).clan_id = SIEGE_FIXTURE_ATTACKER;
    assert!(
        crate::game_loop::siege::attackable_siege_tower(&world, tower, 0x1000_0077),
        "attackable during the siege"
    );

    npc::death::npc_do_die(&mut world, tower, 0);
    assert_eq!(
        world.sieges[&3].control_tower_count, 0,
        "destruction decremented the count"
    );
}

fn before_the_hq_is_planted() -> (World, UnboundedReceiver<bytes::Bytes>) {
    use model::siege::{Siege, SiegeClanType};
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    insert_siege_zone(&mut world, 3, -1000, 1000, -1000, 1000);
    world.data.zone_data.insert(data::zone_data::Zone {
        castle_id: 3,
        ..cuboid_zone(data::zone_data::ZoneKind::Hq, (-1000, 1000), (-1000, 1000))
    });
    register_npc_hp(&mut world, 35062, "Folk", 85, 100.0);
    let mut siege = Siege::new(3);
    siege.in_progress = true;
    siege.add_clan(700, SiegeClanType::Attacker);
    world.sieges.insert(3, siege);
    let rx = ingame_caster(&mut world, 1, 3001, 40, 50);
    attacker_clan(&mut world, 3001);
    (world, rx)
}

#[test]
fn siege_attacker_hq_flag_is_respawn_point_and_destructible() {
    use crate::game_loop::npc;
    let (mut world, _rx) = before_the_hq_is_planted();

    assert!(
        crate::game_loop::siege::place_siege_flag(&mut world, 3001, false),
        "leader plants the HQ"
    );
    let flag = world.sieges[&3].flag_of(700).expect("flag registered");
    assert_eq!(world.sieges[&3].flag_count(700), 1);
    assert!(
        !crate::game_loop::siege::place_siege_flag(&mut world, 3001, false),
        "flag cap enforced"
    );
    assert!(
        crate::game_loop::siege::attackable_siege_flag(&world, flag),
        "flag is attackable"
    );

    world.vitals_mut(3001).dead = true;
    let flag_pos = *world.position(flag);
    let (x, y, _) = restart_at(&mut world, 4);
    assert_eq!(
        (x, y),
        (flag_pos.x, flag_pos.y),
        "attacker respawns at the HQ flag"
    );

    npc::death::npc_do_die(&mut world, flag, 0);
    assert_eq!(world.sieges[&3].flag_of(700), None, "killed flag removed");
    assert!(!crate::game_loop::siege::attackable_siege_flag(
        &world, flag
    ));
}

fn setup_siege_with_guard(world: &mut World, guard_oid: i32, gx: i32, gy: i32) {
    use model::siege::Siege;
    insert_siege_zone(world, 3, -2000, 2000, -2000, 2000);
    world.sieges.insert(3, {
        let mut s = Siege::new(3);
        s.in_progress = true;
        s
    });
    let mut t = data::npc_data::default_template(35085);
    t.type_name = "Defender".into();
    t.aggro_range = 1000;
    t.base_hp_max = 500.0;
    t.base_p_atk = 50.0;
    world.data.npc_data.insert_for_test(t);
    add_test_npc(world, guard_oid, 35085, "Defender", 75, gx, gy, 0);
}

fn attacker_clan(world: &mut World, player_oid: i32) {
    world.clans.insert(
        700,
        Clan {
            name: "Attackers".into(),
            members: vec![clan_leader(player_oid)],
            ..test_clan(700, player_oid)
        },
    );
    world.player_mut(player_oid).clan_id = 700;
}

fn attacker_before_a_guard(
    guard_oid: i32,
    guard_x: i32,
) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = combat_test_world();
    setup_siege_with_guard(&mut world, guard_oid, guard_x, 0);
    let rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    attacker_clan(&mut world, 3001);
    (world, rx)
}

#[test]
fn siege_guard_attackable_by_attacker_not_defender() {
    let guard = NPC_OID + 40;
    let (mut world, _rx) = attacker_before_a_guard(guard, 40);

    assert!(
        crate::game_loop::siege::attackable_siege_guard(&world, guard, 3001),
        "guard attackable by an attacker"
    );
    world.clans.get_mut(&700).unwrap().castle_id = 3;
    assert!(
        !crate::game_loop::siege::attackable_siege_guard(&world, guard, 3001),
        "guard not attackable by a defender"
    );
    world.clans.get_mut(&700).unwrap().castle_id = 0;

    set_target(&mut world, 1, 3001, Some(guard));
    interact_with_npc(&mut world, 1, 3001, guard);
    assert_attacking(&world, 3001, "click starts an attack on the guard");
}

#[test]
fn a_struck_door_calls_defenders_in_clan_help_range() {
    use data::door_data::DoorOpenMethod;
    use model::npc::NpcIntention;
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let near = NPC_OID + 42;
    let far = NPC_OID + 43;
    let monster = NPC_OID + 44;
    setup_siege_with_guard(&mut world, near, 40, 0);
    let mut t = data::npc_data::default_template(35085);
    t.type_name = "Defender".into();
    t.base_hp_max = 500.0;
    t.clan_help_range = 300;
    world.data.npc_data.insert_for_test(t);
    add_test_npc(&mut world, far, 35085, "Defender", 75, 700, 0, -100);
    let mut m = data::npc_data::default_template(20001);
    m.type_name = "Monster".into();
    m.clan_help_range = 300;
    world.data.npc_data.insert_for_test(m);
    add_test_npc(&mut world, monster, 20001, "Monster", 75, 60, 0, -100);
    let door = crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(24_190_001, DoorOpenMethod::None),
    );
    let _rx = ingame_caster(&mut world, 1, 3001, 80, 0);

    crate::game_loop::combat::apply_door_damage(
        &mut world,
        3001,
        door,
        10,
        crate::game_loop::combat::DamageHit::default(),
    );

    let hate = |world: &World, oid: i32| hate_entry(world, oid, 3001);
    assert_eq!(hate(&world, near), Some(15.0), "the near guard is called");
    assert_eq!(intention(&world, near), NpcIntention::Attack);
    assert_eq!(hate(&world, far), None, "beyond its clan-help range");
    assert_ne!(intention(&world, far), NpcIntention::Attack);
    assert_eq!(hate(&world, monster), None, "only Defenders answer a door");
}

#[test]
fn siege_guard_aggros_intruding_attacker() {
    use model::npc::{AggroList, NpcAi, NpcIntention};
    let guard = NPC_OID + 41;
    let (mut world, _rx) = attacker_before_a_guard(guard, 120);
    world
        .objects
        .get_component_mut::<NpcAi>(&guard)
        .unwrap()
        .global_aggro = 0;

    ai::npc_ai_tick(&mut world);

    assert!(
        world.comp::<AggroList>(guard).0.contains_key(&3001),
        "the attacker entered the guard's aggro list"
    );
    assert_eq!(
        world.comp::<NpcAi>(guard).intention,
        NpcIntention::Attack,
        "guard locks on to defend the castle"
    );
}

/// An advanced headquarters takes half damage, but the damage message still
/// reports the whole hit.
#[test]
fn an_advanced_headquarters_takes_half_damage_and_reports_it_whole() {
    use model::components::player::AdvancedHeadquarter;

    for (advanced, hp_left) in [(false, 900.0), (true, 950.0)] {
        let (mut world, ..) = test_world();
        let flag = NPC_OID;
        add_test_npc(&mut world, flag, 35062, "Monster", 60, 100, 100, 0);
        set_hp_pool(&mut world, flag, 1000.0, 1000);
        if advanced {
            world.objects.add_components(&flag, AdvancedHeadquarter);
        }
        let _rx = ingame_player(&mut world, 1, 3001, 100, 100, 0);
        let reported =
            combat::npc_receive_damage(&mut world, flag, 3001, 100.0, combat::DamageHit::SKILL);
        assert_eq!(hp_of(&world, flag), hp_left, "advanced: {advanced}");
        assert_eq!(
            reported,
            Some(100.0),
            "the message reports the whole hit; advanced: {advanced}"
        );
    }
}

#[test]
fn the_garrison_respawns_until_its_control_tower_falls() {
    use model::siege::{SiegeSpawn, StationedGuard};
    let mut world = castle_with_a_tower(13002, "ControlTower");
    world
        .data
        .npc_data
        .insert_for_test(data::npc_data::default_template(35085));
    world.siege_guards.insert(
        3,
        vec![StationedGuard {
            spawn: SiegeSpawn {
                npc_id: 35085,
                x: 150,
                y: 0,
                z: 0,
                heading: 0,
            },
            respawn_delay: 60,
        }],
    );
    crate::game_loop::siege::start_siege(&mut world, 3, 0);
    let guard = world.sieges[&3].guards[0].oid;
    assert_ne!(guard, 0, "the guard stands");
    let tower = world.sieges[&3]
        .spawned_npcs
        .iter()
        .copied()
        .find(|&oid| oid != guard)
        .expect("the tower stands");
    assert_eq!(
        world.sieges[&3].guards[0].tower_oid, tower,
        "answers to the tower"
    );

    npc::death::on_decay(&mut world, guard);
    assert_eq!(world.sieges[&3].guards[0].oid, 0);
    advance_ticks(&mut world, 599);
    assert_eq!(world.sieges[&3].guards[0].oid, 0, "not before its delay");
    advance_ticks(&mut world, 2);
    let back = world.sieges[&3].guards[0].oid;
    assert!(
        back != 0 && world.objects.has_component::<model::npc::Npc>(&back),
        "respawned"
    );

    npc::death::npc_do_die(&mut world, tower, 0);
    npc::death::on_decay(&mut world, back);
    advance_ticks(&mut world, 700);
    assert_eq!(
        world.sieges[&3].guards[0].oid, 0,
        "no respawn without its tower"
    );
}

/// A flame tower arms `level * 2` of its `castle_trap.xml` zones while it
/// stands.
#[test]
fn a_bought_trap_arms_with_its_flame_tower() {
    use data::zone_data::{DamageZoneParams, Zone, ZoneKind};
    let mut world = castle_with_a_tower(13004, "FlameTower");
    for id in [70_001, 70_002, 70_003, 70_004] {
        world.data.zone_data.insert(Zone {
            id,
            name: format!("trap_{id}"),
            damage: Some(DamageZoneParams {
                hp_per_tick: 100,
                mp_per_tick: 0,
                initial_delay: 10,
                reuse: 5000,
                enabled: false,
                castle_id: 3,
            }),
            sayune_map_id: -1,
            ..test_zone(
                ZoneKind::Damage,
                Territory {
                    form: data::spawn_data::ZoneForm::Cuboid {
                        x1: 0,
                        x2: 10,
                        y1: 0,
                        y2: 10,
                    },
                    min_z: -10,
                    max_z: 10,
                },
            )
        });
    }
    world
        .data
        .flame_tower_zones
        .insert(3, vec![vec![70_001, 70_002, 70_003, 70_004]]);
    crate::game_loop::siege::treasury::set_trap_upgrade(&mut world, 3, 0, 1);
    let armed = |w: &World| -> Vec<i32> {
        w.data
            .zone_data
            .zones
            .iter()
            .filter(|z| z.damage.as_ref().is_some_and(|d| d.enabled))
            .map(|z| z.id)
            .collect()
    };
    assert!(armed(&world).is_empty(), "all off by default");

    crate::game_loop::siege::start_siege(&mut world, 3, 0);
    assert_eq!(armed(&world), vec![70_001, 70_002], "level 1 arms two");

    let tower = *world.sieges[&3].spawned_npcs.first().expect("the tower");
    npc::death::npc_do_die(&mut world, tower, 0);
    assert!(armed(&world).is_empty(), "its fall disarms them");
}

#[test]
fn the_headquarters_names_its_clan_and_calls_for_help() {
    let (mut world, mut rx) = before_the_hq_is_planted();
    assert!(crate::game_loop::siege::place_siege_flag(
        &mut world, 3001, false
    ));
    let flag = world.sieges[&3].flag_of(700).unwrap();
    assert_eq!(
        world
            .comp::<model::npc::Npc>(flag)
            .title_override
            .as_deref(),
        Some("Attackers"),
        "the flag wears the clan name"
    );
    let warned = |rx: &mut UnboundedReceiver<bytes::Bytes>| {
        has_system_message(
            &drain(rx),
            server_packets::sm_ids::YOUR_BASE_IS_BEING_ATTACKED,
        )
    };
    drain(&mut rx);

    crate::game_loop::siege::siege_flag_was_hit(&mut world, flag);
    assert!(warned(&mut rx), "the clan is warned");
    advance_ticks(&mut world, 100);
    crate::game_loop::siege::siege_flag_was_hit(&mut world, flag);
    assert!(!warned(&mut rx), "quiet for 20 s");
    advance_ticks(&mut world, 101);
    crate::game_loop::siege::siege_flag_was_hit(&mut world, flag);
    assert!(warned(&mut rx), "and warns again after");
}
