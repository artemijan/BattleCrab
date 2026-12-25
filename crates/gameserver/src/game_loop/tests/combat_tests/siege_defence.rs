//! The castle's defences during a siege: doors (targeting, breaching, and
//! the click that does nothing outside a siege), control towers, the
//! artifact, the stationed guards, and the attacker's headquarters flag.

use super::*;

/// Castle doors during a siege: start closes the gates (full HP), a breach
/// (damage to 0) leaves the gate shut but dead and passable (`Door.doDie`),
/// and endSiege revives it. Port
/// of Castle.spawnDoor + the door-breach engine.
#[test]
fn siege_doors_close_on_start_and_breach_on_damage() {
    use crate::data::door_data::DoorOpenMethod;
    use model::door::Door;
    let (mut world, ..) = test_world();
    insert_siege_zone(&mut world, 3, 0, 1000, -1000, 1000); // covers the door at (100, 0)
    world.sieges.insert(3, siege_with_attacker(3));
    let door = crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(24190001, DoorOpenMethod::None),
    ); // closed, hp 1000
    crate::game_loop::npc::doors::open_door(&mut world, door);
    assert!(world.geo.doors.is_open(24190001), "door starts open");

    // start_siege → the castle gate is closed at full HP.
    crate::game_loop::siege::start_siege(&mut world, 3, 0);
    assert!(!world.geo.doors.is_open(24190001), "siege closes the gate");
    assert_eq!(
        world
            .objects
            .get_component::<Door>(&door)
            .unwrap()
            .current_hp,
        1000,
        "gate at full HP"
    );

    // Breach: damage to 0 → the gate is destroyed; it stays shut, and a dead
    // door blocks nobody.
    assert!(
        crate::game_loop::siege::damage_door(&mut world, door, 1000),
        "breached this hit"
    );
    assert_eq!(
        world
            .objects
            .get_component::<Door>(&door)
            .unwrap()
            .current_hp,
        0,
        "gate destroyed"
    );
    assert!(
        !world.geo.doors.is_open(24190001),
        "a broken gate is not opened"
    );
    assert!(
        !world
            .geo
            .doors
            .check_doors_between(0, (90, 0, -50), (110, 0, -50), false),
        "a broken gate lets everyone through"
    );
    // A second hit on the dead gate does nothing.
    assert!(
        !crate::game_loop::siege::damage_door(&mut world, door, 500),
        "already breached"
    );

    // endSiege → spawnDoor revives the gate to full HP + closes it.
    crate::game_loop::siege::end_siege(&mut world, 3);
    let d = world.objects.get_component::<Door>(&door).unwrap();
    assert_eq!(d.current_hp, 1000, "revived to full HP");
    assert!(!world.geo.doors.is_open(24190001), "and closed");
}

/// DoorAction end to end: click a siege door to target it, then attack it —
/// the swing damages the gate and eventually breaks it. Makes
/// siege::damage_door reachable in-game.
#[test]
fn siege_door_can_be_targeted_and_breached_by_attack() {
    use crate::data::door_data::DoorOpenMethod;
    use model::door::Door;
    use model::siege::Siege;
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    insert_siege_zone(&mut world, 3, 0, 1000, -1000, 1000); // covers the door at (100, 0)
    let mut siege = Siege::new(3);
    siege.in_progress = true;
    world.sieges.insert(3, siege);
    let door = crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(24190001, DoorOpenMethod::None),
    );
    world
        .objects
        .get_component_mut::<Door>(&door)
        .unwrap()
        .current_hp = 50; // a few swings to breach
    let mut rx = ingame_caster(&mut world, 1, 3001, 80, 0); // within melee reach of the gate

    // Click the door → it becomes the target.
    handle_action(&mut world, 1, &action_body(door, 0));
    assert_eq!(
        world.objects.get_component::<TargetRef>(&3001).unwrap().0,
        Some(door),
        "door targeted"
    );
    drain(&mut rx);

    // Attack it → the first swing is broadcast; the damage lands at
    // `timeToHit`, like a creature swing.
    handle_attack_request(&mut world, 1, &attack_request_body(door));
    let pkts = drain(&mut rx);
    assert!(
        pkts.iter().any(|p| p[0] == server_packets::opcodes::ATTACK),
        "swing broadcast"
    );
    advance_ticks(&mut world, 20);
    assert!(
        world
            .objects
            .get_component::<Door>(&door)
            .unwrap()
            .current_hp
            < 50,
        "gate took damage at hit time"
    );

    // The attack loop auto-repeats each swing period (no re-clicking) until the
    // gate breaches.
    let broken = |world: &World| {
        world
            .objects
            .get_component::<Door>(&door)
            .unwrap()
            .current_hp
            == 0
    };
    for _ in 0..40 {
        if broken(&world) {
            break;
        }
        advance_world(&mut world, 20);
    }
    assert_eq!(
        world
            .objects
            .get_component::<Door>(&door)
            .unwrap()
            .current_hp,
        0,
        "gate destroyed"
    );
    assert!(
        !world.geo.doors.is_open(24190001),
        "a gate broken in a siege stays shut"
    );
}

