//! `AggroDistanceCheck` — the chase leash in `AttackableAI.thinkAttack`.
//!
//! A monster dragged past its leash radius forgets every attacker, heals to
//! full and snaps back onto its spawn point with its escort. The dist enables
//! it (`NPC.ini`: `AggroDistanceCheckEnabled = True`, 2000 / 4000 units,
//! `RestoreLife = True`) — the `Default` config the fixtures use matches Java's
//! own code defaults (on, 1500 / 3000), so the numbers below are the 1500 one.

use super::*;
use crate::game_loop::space::position;

use crate::model::components::stats::Vitals;
use crate::model::npc::{AggroList, Npc, NpcAi, NpcIntention};

const PLAYER: i32 = 3001;
const MOB: i32 = NPC_OID;
const MOB_ID: i32 = 45000;

/// A hurt monster standing at `at`, mid-fight with the player, whose spawn
/// point is `home`. Returns its object id.
fn place_dragged_mob(
    world: &mut World,
    type_name: &str,
    at: (i32, i32),
    home: (i32, i32, i32),
    chase_range: i32,
) -> i32 {
    add_test_npc(world, MOB, MOB_ID, type_name, 20, at.0, at.1, 0);
    {
        let npc = world.objects.get_component_mut::<Npc>(&MOB).unwrap();
        npc.spawn_loc = home;
        npc.chase_range = chase_range;
    }
    hurt(world, MOB);
    engage(world, MOB);
    MOB
}

fn hurt(world: &mut World, oid: i32) {
    let v = world.objects.get_component_mut::<Vitals>(&oid).unwrap();
    v.cur_hp = 10.0;
    v.cur_mp = 5.0;
}

/// Put the mob into the attack loop with the player at the top of its hate.
fn engage(world: &mut World, oid: i32) {
    add_hate(world, oid, PLAYER, 100.0, 100.0);
    let tick = world.tick;
    let ai = world.objects.get_component_mut::<NpcAi>(&oid).unwrap();
    ai.intention = NpcIntention::Attack;
    ai.global_aggro = 0;
    // Well past this think, so the *leash* is what fires and not the
    // attack-timeout branch below it (which also relocates).
    ai.attack_timeout_tick = tick + 10_000;
}

fn pos_of(world: &World, oid: i32) -> (i32, i32, i32) {
    position::pos_of(world, oid).expect("spawned mob has a position")
}

fn hate_count(world: &World, oid: i32) -> usize {
    world
        .objects
        .get_component::<AggroList>(&oid)
        .map(|a| a.0.len())
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// The leash itself.
// ---------------------------------------------------------------------------

/// The operator-facing behaviour: drag a mob far enough and it teleports back
/// onto its spawn point at full HP/MP, with an empty hate list.
#[test]
fn a_mob_dragged_past_the_leash_walks_home_at_full_hp() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, PLAYER, 2000, 0);
    // 2000 from home, leash is 1500.
    place_dragged_mob(&mut world, "Monster", (2000, 0), (0, 0, 0), 0);
    drain(&mut rx);

    ai::npc_ai_tick(&mut world);
    // The mob walks home (`setIntentionMoveTo(spawn)`), then goes quiet.
    advance_world(&mut world, 600);

    assert_eq!(pos_of(&world, MOB), (0, 0, 0), "walked back onto its spawn");
    let v = world.objects.get_component::<Vitals>(&MOB).unwrap();
    assert_eq!(v.cur_hp, v.max_hp as f64, "healed to full HP");
    assert_eq!(v.cur_mp, v.max_mp as f64, "healed to full MP");
    assert_eq!(hate_count(&world, MOB), 0, "forgot every attacker");
    assert_eq!(
        world
            .objects
            .get_component::<NpcAi>(&MOB)
            .unwrap()
            .intention,
        NpcIntention::Active,
        "back to the scan loop"
    );
    assert!(
        !world.objects.has_component::<Movement>(&MOB),
        "the in-flight chase is dropped, or the movement sweep drags it back out"
    );
}

