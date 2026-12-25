//! Round 20 parity: monster behaviours, servitor NPCs, spawns and vehicles
//! (`parity-audit-2026-12-24-round20-monsters-servitors-vehicles.md`).

use super::*;
use crate::game_loop::quests::{self, QuestCtx, QuestScript};
use crate::game_loop::space::airships::{self, AirShip};
use crate::game_loop::space::boats;
use data::model::boat::{
    Boat, DockSchedule, DwellStage, Fare, RouteDef, ShipSound, VehiclePathPoint,
};
use data::model::components::combat::{CoreAiDisabled, Immobilized};
use data::model::components::space::Position;
use data::model::npc::{AggroList, NpcAi, NpcIntention};
use std::sync::Arc;

fn npc_of_id(world: &mut World, npc_id: i32) -> Option<i32> {
    let mut found = None;
    world.objects.for_each_mut::<&model::npc::Npc>(|npc| {
        if npc.npc_id == npc_id {
            found = Some(npc.object_id);
        }
    });
    found
}

fn hate_on(world: &World, npc: i32, target: i32) -> Option<f64> {
    world
        .objects
        .get_component::<AggroList>(&npc)
        .and_then(|a| a.0.get(&target).map(|i| i.hate))
}

// ---------------------------------------------------------------------------
// PolymorphingOnAttack
// ---------------------------------------------------------------------------

/// `addSpawn(…, z + 20, …)` and `addDamageHate(attacker, 0, 500)`: the next
/// form rises 20 above the old one and holds 500 hate on the attacker, not an
/// unbreakable lock.
#[test]
fn a_polymorph_rises_twenty_up_with_five_hundred_hate() {
    const TRANSCENDER_1: i32 = 21261;
    const TRANSCENDER_2: i32 = 21262;
    let (mut world, _db, _l) = combat_test_world();
    register_npc_kind(&mut world, TRANSCENDER_2, "Monster");
    add_test_npc(&mut world, NPC_OID, TRANSCENDER_1, "Monster", 40, 100, 0, 0);
    let _rx = ingame_player(&mut world, 1, 8830, 60, 0, 0);
    let z = world.objects.get_component::<Position>(&NPC_OID).unwrap().z;

    world.force_rolls([0, 0]);
    quests::notify_attack(&mut world, 8830, NPC_OID, TRANSCENDER_1, None, false, 1.0);

    let next = npc_of_id(&mut world, TRANSCENDER_2).expect("the next stage");
    assert_eq!(
        world.objects.get_component::<Position>(&next).unwrap().z,
        z + 20
    );
    assert_eq!(hate_on(&world, next, 8830), Some(500.0));
    assert_eq!(
        world
            .objects
            .get_component::<NpcAi>(&next)
            .map(|a| a.intention),
        Some(NpcIntention::Attack)
    );
}

// ---------------------------------------------------------------------------
// FleeMonsters
// ---------------------------------------------------------------------------

/// The Grey Elpy (Java's list; the port had Interlude's 20432) turns its core
/// AI off, runs, and flees.
#[test]
fn a_grey_elpy_switches_its_ai_off_and_runs_away() {
    const GREY_ELPY: i32 = 22228;
    let (mut world, _db, _l) = combat_test_world();
    add_test_npc(&mut world, NPC_OID, GREY_ELPY, "Monster", 20, 100, 0, 0);
    let _rx = ingame_player(&mut world, 1, 8834, -100, 0, 0);

    quests::notify_attack(&mut world, 8834, NPC_OID, GREY_ELPY, None, false, 1.0);

    assert!(world.objects.has_component::<CoreAiDisabled>(&NPC_OID));
    assert!(
        world
            .objects
            .get_component::<model::components::stats::Speeds>(&NPC_OID)
            .is_some_and(|s| s.running),
        "setRunning()"
    );
    assert_eq!(
        world
            .objects
            .get_component::<NpcAi>(&NPC_OID)
            .map(|a| a.intention),
        Some(NpcIntention::MoveTo)
    );
}