/// Door chase: attacking a gate from out of melee reach walks the player to it
/// (`AI_INTENTION_ATTACK` → `maybeMoveToPawn`) instead of failing with
/// "out of range", then the auto-repeat swing loop breaches it on arrival.
#[test]
fn siege_door_out_of_reach_chases_and_breaches() {
    use crate::data::door_data::DoorOpenMethod;
    use model::components::space::{Movement, Position};
    use model::door::Door;
    use model::siege::Siege;
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    insert_siege_zone(&mut world, 3, 0, 2000, -1000, 1000); // covers the gate at (100, 0)
    let mut siege = Siege::new(3);
    siege.in_progress = true;
    world.sieges.insert(3, siege);
    let door = crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(24190001, DoorOpenMethod::None),
    );
    world
        .objects
        .get_component_mut::<Door>(&door)
        .unwrap()
        .current_hp = 50;
    let mut rx = ingame_caster(&mut world, 1, 3001, 900, 0); // well out of reach of the gate

    // Ctrl-attack from out of reach → a chase begins, no out-of-range message.
    handle_action(&mut world, 1, &action_body(door, 0));
    drain(&mut rx);
    handle_attack_request(&mut world, 1, &attack_request_body(door));
    let start_x = world.objects.get_component::<Position>(&3001).unwrap().x;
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

    // Walk in and swing until the gate breaches.
    for _ in 0..80 {
        if world
            .objects
            .get_component::<Door>(&door)
            .unwrap()
            .current_hp
            == 0
        {
            break;
        }
        advance_world(&mut world, 20);
    }
    let end_x = world.objects.get_component::<Position>(&3001).unwrap().x;
    assert!(
        end_x < start_x,
        "the player closed distance to the gate ({start_x} → {end_x})"
    );
    assert_eq!(
        world
            .objects
            .get_component::<Door>(&door)
            .unwrap()
            .current_hp,
        0,
        "gate breached after the chase"
    );
}

/// A plain double-click engages a siege gate: the first `Action` selects it,
/// the second (already targeted, non-shift) starts the swing — the
/// `DoorAction` attack path, not just the Ctrl-forced `AttackRequest`.
#[test]
fn siege_door_second_action_click_starts_attack() {
    use crate::data::door_data::DoorOpenMethod;
    use model::door::Door;
    use model::siege::Siege;
    let (mut world, ..) = combat_test_world();
    insert_siege_zone(&mut world, 3, 0, 1000, -1000, 1000);
    let mut siege = Siege::new(3);
    siege.in_progress = true;
    world.sieges.insert(3, siege);
    let door = crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(24190001, DoorOpenMethod::None),
    );
    world
        .objects
        .get_component_mut::<Door>(&door)
        .unwrap()
        .current_hp = 5000;
    let mut rx = ingame_caster(&mut world, 1, 3001, 80, 0); // within melee reach

    // First click just selects — no damage.
    handle_action(&mut world, 1, &action_body(door, 0));
    assert_eq!(
        world.objects.get_component::<TargetRef>(&3001).unwrap().0,
        Some(door),
        "door targeted"
    );
    assert_eq!(
        world
            .objects
            .get_component::<Door>(&door)
            .unwrap()
            .current_hp,
        5000,
        "selecting doesn't damage"
    );
    drain(&mut rx);

    // Second click on the already-targeted gate engages it.
    handle_action(&mut world, 1, &action_body(door, 0));
    let pkts = drain(&mut rx);
    assert!(
        pkts.iter().any(|p| p[0] == server_packets::opcodes::ATTACK),
        "swing broadcast on the second click"
    );
    // The damage lands at `timeToHit`, not at swing start (Java `doAttack`
    // schedules `onHitTimeNotDual`).
    assert_eq!(
        world
            .objects
            .get_component::<Door>(&door)
            .unwrap()
            .current_hp,
        5000,
        "nothing lands at swing start"
    );
    advance_ticks(&mut world, 20);
    assert!(
        world
            .objects
            .get_component::<Door>(&door)
            .unwrap()
            .current_hp
            < 5000,
        "gate took damage at hit time"
    );
}