/// The zero case: inside the leash radius the mob keeps its target, its wounds
/// and its position.
#[test]
fn a_mob_inside_the_leash_keeps_chasing() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, PLAYER, 1000, 0);
    // 1000 from home — under the 1500 leash.
    place_dragged_mob(&mut world, "Monster", (1000, 0), (0, 0, 0), 0);
    drain(&mut rx);

    ai::npc_ai_tick(&mut world);

    assert_ne!(pos_of(&world, MOB), (0, 0, 0), "not sent home");
    assert_eq!(hate_count(&world, MOB), 1, "still hates the player");
    let v = world.objects.get_component::<Vitals>(&MOB).unwrap();
    assert_eq!(v.cur_hp, 10.0, "not healed");
}

/// `spawn.getChaseRange()` — a spawn line that says `chaseRange="5000"` lets
/// its mobs follow that far before the leash bites. Silent Valley and Tower of
/// Insolence use this on the dist.
#[test]
fn a_spawn_line_chase_range_widens_the_leash() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, PLAYER, 4000, 0);
    // 4000 out: past the global 1500, well inside this line's 5000.
    place_dragged_mob(&mut world, "Monster", (4000, 0), (0, 0, 0), 5000);
    drain(&mut rx);

    ai::npc_ai_tick(&mut world);

    assert_ne!(
        pos_of(&world, MOB),
        (0, 0, 0),
        "chaseRange overrode the leash"
    );
    assert_eq!(hate_count(&world, MOB), 1, "still hates the player");
}

/// Java takes `max(MAX_DRIFT_RANGE, chaseRange)`, so a chase range *below* the
/// mob's own random-walk radius can never shrink the leash under it.
#[test]
fn a_chase_range_under_the_drift_radius_is_floored_at_it() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, PLAYER, 250, 0);
    // chaseRange 100 < MaxDriftRange 300, and the mob is 250 out: inside the
    // floor, so the leash must not fire on a mob that merely wandered.
    place_dragged_mob(&mut world, "Monster", (250, 0), (0, 0, 0), 100);
    drain(&mut rx);

    ai::npc_ai_tick(&mut world);

    assert_ne!(
        pos_of(&world, MOB),
        (0, 0, 0),
        "still floored at MaxDriftRange"
    );
    assert_eq!(hate_count(&world, MOB), 1, "still hates the player");
}

// ---------------------------------------------------------------------------
// Exemptions.
// ---------------------------------------------------------------------------

/// Grand bosses are never leashed — their own scripts own their reset rules.
#[test]
fn a_grand_boss_is_never_leashed() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, PLAYER, 8000, 0);
    place_dragged_mob(&mut world, "GrandBoss", (8000, 0), (0, 0, 0), 0);
    drain(&mut rx);

    ai::npc_ai_tick(&mut world);

    assert_ne!(pos_of(&world, MOB), (0, 0, 0), "grand boss exempt");
    assert_eq!(hate_count(&world, MOB), 1, "keeps its hate");
}

/// A raid boss only leashes under `AggroDistanceCheckRaids` — off in the
/// fixture config (Java's code default), on in this dist's `NPC.ini`.
#[test]
fn a_raid_leashes_only_when_the_raid_flag_is_set() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, PLAYER, 5000, 0);
    place_dragged_mob(&mut world, "RaidBoss", (5000, 0), (0, 0, 0), 0);
    drain(&mut rx);

    ai::npc_ai_tick(&mut world);
    assert_ne!(pos_of(&world, MOB), (0, 0, 0), "raids exempt by default");

    // Turn the flag on: 5000 is past the 3000 raid range.
    world.cfg.npc.aggro_distance_check_raids = true;
    ai::npc_ai_tick(&mut world);
    advance_world(&mut world, 3000);
    assert_eq!(pos_of(&world, MOB), (0, 0, 0), "raid leashed once enabled");
}

/// A route walker's home is wherever its route has it, so `!npc.isWalker()`
/// keeps the leash off it.
#[test]
fn a_route_walker_is_never_leashed() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, PLAYER, 2000, 0);
    place_dragged_mob(&mut world, "Monster", (2000, 0), (0, 0, 0), 0);
    world.objects.add_components(
        &MOB,
        crate::game_loop::walkers::WalkState {
            route_idx: 0,
            node: 0,
            forward: true,
            travelling: false,
            resume_at: 0,
        },
    );
    drain(&mut rx);

    ai::npc_ai_tick(&mut world);

    assert_ne!(pos_of(&world, MOB), (0, 0, 0), "walker exempt");
}