/// Interlude's Elpy is not on Salvation's list.
#[test]
fn interludes_elpy_does_not_flee() {
    const ELPY: i32 = 20432;
    let (mut world, _db, _l) = combat_test_world();
    add_test_npc(&mut world, NPC_OID, ELPY, "Monster", 20, 100, 0, 0);
    let _rx = ingame_player(&mut world, 1, 8835, -100, 0, 0);

    quests::notify_attack(&mut world, 8835, NPC_OID, ELPY, None, false, 1.0);

    assert!(!world.objects.has_component::<CoreAiDisabled>(&NPC_OID));
    assert_ne!(
        world
            .objects
            .get_component::<NpcAi>(&NPC_OID)
            .map(|a| a.intention),
        Some(NpcIntention::MoveTo)
    );
}

// ---------------------------------------------------------------------------
// FairyTrees
// ---------------------------------------------------------------------------

/// `addAttackPlayerDesire(guardian, attacker)`: each guardian holds 999 hate
/// on the killer and is set to attack.
#[test]
fn fairy_tree_guardians_take_attack_player_desire() {
    const FAIRY_TREE: i32 = 27188;
    const SOUL_GUARDIAN: i32 = 27189;
    let (mut world, _db, _l) = combat_test_world();
    register_npc_kind(&mut world, SOUL_GUARDIAN, "Monster");
    add_test_npc(&mut world, NPC_OID, FAIRY_TREE, "Monster", 40, 0, 0, 0);
    let _rx = ingame_player(&mut world, 1, 8836, 100, 0, 0);
    // Every guardian's poison roll misses.
    world.force_rolls([1; 40]);

    quests::notify_kill(&mut world, 8836, NPC_OID, FAIRY_TREE, false);

    let mut guardians = Vec::new();
    world.objects.for_each_mut::<&model::npc::Npc>(|npc| {
        if npc.npc_id == SOUL_GUARDIAN {
            guardians.push(npc.object_id);
        }
    });
    // Quest 421 sends its own 20 on the same kill; this script's 20 are the
    // ones under test.
    let set_on_killer = guardians
        .iter()
        .filter(|&&g| {
            hate_on(&world, g, 8836).is_some_and(|h| h >= 999.0)
                && world
                    .objects
                    .get_component::<NpcAi>(&g)
                    .map(|a| a.intention)
                    == Some(NpcIntention::Attack)
        })
        .count();
    assert!(
        set_on_killer >= 20,
        "{set_on_killer} of {}",
        guardians.len()
    );
}

// ---------------------------------------------------------------------------
// Scarecrow
// ---------------------------------------------------------------------------

/// Both training dummies spawn rooted and with their core AI off.
#[test]
fn the_training_dummies_stand_still_and_never_fight_back() {
    let (mut world, _db, _l) = combat_test_world();
    for dummy in [19546, 27457] {
        register_npc_kind(&mut world, dummy, "Monster");
        let oid =
            game_loop::npc::spawn::spawn_npc_at(&mut world, dummy, 0, 0, 0, 0).expect("spawned");
        assert!(
            world.objects.has_component::<CoreAiDisabled>(&oid),
            "{dummy}"
        );
        assert!(world.objects.has_component::<Immobilized>(&oid), "{dummy}");
    }
}

// ---------------------------------------------------------------------------
// Gordon
// ---------------------------------------------------------------------------

const GORDON: i32 = 29095;

/// `setCanReturnToSpawnPoint(false)` on spawn.
#[test]
fn gordon_does_not_return_to_his_spawn_point() {
    let (mut world, _db, _l) = combat_test_world();
    register_npc_kind(&mut world, GORDON, "RaidBoss");
    let oid = game_loop::npc::spawn::spawn_npc_at(&mut world, GORDON, 0, 0, 0, 0).expect("spawned");
    assert!(!game_loop::npc::spawn_scripts::returns_home(&world, oid));
}