/// A door is only engageable while its castle is under siege: outside a siege
/// a repeated `Action` click just re-selects it, never attacks.
#[test]
fn door_click_does_not_attack_outside_siege() {
    use crate::data::door_data::DoorOpenMethod;
    use model::door::Door;
    let (mut world, ..) = combat_test_world();
    insert_siege_zone(&mut world, 3, 0, 1000, -1000, 1000); // zone present, but no active siege
    let door = crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(24190001, DoorOpenMethod::None),
    );
    world
        .objects
        .get_component_mut::<Door>(&door)
        .unwrap()
        .current_hp = 5000;
    let mut rx = ingame_caster(&mut world, 1, 3001, 80, 0);

    handle_action(&mut world, 1, &action_body(door, 0));
    handle_action(&mut world, 1, &action_body(door, 0));
    let pkts = drain(&mut rx);
    assert!(
        !pkts.iter().any(|p| p[0] == server_packets::opcodes::ATTACK),
        "no swing without an active siege"
    );
    assert_eq!(
        world
            .objects
            .get_component::<Door>(&door)
            .unwrap()
            .current_hp,
        5000,
        "gate untouched"
    );
}

/// Control towers are attackable during a siege; destroying one decrements the
/// siege's control-tower count (Java ControlTower.onDeath → Siege.killedCT).
#[test]
fn siege_control_tower_destruction_decrements_the_count() {
    use crate::game_loop::npc;
    use model::siege::SiegeSpawn;
    let (mut world, ..) = test_world();
    insert_siege_zone(&mut world, 3, 0, 1000, -1000, 1000);
    world.sieges.insert(3, siege_with_attacker(3));
    // A control-tower template (type ControlTower) + its spawn point in the zone.
    let mut t = crate::data::npc_data::default_template(13002);
    t.type_name = "ControlTower".into();
    t.base_hp_max = 100.0;
    world.data.npc_data.insert_for_test(t);
    world.data.siege_towers.insert(
        3,
        vec![SiegeSpawn {
            npc_id: 13002,
            x: 100,
            y: 0,
            z: 0,
            heading: 0,
        }],
    );

    crate::game_loop::siege::start_siege(&mut world, 3, 0);
    assert_eq!(
        world.sieges[&3].control_tower_count, 1,
        "one control tower counted at spawn"
    );
    let tower = *world.sieges[&3].spawned_npcs.last().expect("tower spawned");
    // `Tower.isAutoAttackable`: a player of a registered attacker clan.
    let _rx = ingame_player(&mut world, 77, 0x1000_0077, 50, 0, 0);
    world
        .objects
        .get_component_mut::<Player>(&0x1000_0077)
        .unwrap()
        .clan_id = SIEGE_FIXTURE_ATTACKER;
    assert!(
        crate::game_loop::siege::attackable_siege_tower(&world, tower, 0x1000_0077),
        "attackable during the siege"
    );

    // Destroy it → the count drops.
    npc::npc_do_die(&mut world, tower, 0);
    assert_eq!(
        world.sieges[&3].control_tower_count, 0,
        "destruction decremented the count"
    );
}