/// `AggroDistanceCheckRestoreLife = False` sends the mob home still wounded.
#[test]
fn restore_life_off_sends_the_mob_home_hurt() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    world.cfg.npc.aggro_distance_check_restore_life = false;
    let mut rx = ingame_caster(&mut world, 1, PLAYER, 2000, 0);
    place_dragged_mob(&mut world, "Monster", (2000, 0), (0, 0, 0), 0);
    drain(&mut rx);

    ai::npc_ai_tick(&mut world);
    // The mob walks home (`setIntentionMoveTo(spawn)`), then goes quiet.
    advance_world(&mut world, 600);

    assert_eq!(pos_of(&world, MOB), (0, 0, 0), "still goes home");
    assert_eq!(
        world.objects.get_component::<Vitals>(&MOB).unwrap().cur_hp,
        10.0,
        "but keeps its wounds"
    );
}

/// `AggroDistanceCheckEnabled = False` turns the whole block off.
#[test]
fn the_leash_can_be_switched_off() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    world.cfg.npc.aggro_distance_check_enabled = false;
    let mut rx = ingame_caster(&mut world, 1, PLAYER, 2000, 0);
    place_dragged_mob(&mut world, "Monster", (2000, 0), (0, 0, 0), 0);
    drain(&mut rx);

    ai::npc_ai_tick(&mut world);

    assert_ne!(pos_of(&world, MOB), (0, 0, 0), "leash disabled");
    assert_eq!(hate_count(&world, MOB), 1, "keeps its hate");
}

// ---------------------------------------------------------------------------
// "Minions should return as well."
// ---------------------------------------------------------------------------

/// The escort goes home with its leader — to the *leader's* spawn point, which
/// is what Java passes down — healed and with an empty hate list of its own.
#[test]
fn the_escort_returns_home_with_its_leader() {
    use crate::data::npc_data::MinionHolder;

    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, PLAYER, 2000, 0);

    const MINION_ID: i32 = 45001;
    let mut m = crate::data::npc_data::default_template(MINION_ID);
    m.type_name = "Monster".into();
    m.base_hp_max = 200.0;
    m.base_run_spd = 120.0;
    world.data.npc_data.insert_for_test(m);
    let mut leader = crate::data::npc_data::default_template(MOB_ID);
    leader.type_name = "Monster".into();
    leader.level = 20;
    leader.base_hp_max = 1000.0;
    leader.minions = vec![MinionHolder {
        npc_id: MINION_ID,
        count: 2,
        group: "Privates".into(),
    }];
    world.data.npc_data.insert_for_test(leader);
    // `add_test_npc` hand-places the leader on the allocator's next id.
    world.next_npc_object_id = MOB + 1;

    place_dragged_mob(&mut world, "Monster", (2000, 0), (0, 0, 0), 0);
    crate::game_loop::npc::minions::spawn_minions(&mut world, MOB);
    let escort = crate::game_loop::npc::minions::live_pack(&world, MOB);
    assert_eq!(escort.len(), 2, "escort spawned");
    for &oid in &escort {
        hurt(&mut world, oid);
        engage(&mut world, oid);
    }
    drain(&mut rx);

    ai::npc_ai_tick(&mut world);
    // The mob walks home (`setIntentionMoveTo(spawn)`), then goes quiet.
    // The escort walks to the leader's spawn point too; once there it is an
    // ordinary idle mob again, so it is checked as it arrives.
    advance_world(&mut world, 400);

    assert_eq!(pos_of(&world, MOB), (0, 0, 0), "leader went home");
    for oid in escort {
        let (x, y, _) = pos_of(&world, oid);
        assert!(
            x.abs() < 400 && y.abs() < 400,
            "minion went back toward the leader's spawn point, not to the player: ({x}, {y})"
        );
        let v = world.objects.get_component::<Vitals>(&oid).unwrap();
        assert_eq!(v.cur_hp, v.max_hp as f64, "minion healed to full");
        assert_eq!(hate_count(&world, oid), 0, "minion forgot its attacker");
    }
}