/// `onCreatureSee`: a cursed-weapon wielder draws 999 hate; anyone else none.
#[test]
fn gordon_goes_for_a_cursed_weapon_wielder() {
    let (mut world, _db, _l) = combat_test_world();
    add_test_npc(&mut world, NPC_OID, GORDON, "RaidBoss", 80, 0, 0, 0);
    let _a = ingame_player(&mut world, 1, 8840, 100, 0, 0);
    let _b = ingame_player(&mut world, 2, 8841, 120, 0, 0);
    world
        .objects
        .get_component_mut::<model::Player>(&8840)
        .unwrap()
        .cursed_weapon_equipped_id = 8190;

    let script: Arc<dyn QuestScript> = Arc::new(crate::scripts::ai::others::combat_npcs::Gordon);
    for player in [8840, 8841] {
        let mut ctx = QuestCtx::outside_event(&mut world, 1, player, script.clone());
        ctx.npc = NPC_OID;
        ctx.npc_id = GORDON;
        script.on_creature_see(&mut ctx, player);
    }

    assert_eq!(hate_on(&world, NPC_OID, 8840), Some(999.0));
    assert_eq!(hate_on(&world, NPC_OID, 8841), None);
}

// ---------------------------------------------------------------------------
// SinEater
// ---------------------------------------------------------------------------

/// `ON_CREATURE_DEATH` fires on every death: a Sin Eater killed while its
/// owner duels still has its parting shot (the port had it inside the
/// death-penalty gate).
#[test]
fn a_sin_eater_dying_in_a_duel_still_complains() {
    use data::model::components::summons::{PetOf, ServitorOf};
    const OWNER: i32 = 8850;
    const PET: i32 = 9850;
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_player(&mut world, 1, OWNER, 0, 0, 0);
    add_test_npc(&mut world, PET, 12564, "Pet", 20, 30, 0, 0);
    world.objects.add_components(
        &PET,
        (
            ServitorOf {
                owner_object_id: OWNER,
                reference_skill: 0,
                expires_at_tick: u64::MAX,
                life_time_secs: 0,
                following: false,
                defending: false,
                consume_item_id: 0,
                consume_item_count: 0,
                next_consume_tick: u64::MAX,
                summon_points: 0,
            },
            PetOf {
                collar_object_id: 0,
                fed: 0,
                max_fed: 0,
                level: 20,
                exp: 0,
                sp: 0,
                exp_before_death: 0,
            },
        ),
    );
    world
        .objects
        .add_components(&OWNER, model::components::social::DuelRef(1));
    drain(&mut rx);

    // The bark roll: 0 → "Oh, this is just great! …" (42236).
    world.force_roll(0);
    game_loop::servitor::pet_do_die(&mut world, PET);

    let line = 42236i32.to_le_bytes();
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::NPC_SAY && p.windows(4).any(|w| w == line)),
        "the death bark"
    );
}

// ---------------------------------------------------------------------------
// Ferries
// ---------------------------------------------------------------------------

fn wp(x: i32, y: i32) -> VehiclePathPoint {
    VehiclePathPoint {
        x,
        y,
        z: -3600,
        move_speed: 200,
        rotation_speed: 800,
        dock: false,
        schedule: None,
        starts_path: false,
    }
}

fn dock(x: i32, y: i32) -> VehiclePathPoint {
    VehiclePathPoint {
        dock: true,
        schedule: Some(0),
        ..wp(x, y)
    }
}

fn sched(busy: Option<u32>, sound: Option<ShipSound>, dwell_ms: u64) -> DockSchedule {
    DockSchedule {
        char_id: 801,
        fare: Fare {
            ticket_item_id: 0,
            oust_x: 0,
            oust_y: 0,
            oust_z: 0,
        },
        voyage: vec![],
        busy,
        sound,
        stages: vec![
            DwellStage {
                messages: vec![7001],
                then_ms: dwell_ms,
            },
            DwellStage {
                messages: vec![7002],
                then_ms: 0,
            },
        ],
    }
}