/// The clan leader of an attacker plants an HQ flag; it becomes attackable (a
/// defender can destroy it) and the attacker's "to siege HQ" respawn point.
/// Java `HeadquarterCreate` + `Siege.getFlag`/`killedFlag`.
#[test]
fn siege_attacker_hq_flag_is_respawn_point_and_destructible() {
    use crate::game_loop::npc;
    use model::clan::{Clan, ClanMember};
    use model::siege::{Siege, SiegeClanType};
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    insert_siege_zone(&mut world, 3, -1000, 1000, -1000, 1000);
    // `BuildCampSkillCondition`'s HQ patch — the camp may only go up in one.
    insert_hq_zone(&mut world, 3, -1000, 1000, -1000, 1000);
    // The HQ flag NPC (35062) template.
    let mut t = crate::data::npc_data::default_template(35062);
    t.type_name = "Folk".into();
    t.base_hp_max = 100.0;
    world.data.npc_data.insert_for_test(t);
    // Attacker clan 700, its leader 3001.
    world.clans.insert(
        700,
        Clan {
            id: 700,
            name: "Attackers".into(),
            leader_id: 3001,
            level: 5,
            reputation_score: 0,
            castle_id: 0,
            members: vec![ClanMember {
                level: 40,
                ..clan_member_p(3001)
            }],
            skills: Default::default(),
            sub_pledge_skills: Default::default(),
            warehouse: Default::default(),
            char_penalty_expiry_time: 0,
            dissolving_expiry_time: 0,
            rank_privs: Default::default(),
            new_leader_id: 0,
            sub_pledges: Default::default(),
            ally_id: 0,
            ally_name: String::new(),
            ally_penalty_expiry_time: 0,
            ally_penalty_type: 0,
            blood_oath_count: 0,
            crest_id: 0,
            crest_large_id: 0,
            ally_crest_id: 0,
            variables: Default::default(),
            mastery_skill_tasks: Vec::new(),
            blood_alliance_count: 0,
        },
    );
    let mut siege = Siege::new(3);
    siege.in_progress = true;
    siege.add_clan(700, SiegeClanType::Attacker);
    world.sieges.insert(3, siege);

    let _rx = ingame_caster(&mut world, 1, 3001, 40, 50);
    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .clan_id = 700;

    // Leader plants the flag (HeadquarterCreate).
    assert!(
        crate::game_loop::siege::place_siege_flag(&mut world, 3001, false),
        "leader plants the HQ"
    );
    let flag = world.sieges[&3].flag_of(700).expect("flag registered");
    assert_eq!(world.sieges[&3].flag_count(700), 1);
    // A second flag is refused (MaxFlags = 1).
    assert!(
        !crate::game_loop::siege::place_siege_flag(&mut world, 3001, false),
        "flag cap enforced"
    );
    assert!(
        crate::game_loop::siege::attackable_siege_flag(&world, flag),
        "flag is attackable"
    );

    // The attacker respawns at the flag on "to siege HQ" (type 4).
    world
        .objects
        .get_component_mut::<Vitals>(&3001)
        .unwrap()
        .dead = true;
    let flag_pos = *world.objects.get_component::<Position>(&flag).unwrap();
    handle_request_restart_point(&mut world, 1, &restart_to(4));
    let pos = world.objects.get_component::<Position>(&3001).unwrap();
    assert_eq!(
        (pos.x, pos.y),
        (flag_pos.x, flag_pos.y),
        "attacker respawns at the HQ flag"
    );

    // A defender destroys the flag → it stops being a respawn point.
    npc::npc_do_die(&mut world, flag, 0);
    assert_eq!(world.sieges[&3].flag_of(700), None, "killed flag removed");
    assert!(!crate::game_loop::siege::attackable_siege_flag(
        &world, flag
    ));
}

/// Register a stationed siege guard (`Defender`, npc 35085) in a running siege
/// for castle 3, plus an attacker clan (700, owns no castle) whose member is
/// `player_oid`. Returns the guard oid.
fn setup_siege_with_guard(world: &mut World, guard_oid: i32, gx: i32, gy: i32) {
    use model::siege::Siege;
    insert_siege_zone(world, 3, -2000, 2000, -2000, 2000);
    world.sieges.insert(3, {
        let mut s = Siege::new(3);
        s.in_progress = true;
        s
    });
    let mut t = crate::data::npc_data::default_template(35085);
    t.type_name = "Defender".into();
    t.aggro_range = 1000;
    t.base_hp_max = 500.0;
    t.base_p_atk = 50.0;
    world.data.npc_data.insert_for_test(t);
    add_test_npc(world, guard_oid, 35085, "Defender", 75, gx, gy, 0);
}