/// `thinkActive`'s "Minions following leader": an idle minion far from its
/// leader sets off toward it.
#[test]
fn an_idle_minion_walks_back_to_its_leader() {
    use crate::data::npc_data::MinionHolder;
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    // A player nearby keeps the region awake.
    let _rx = ingame_caster(&mut world, 1, PLAYER, 300, 0);
    const MINION_ID: i32 = 45002;
    let mut m = crate::data::npc_data::default_template(MINION_ID);
    m.type_name = "Monster".into();
    m.base_hp_max = 200.0;
    world.data.npc_data.insert_for_test(m);
    let mut leader = crate::data::npc_data::default_template(MOB_ID);
    leader.type_name = "Monster".into();
    leader.level = 20;
    leader.base_hp_max = 1000.0;
    leader.minions = vec![MinionHolder {
        npc_id: MINION_ID,
        count: 1,
        group: "Privates".into(),
    }];
    world.data.npc_data.insert_for_test(leader);
    world.next_npc_object_id = MOB + 1;
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 20, 0, 0, 0);
    crate::game_loop::npc::minions::spawn_minions(&mut world, MOB);
    let minion = crate::game_loop::npc::minions::live_pack(&world, MOB)[0];
    world
        .objects
        .get_component_mut::<Position>(&minion)
        .unwrap()
        .x = 900;
    world.objects.remove_component::<Movement>(&minion);

    ai::npc_ai_tick(&mut world);

    assert!(
        world.objects.has_component::<Movement>(&minion),
        "the minion is walking back to its leader"
    );
}

/// `AttackableAI`'s return-home test reads the **spawn territory** when the
/// spawn line has one: a mob wandering anywhere inside it is home however far
/// the last rolled spawn point is, and one outside it walks back.
#[test]
fn a_territory_spawn_is_home_anywhere_inside_its_territory() {
    use crate::data::spawn_data::{NpcSpawnDef, SpawnGroup, SpawnTemplate, Territory, ZoneForm};
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    let mut t = crate::data::npc_data::default_template(MOB_ID);
    t.type_name = "Monster".into();
    t.level = 20;
    t.base_hp_max = 500.0;
    t.can_move = true;
    t.random_walk = false;
    world.data.npc_data.insert_for_test(t);
    world.data.spawn_data.spawns.push(SpawnTemplate {
        file: "test/territory.xml".to_string(),
        name: None,
        ai: None,
        spawn_by_default: true,
        parameters: Default::default(),
        territories: vec![],
        banned_territories: vec![],
        groups: vec![SpawnGroup {
            name: None,
            spawn_by_default: true,
            territories: vec![Territory {
                name: None,
                form: ZoneForm::Cuboid {
                    x1: -1000,
                    x2: 1000,
                    y1: -1000,
                    y2: 1000,
                },
                min_z: -100,
                max_z: 100,
            }],
            banned_territories: vec![],
            npcs: vec![NpcSpawnDef {
                npc_id: MOB_ID,
                count: 1,
                loc: None,
                respawn_secs: 60,
                respawn_random_secs: 0,
                respawn_pattern: None,
                chase_range: 0,
                db_save: false,
                locations: vec![],
                minions: vec![],
            }],
        }],
    });
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 20, 800, 0, 0);
    world
        .objects
        .add_components(&MOB, crate::model::spawn_table::SpawnLineNpc);
    {
        let npc = world.objects.get_component_mut::<Npc>(&MOB).unwrap();
        npc.spawn_ref = (0, 0, 0);
        // The last rolled point is far away: a fixed-point mob would be
        // "drifted" here, a territory mob is not.
        npc.spawn_loc = (-900, 0, 0);
    }
    world
        .objects
        .get_component_mut::<NpcAi>(&MOB)
        .unwrap()
        .global_aggro = 0;
    let moving = |w: &World| {
        w.objects
            .has_component::<crate::model::components::space::Movement>(&MOB)
    };

    advance_world(&mut world, 30);
    assert!(!moving(&world), "inside the territory: already home");

    world
        .objects
        .get_component_mut::<crate::model::components::space::Position>(&MOB)
        .unwrap()
        .x = 3000;
    advance_world(&mut world, 30);
    assert!(moving(&world), "outside the territory: walks back");
}