fn boat_said(packets: &[Vec<u8>], msg_id: i32) -> bool {
    packets.iter().any(|p| {
        p.len() >= 17
            && p[0] == server_packets::opcodes::SAY2
            && i32::from_le_bytes([p[13], p[14], p[15], p[16]]) == msg_id
    })
}

fn boat_pos(world: &World, boat: i32) -> (i32, i32) {
    let p = world.objects.get_component::<Position>(&boat).unwrap();
    (p.x, p.y)
}

/// Rune Harbor is shared: a ferry that reaches the point before a harbor
/// another ferry is anchored at holds there, shouts its delay line once, and
/// sails in once the harbor is free (Java's `dockBusy`).
#[test]
fn a_ferry_waits_off_a_harbor_another_ferry_is_anchored_at() {
    let (mut world, _tx, _db, _l) = test_world();
    let mut rx = ingame_player(&mut world, 1, 100, 1000, 1200, -3600);
    // The ferry at the harbor: a long dwell.
    let anchored = world.boat_routes.register(RouteDef {
        waypoints: vec![wp(9000, 9000), dock(1000, 1000)],
        schedules: vec![sched(None, None, 600_000)],
    });
    let first = boats::spawn_boat(&mut world, anchored, 0);
    // The arriving ferry: spawns at (5000, 1000), sails to (3000, 1000), and
    // the harbor is next.
    let arriving = world.boat_routes.register(RouteDef {
        waypoints: vec![wp(3000, 1000), dock(1000, 1000), wp(5000, 1000)],
        schedules: vec![sched(Some(7777), None, 600_000)],
    });
    let second = boats::spawn_boat(&mut world, arriving, 0);
    drain(&mut rx);

    advance_ticks(&mut world, 150);
    assert_eq!(
        boat_pos(&world, second),
        (3000, 1000),
        "holds off the harbor"
    );
    let heard = drain(&mut rx);
    assert!(boat_said(&heard, 7777), "the delay line");

    // Ten more polls: no second shout (Java shouts on poll 0, then every 36).
    advance_ticks(&mut world, 500);
    assert_eq!(boat_pos(&world, second), (3000, 1000));
    assert!(!boat_said(&drain(&mut rx), 7777));

    // The anchored ferry leaves: the next poll sends the waiting one in.
    world
        .objects
        .get_component_mut::<Boat>(&first)
        .unwrap()
        .moving = true;
    advance_ticks(&mut world, 60 + 110);
    assert_eq!(boat_pos(&world, second), (1000, 1000), "anchored at last");
    assert!(
        boat_said(&drain(&mut rx), 7001),
        "and it shouts its arrival"
    );
}

/// `itemsound.ship_arrival_departure` on anchoring and on leaving.
#[test]
fn a_ferry_plays_its_sound_on_arrival_and_departure() {
    let (mut world, _tx, _db, _l) = test_world();
    let mut rx = ingame_player(&mut world, 1, 100, 1000, 1200, -3600);
    let route = world.boat_routes.register(RouteDef {
        waypoints: vec![dock(1000, 1000), wp(3000, 1000)],
        schedules: vec![sched(None, Some(ShipSound::Docks), 1000)],
    });
    // Spawns at (3000, 1000) and sails for the harbor.
    let boat = boats::spawn_boat(&mut world, route, 0);
    drain(&mut rx);
    let sound = |packets: &[Vec<u8>]| {
        packets
            .iter()
            .filter(|p| {
                p[0] == server_packets::opcodes::PLAY_SOUND
                    && p.windows(4).any(|w| w == boat.to_le_bytes())
            })
            .count()
    };

    advance_ticks(&mut world, 105);
    assert_eq!(boat_pos(&world, boat), (1000, 1000));
    assert_eq!(sound(&drain(&mut rx)), 1, "on anchoring");

    advance_ticks(&mut world, 15);
    assert_eq!(sound(&drain(&mut rx)), 1, "on leaving");
}