fn attacker_clan(world: &mut World, player_oid: i32) {
    use model::clan::{Clan, ClanMember};
    world.clans.insert(
        700,
        Clan {
            id: 700,
            name: "Attackers".into(),
            leader_id: player_oid,
            level: 5,
            reputation_score: 0,
            castle_id: 0,
            members: vec![ClanMember {
                level: 40,
                ..clan_member(player_oid, "P")
            }],
            skills: Default::default(),
            sub_pledge_skills: Default::default(),
            warehouse: Default::default(),
            char_penalty_expiry_time: 0,
            dissolving_expiry_time: 0,
            rank_privs: Default::default(),
            new_leader_id: 0,
            sub_pledges: Default::default(),
            ally_id: 0,
            ally_name: String::new(),
            ally_penalty_expiry_time: 0,
            ally_penalty_type: 0,
            blood_oath_count: 0,
            crest_id: 0,
            crest_large_id: 0,
            ally_crest_id: 0,
            variables: Default::default(),
            mastery_skill_tasks: Vec::new(),
            blood_alliance_count: 0,
        },
    );
    world
        .objects
        .get_component_mut::<Player>(&player_oid)
        .unwrap()
        .clan_id = 700;
}

/// A stationed guard is attackable by an attacker (no Ctrl) but not by a
/// defender, and clicking it starts an attack instead of a chat window (Java
/// `Defender.isAutoAttackable` / `onAction`).
#[test]
fn siege_guard_attackable_by_attacker_not_defender() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let guard = NPC_OID + 40;
    setup_siege_with_guard(&mut world, guard, 40, 0);
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    attacker_clan(&mut world, 3001);

    assert!(
        crate::game_loop::siege::attackable_siege_guard(&world, guard, 3001),
        "guard attackable by an attacker"
    );
    // If that clan instead owns the castle it is a defender → not attackable.
    world.clans.get_mut(&700).unwrap().castle_id = 3;
    assert!(
        !crate::game_loop::siege::attackable_siege_guard(&world, guard, 3001),
        "guard not attackable by a defender"
    );
    world.clans.get_mut(&700).unwrap().castle_id = 0;

    // Clicking the already-targeted guard attacks it (not a menu).
    set_target(&mut world, 1, 3001, Some(guard));
    interact_with_npc(&mut world, 1, 3001, guard);
    assert!(
        matches!(
            world.objects.get_component::<Intent>(&3001),
            Some(Intent(model::PlayerIntent::Attack { .. }))
        ),
        "click starts an attack on the guard"
    );
}

/// `DoorAI.onActionAttacked`: a struck gate calls the siege guards standing
/// within their own `clanHelpRange` of it onto the attacker (15 hate and the
/// attack intention); a guard beyond its range and a plain monster beside the
/// gate stay put.
#[test]
fn a_struck_door_calls_defenders_in_clan_help_range() {
    use crate::data::door_data::DoorOpenMethod;
    use model::npc::{AggroList, NpcAi, NpcIntention};
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let near = NPC_OID + 42;
    let far = NPC_OID + 43;
    let monster = NPC_OID + 44;
    setup_siege_with_guard(&mut world, near, 40, 0); // ~117 from the gate at (100, 0, -100)
    let mut t = crate::data::npc_data::default_template(35085);
    t.type_name = "Defender".into();
    t.base_hp_max = 500.0;
    t.clan_help_range = 300;
    world.data.npc_data.insert_for_test(t);
    add_test_npc(&mut world, far, 35085, "Defender", 75, 700, 0, -100); // 600 away
    let mut m = crate::data::npc_data::default_template(20001);
    m.type_name = "Monster".into();
    m.clan_help_range = 300;
    world.data.npc_data.insert_for_test(m);
    add_test_npc(&mut world, monster, 20001, "Monster", 75, 60, 0, -100);
    let door = crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(24190001, DoorOpenMethod::None),
    );
    let _rx = ingame_caster(&mut world, 1, 3001, 80, 0);

    crate::game_loop::combat::apply_door_damage(
        &mut world,
        3001,
        door,
        10,
        crate::game_loop::combat::DamageHit::default(),
    );

    let hate = |world: &World, oid: i32| {
        world
            .objects
            .get_component::<AggroList>(&oid)
            .and_then(|a| a.0.get(&3001).map(|i| i.hate))
    };
    let intention = |world: &World, oid: i32| {
        world
            .objects
            .get_component::<NpcAi>(&oid)
            .map(|ai| ai.intention)
    };
    assert_eq!(hate(&world, near), Some(15.0), "the near guard is called");
    assert_eq!(intention(&world, near), Some(NpcIntention::Attack));
    assert_eq!(hate(&world, far), None, "beyond its clan-help range");
    assert_ne!(intention(&world, far), Some(NpcIntention::Attack));
    assert_eq!(hate(&world, monster), None, "only Defenders answer a door");
}