/// `runEngine(180000)`: at boot the Gludin ferry makes no "arrived" shout;
/// three minutes later comes the five-minute warning (1626).
#[test]
fn the_gludin_ferry_starts_with_the_five_minute_warning_three_minutes_after_boot() {
    let (mut world, _tx, _db, _l) = test_world();
    world.cfg.general.allow_boat = true;
    let mut rx = ingame_player(&mut world, 1, 100, -95686, 150700, -3610);
    drain(&mut rx);
    boats::spawn_boats(&mut world);
    assert!(!boat_said(&drain(&mut rx), 986), "no arrival line at boot");

    advance_ticks(&mut world, 1799);
    assert!(!boat_said(&drain(&mut rx), 1626));
    advance_ticks(&mut world, 1);
    assert!(boat_said(&drain(&mut rx), 1626), "five minutes to Rune");
}

// ---------------------------------------------------------------------------
// Airships (AirShipGludioGracia, AirShipController)
// ---------------------------------------------------------------------------

fn scheduled_ship(world: &World, ship: i32) -> AirShip {
    world
        .objects
        .get_component::<AirShip>(&ship)
        .cloned()
        .expect("the scheduled airship")
}

/// `getNewAirShip` spawns the scheduled ship at 280 / 2000, but its paths are
/// `new VehiclePathPoint(x, y, z)`, i.e. 350 / 4000, which `executePath`
/// takes up: the first leg out of Gludio is flown at 350 and `ExAirShipInfo`
/// reports a rotation speed of 4000.
#[test]
fn the_scheduled_airship_flies_at_its_path_points_speed() {
    let (mut world, ..) = combat_test_world();
    let ship = airships::spawn_gludio_gracia(&mut world);
    let docked = scheduled_ship(&world, ship);
    assert_eq!((docked.speed, docked.rotation), (280, 2000), "as spawned");

    // `runEngine(60000)`: a minute later it leaves for the warp gate.
    for _ in 0..700 {
        if scheduled_ship(&world, ship).moving_to.is_some() {
            break;
        }
        advance_ticks(&mut world, 1);
    }
    let flying = scheduled_ship(&world, ship);
    assert_eq!(
        flying.moving_to,
        Some((-151202, 252556, 231)),
        "first point"
    );
    assert_eq!((flying.speed, flying.rotation), (350, 4000));
    let dist =
        crate::game_loop::space::distance::dist3d_xyz(-149378, 252552, 198, -151202, 252556, 231);
    assert_eq!(
        flying.travel_ticks,
        data::model::ticks::ms_to_ticks((dist / 350.0 * 1000.0) as u64).max(1),
        "the leg takes distance / 350"
    );
}

/// A clan airship's paths name their speeds (280 / 2000), and Keucereus
/// South's arrival points are the 350 / 4000 kind: the ship takes up each.
#[test]
fn a_clan_airships_arrival_takes_its_points_speeds() {
    use crate::game_loop::space::clan_airships::DOCKS;
    let (mut world, ..) = combat_test_world();
    world.air_ship_licenses.insert(77, 600);
    for (dock, want) in [(0usize, (280, 2000)), (3, (350, 4000))] {
        let ship = crate::game_loop::space::clan_airships::spawn(&mut world, 77, DOCKS[dock].spawn)
            .expect("licensed");
        airships::execute_path(&mut world, ship, DOCKS[dock].arrival);
        let a = scheduled_ship(&world, ship);
        assert_eq!((a.speed, a.rotation), want, "dock {}", DOCKS[dock].name);
        airships::delete_ship(&mut world, ship);
    }
}