/// A guard defends the castle: it aggros an intruding attacker within its aggro
/// range and switches to the attack intent (Java `SiegeGuardAI` aggro scan).
#[test]
fn siege_guard_aggros_intruding_attacker() {
    use model::npc::{AggroList, NpcAi, NpcIntention};
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let guard = NPC_OID + 41;
    setup_siege_with_guard(&mut world, guard, 120, 0);
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0); // attacker, in aggro range
    attacker_clan(&mut world, 3001);
    // Skip the spawn-calm so a single think acts.
    world
        .objects
        .get_component_mut::<NpcAi>(&guard)
        .unwrap()
        .global_aggro = 0;

    ai::npc_ai_tick(&mut world);

    assert!(
        world
            .objects
            .get_component::<AggroList>(&guard)
            .unwrap()
            .0
            .contains_key(&3001),
        "the attacker entered the guard's aggro list"
    );
    assert_eq!(
        world
            .objects
            .get_component::<NpcAi>(&guard)
            .unwrap()
            .intention,
        NpcIntention::Attack,
        "guard locks on to defend the castle"
    );
}

/// **An advanced HQ takes half damage** — skill 326's flag versus skill 247's.
///
/// Java's `SiegeFlagStatus.reduceHp` omits an `else`, so upstream the advanced
/// camp takes `value/2 + value` — 1.5x, making the noble-only skill *worse*
/// than the basic one. The port halves: a Java bug fixed (plan F16).
#[test]
fn an_advanced_headquarters_takes_half_damage() {
    use model::components::player::AdvancedHeadquarter;
    use model::components::stats::Vitals;

    let hp_after_hit = |advanced: bool| -> f64 {
        let (mut world, ..) = test_world();
        let flag = NPC_OID;
        add_test_npc(&mut world, flag, 35062, "Monster", 60, 100, 100, 0);
        {
            let v = world.objects.get_component_mut::<Vitals>(&flag).unwrap();
            v.max_hp = 1000;
            v.cur_hp = 1000.0;
        }
        if advanced {
            world.objects.add_components(&flag, AdvancedHeadquarter);
        }
        let _rx = ingame_player(&mut world, 1, 3001, 100, 100, 0);
        combat::npc_receive_damage(&mut world, flag, 3001, 100.0, combat::DamageHit::SKILL);
        hp_of(&world, flag)
    };

    assert_eq!(hp_after_hit(false), 900.0, "a basic camp takes it all");
    assert_eq!(
        hp_after_hit(true),
        950.0,
        "an advanced camp takes half — not 1.5x, which is Java's missing-else bug"
    );
}

/// `SiegeFlagStatus.reduceHp` halves inside the status, so
/// `Creature.reduceCurrentHp` still reports the whole hit:
/// `sendDamageMessage((int) amount)` reads the unhalved amount.
#[test]
fn an_advanced_headquarters_reports_the_whole_hit() {
    use model::components::player::AdvancedHeadquarter;
    use model::components::stats::Vitals;
    let (mut world, ..) = test_world();
    let flag = NPC_OID;
    add_test_npc(&mut world, flag, 35062, "Monster", 60, 100, 100, 0);
    {
        let v = world.objects.get_component_mut::<Vitals>(&flag).unwrap();
        v.max_hp = 1000;
        v.cur_hp = 1000.0;
    }
    world.objects.add_components(&flag, AdvancedHeadquarter);
    let _rx = ingame_player(&mut world, 1, 3001, 100, 100, 0);
    let reported =
        combat::npc_receive_damage(&mut world, flag, 3001, 100.0, combat::DamageHit::SKILL);
    assert_eq!(reported, Some(100.0), "the message reports the whole hit");
    assert_eq!(hp_of(&world, flag), 950.0, "the camp loses half");
}

// ---------------------------------------------------------------------------
// Third parity audit: garrison, traps and headquarters
// ---------------------------------------------------------------------------

/// Audit 4.2: an NPC castle's garrison respawns on its row's delay — until the
/// guard's nearest control tower falls (`ControlTower.doDie` →
/// `stopRespawn`).
#[test]
fn the_garrison_respawns_until_its_control_tower_falls() {
    use model::siege::{SiegeSpawn, StationedGuard};
    let (mut world, ..) = test_world();
    insert_siege_zone(&mut world, 3, -1000, 1000, -1000, 1000);
    world.sieges.insert(3, siege_with_attacker(3));
    let mut ct = crate::data::npc_data::default_template(13002);
    ct.type_name = "ControlTower".into();
    ct.base_hp_max = 100.0;
    world.data.npc_data.insert_for_test(ct);
    world
        .data
        .npc_data
        .insert_for_test(crate::data::npc_data::default_template(35085));
    world.data.siege_towers.insert(
        3,
        vec![SiegeSpawn {
            npc_id: 13002,
            x: 100,
            y: 0,
            z: 0,
            heading: 0,
        }],
    );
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

    // Killed and decayed: back after its 60 s.
    npc::on_decay(&mut world, guard);
    assert_eq!(world.sieges[&3].guards[0].oid, 0);
    advance_ticks(&mut world, 599);
    assert_eq!(world.sieges[&3].guards[0].oid, 0, "not before its delay");
    advance_ticks(&mut world, 2);
    let back = world.sieges[&3].guards[0].oid;
    assert!(
        back != 0 && world.objects.has_component::<model::npc::Npc>(&back),
        "respawned"
    );

    // The tower falls: the next death is final.
    npc::npc_do_die(&mut world, tower, 0);
    npc::on_decay(&mut world, back);
    advance_ticks(&mut world, 700);
    assert_eq!(
        world.sieges[&3].guards[0].oid, 0,
        "no respawn without its tower"
    );
}

/// Audit 4.5: a flame tower arms `level * 2` of its `castle_trap.xml` zones
/// while it stands, at the level the owner bought; its fall disarms them.
#[test]
fn a_bought_trap_arms_with_its_flame_tower() {
    use crate::data::zone_data::{DamageZoneParams, Zone, ZoneKind};
    use model::siege::SiegeSpawn;
    let (mut world, ..) = test_world();
    insert_siege_zone(&mut world, 3, -1000, 1000, -1000, 1000);
    world.sieges.insert(3, siege_with_attacker(3));
    let mut ft = crate::data::npc_data::default_template(13004);
    ft.type_name = "FlameTower".into();
    ft.base_hp_max = 100.0;
    world.data.npc_data.insert_for_test(ft);
    world.data.siege_towers.insert(
        3,
        vec![SiegeSpawn {
            npc_id: 13004,
            x: 100,
            y: 0,
            z: 0,
            heading: 0,
        }],
    );
    for id in [70_001, 70_002, 70_003, 70_004] {
        world.data.zone_data.insert(Zone {
            id,
            name: format!("trap_{id}"),
            kind: ZoneKind::Damage,
            territory: Territory {
                form: crate::data::spawn_data::ZoneForm::Cuboid {
                    x1: 0,
                    x2: 10,
                    y1: 0,
                    y2: 10,
                },
                min_z: -10,
                max_z: 10,
            },
            castle_id: 0,
            clan_hall_id: 0,
            effect: None,
            damage: Some(DamageZoneParams {
                hp_per_tick: 100,
                mp_per_tick: 0,
                initial_delay: 10,
                reuse: 5000,
                enabled: false,
                castle_id: 3,
            }),
            swamp: None,
            condition: None,
            mother_tree: None,
            sayune_map_id: -1,
            sayune_shut: false,
            rules: Default::default(),
            teleport: None,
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
    npc::npc_do_die(&mut world, tower, 0);
    assert!(armed(&world).is_empty(), "its fall disarms them");
}

/// Audit 5.2: the headquarters wears its clan's name, and a blow to it warns
/// the clan — then not again for 20 s.
#[test]
fn the_headquarters_names_its_clan_and_calls_for_help() {
    use model::siege::{Siege, SiegeClanType};
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    insert_siege_zone(&mut world, 3, -1000, 1000, -1000, 1000);
    insert_hq_zone(&mut world, 3, -1000, 1000, -1000, 1000);
    world
        .data
        .npc_data
        .insert_for_test(crate::data::npc_data::default_template(35062));
    let mut siege = Siege::new(3);
    siege.in_progress = true;
    siege.add_clan(700, SiegeClanType::Attacker);
    world.sieges.insert(3, siege);
    let mut rx = ingame_caster(&mut world, 1, 3001, 40, 50);
    attacker_clan(&mut world, 3001);
    assert!(crate::game_loop::siege::place_siege_flag(
        &mut world, 3001, false
    ));
    let flag = world.sieges[&3].flag_of(700).unwrap();
    assert_eq!(
        world
            .objects
            .get_component::<model::npc::Npc>(&flag)
            .unwrap()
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
