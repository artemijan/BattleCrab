//! Raid-boss persistence (G21 slice 3): `DBSpawnManager` / `npc_respawns`.

use super::*;

use crate::game_loop;
use data::model::components::stats::Vitals;
use db::NpcRespawnRow;

const BOSS_ID: i32 = 25999;

/// Register a raid-boss template plus a `dbSave` spawn line for it, exactly as
/// `RaidbossSpawns.xml` declares one (24 h respawn).
fn boss_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    let mut t = data::npc_data::default_template(BOSS_ID);
    t.type_name = "RaidBoss".into();
    t.name = "Test Raid Boss".into();
    t.level = 60;
    t.base_hp_max = 10_000.0;
    t.base_mp_max = 2_000.0;
    t.collision_radius = 20.0;
    world.data.npc_data.insert_for_test(t);

    world
        .data
        .spawn_data
        .spawns
        .push(data::spawn_data::SpawnTemplate {
            file: "test/boss.xml".to_string(),
            ai: None,
            parameters: Default::default(),
            groups: vec![data::spawn_data::SpawnGroup {
                name: None,
                spawn_by_default: true,
                npcs: vec![data::spawn_data::NpcSpawnDef {
                    npc_id: BOSS_ID,
                    count: 1,
                    loc: Some(data::spawn_data::FixedLoc {
                        x: 5000,
                        y: 5000,
                        z: 0,
                        heading: 0,
                    }),
                    respawn_secs: 86_400,
                    respawn_random_secs: 0,
                    chase_range: 0,
                    db_save: true,
                    locations: Vec::new(),
                    minions: Vec::new(),
                    parameters: Default::default(),
                }],
                territories: Vec::new(),
                banned_territories: Vec::new(),
            }],
            name: Some("test_raidboss".into()),
            territories: Vec::new(),
            banned_territories: Vec::new(),
        });
    world.id_pool = 0x2100_0000..0x2100_1000;
    (world, db, l)
}

fn live_boss(world: &mut World) -> Option<i32> {
    let mut found = None;
    world
        .objects
        .for_each_mut::<(&model::npc::Npc, &Vitals)>(|(n, v)| {
            if n.npc_id == BOSS_ID && !v.dead {
                found = Some(n.object_id);
            }
        });
    found
}

fn now_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

fn row(respawn_time: i64, cur_hp: f64, cur_mp: f64) -> NpcRespawnRow {
    NpcRespawnRow {
        npc_id: BOSS_ID,
        x: 5000,
        y: 5000,
        z: 0,
        heading: 0,
        respawn_time,
        cur_hp,
        cur_mp,
    }
}

// ---------------------------------------------------------------------------
fn npc_respawn_delay(world: &World) -> u64 {
    world
        .scheduler
        .pending_for_test()
        .into_iter()
        .find_map(|(tick, task)| {
            matches!(
                task,
                crate::game_loop::scheduler::ScheduledTask::NpcRespawn { .. }
            )
            .then_some(tick - world.tick)
        })
        .expect("a respawn was scheduled")
}
/// `DBSpawnManager.updateStatus`: `respawnMinDelay = getRespawnMinDelay() *
/// RAID_MIN_RESPAWN_MULTIPLIER` (and the same for max) *before* the window is
/// rolled — so halving the multipliers halves the wait. Only the DB-backed
/// bosses go through that manager, which the sibling test below pins.
#[test]
fn raid_respawn_multipliers_scale_a_boss_window_before_it_is_rolled() {
    let respawn_delay_ticks = |mult: f64| {
        let (mut world, _db, _l) = boss_world();
        world.cfg.npc.raid_min_respawn_multiplier = mult;
        world.cfg.npc.raid_max_respawn_multiplier = mult;
        game_loop::npc::spawn::spawn_all(&mut world);
        crate::game_loop::npc::bosses::boss_respawn::resolve_boot(&mut world, Vec::new());
        let oid = live_boss(&mut world).expect("boss placed");
        crate::game_loop::npc::death::npc_do_die(&mut world, oid, 0);
        // `Npc.doDie` → `updateStatus` schedules it; the decay adds nothing.
        crate::game_loop::npc::death::handle_npc_decay(&mut world, oid);
        npc_respawn_delay(&world)
    };

    // The spawn line says 86 400 s with no random spread, so the roll is exact
    // and the multiplier is the only thing that can move the number.
    assert_eq!(
        respawn_delay_ticks(1.0),
        86_400 * 10,
        "the shipped 1.0 must leave the window alone"
    );
    assert_eq!(
        respawn_delay_ticks(0.5),
        43_200 * 10,
        "halving the multiplier halves the wait"
    );
    assert_eq!(respawn_delay_ticks(2.0), 172_800 * 10);
}

/// The other half of that rule: an *ordinary* spawn line respawns through
/// `Spawn.decreaseCount`, which never sees the raid multipliers. Without the
/// `db_saved` guard the multiplier would rescale every mob in the world.
#[test]
fn the_raid_respawn_multipliers_leave_ordinary_spawns_alone() {
    let (mut world, _db, _l) = boss_world();
    world.cfg.npc.raid_min_respawn_multiplier = 0.5;
    world.cfg.npc.raid_max_respawn_multiplier = 0.5;
    // Same line, but not DB-backed.
    world.data.spawn_data.spawns[0].groups[0].npcs[0].db_save = false;
    game_loop::npc::spawn::spawn_all(&mut world);
    let oid = live_boss(&mut world).expect("a non-dbSave line spawns statically");
    crate::game_loop::npc::death::npc_do_die(&mut world, oid, 0);
    crate::game_loop::npc::death::handle_npc_decay(&mut world, oid);
    let delay = npc_respawn_delay(&world);
    assert_eq!(
        delay,
        86_400 * 10,
        "an ordinary spawn's window must not be scaled"
    );
}

/// `DatabaseSpawnManager` owns a `dbSave` boss's respawn: `Npc.doDie` rolls
/// it at the death, so the wait does not start only when the corpse decays,
/// and `Npc.onDecay` skips `decreaseCount` for it — the decay adds no second
/// respawn, and a boss deleted alive does not come back.
#[test]
fn a_db_boss_respawn_runs_from_its_death_and_once() {
    let (mut world, _db, _l) = boss_world();
    game_loop::npc::spawn::spawn_all(&mut world);
    crate::game_loop::npc::bosses::boss_respawn::resolve_boot(&mut world, Vec::new());
    let respawns = |world: &World| {
        world
            .scheduler
            .pending_for_test()
            .into_iter()
            .filter(|(_, task)| {
                matches!(
                    task,
                    crate::game_loop::scheduler::ScheduledTask::NpcRespawn { .. }
                )
            })
            .count()
    };
    let oid = live_boss(&mut world).expect("boss placed");
    crate::game_loop::npc::death::npc_do_die(&mut world, oid, 0);
    assert_eq!(respawns(&world), 1, "scheduled at the death");
    assert_eq!(npc_respawn_delay(&world), 86_400 * 10);
    crate::game_loop::npc::death::handle_npc_decay(&mut world, oid);
    assert_eq!(respawns(&world), 1, "the decay schedules no second one");

    let (mut world, _db, _l) = boss_world();
    game_loop::npc::spawn::spawn_all(&mut world);
    crate::game_loop::npc::bosses::boss_respawn::resolve_boot(&mut world, Vec::new());
    let oid = live_boss(&mut world).expect("boss placed");
    crate::game_loop::npc::death::on_decay(&mut world, oid);
    assert!(live_boss(&mut world).is_none(), "removed");
    assert_eq!(respawns(&world), 0, "deleted alive, it stays gone");
}

#[test]
fn static_pass_defers_db_save_spawns_instead_of_placing_them() {
    // The whole ownership split: `spawn_all` must NOT place a dbSave boss, or
    // the DB restore below would double-spawn it.
    let (mut world, _db, _l) = boss_world();

    game_loop::npc::spawn::spawn_all(&mut world);

    assert!(
        live_boss(&mut world).is_none(),
        "a dbSave boss must not be placed by the static spawn pass"
    );
    assert_eq!(
        world.pending_boss_spawns.len(),
        1,
        "it should be queued for DBSpawnManager instead"
    );
}

#[test]
fn boss_with_no_stored_row_spawns_at_full_hp_and_is_persisted() {
    let (mut world, mut db, _l) = boss_world();
    game_loop::npc::spawn::spawn_all(&mut world);

    crate::game_loop::npc::bosses::boss_respawn::resolve_boot(&mut world, Vec::new());

    let oid = live_boss(&mut world).expect("fresh DB → boss spawns");
    let v = world.objects.get_component::<Vitals>(&oid).unwrap();
    assert_eq!(v.cur_hp, v.max_hp as f64, "no stored row → full HP");
    let cmds = drain_db(&mut db);
    assert!(
        cmds.iter().any(|c| matches!(
            c,
            db::DbCommand::StoreNpcRespawn {
                npc_id: BOSS_ID,
                respawn_time: 0,
                ..
            }
        )),
        "a newly placed boss inserts its row (Java addNewSpawn storeInDb=true)"
    );
}

#[test]
fn stored_hp_is_restored_across_a_restart() {
    // The gate: a boss left at 1200/10000 comes back at 1200, not full.
    let (mut world, _db, _l) = boss_world();
    game_loop::npc::spawn::spawn_all(&mut world);

    crate::game_loop::npc::bosses::boss_respawn::resolve_boot(
        &mut world,
        vec![row(0, 1200.0, 300.0)],
    );

    let oid = live_boss(&mut world).expect("alive row → boss spawns");
    let v = world.objects.get_component::<Vitals>(&oid).unwrap();
    assert_eq!(v.cur_hp, 1200.0, "stored HP must survive the restart");
    assert_eq!(v.cur_mp, 300.0, "stored MP too");
}

#[test]
fn a_boss_still_on_its_respawn_timer_does_not_spawn() {
    let (mut world, _db, _l) = boss_world();
    game_loop::npc::spawn::spawn_all(&mut world);

    // Due in an hour.
    crate::game_loop::npc::bosses::boss_respawn::resolve_boot(
        &mut world,
        vec![row(now_ms() + 3_600_000, 0.0, 0.0)],
    );

    assert!(
        live_boss(&mut world).is_none(),
        "a boss killed before the restart stays dead until its time"
    );
    assert!(
        world.boss_spawn_refs.contains_key(&BOSS_ID),
        "but it is tracked for the scheduled respawn"
    );
}

#[test]
fn an_elapsed_respawn_time_spawns_the_boss_immediately() {
    let (mut world, _db, _l) = boss_world();
    game_loop::npc::spawn::spawn_all(&mut world);

    // Due an hour ago — the server was down past the window.
    crate::game_loop::npc::bosses::boss_respawn::resolve_boot(
        &mut world,
        vec![row(now_ms() - 3_600_000, 0.0, 0.0)],
    );

    let oid = live_boss(&mut world).expect("overdue boss spawns at boot");
    let v = world.objects.get_component::<Vitals>(&oid).unwrap();
    assert_eq!(
        v.cur_hp, v.max_hp as f64,
        "a respawn is a fresh boss, at full HP"
    );
}

#[test]
fn a_dead_rows_zero_hp_is_not_restored_onto_a_respawned_boss() {
    // Guard against the obvious bug: a row written at death holds currentHp 0,
    // and restoring that literally would spawn a corpse.
    let (mut world, _db, _l) = boss_world();
    game_loop::npc::spawn::spawn_all(&mut world);

    crate::game_loop::npc::bosses::boss_respawn::resolve_boot(
        &mut world,
        vec![row(now_ms() - 1000, 0.0, 0.0)],
    );

    let oid = live_boss(&mut world).expect("spawns");
    let v = world.objects.get_component::<Vitals>(&oid).unwrap();
    assert!(v.cur_hp > 0.0, "must not spawn on 0 HP");
    assert!(!v.dead);
}

#[test]
fn stored_hp_above_the_template_max_is_clamped() {
    let (mut world, _db, _l) = boss_world();
    game_loop::npc::spawn::spawn_all(&mut world);

    crate::game_loop::npc::bosses::boss_respawn::resolve_boot(
        &mut world,
        vec![row(0, 999_999.0, 999_999.0)],
    );

    let oid = live_boss(&mut world).expect("spawns");
    let v = world.objects.get_component::<Vitals>(&oid).unwrap();
    assert_eq!(
        v.cur_hp, v.max_hp as f64,
        "a stale over-max row clamps rather than over-filling"
    );
}

#[test]
fn killing_a_boss_banks_its_absolute_respawn_time() {
    let (mut world, mut db, _l) = boss_world();
    game_loop::npc::spawn::spawn_all(&mut world);
    crate::game_loop::npc::bosses::boss_respawn::resolve_boot(&mut world, Vec::new());
    let oid = live_boss(&mut world).expect("spawned");
    let _ = drain_db(&mut db); // discard the spawn-time insert

    // Kill it: `Npc.doDie` banks the time, the corpse need not decay.
    crate::game_loop::npc::death::npc_do_die(&mut world, oid, 0);

    let cmds = drain_db(&mut db);
    let banked = cmds.iter().find_map(|c| match c {
        db::DbCommand::StoreNpcRespawn {
            npc_id: BOSS_ID,
            respawn_time,
            ..
        } => Some(*respawn_time),
        _ => None,
    });
    let banked = banked.expect("a dbSave boss's death must write its respawn row");
    // 24 h out, give or take the moment the test ran.
    let expected = now_ms() + 86_400 * 1000;
    assert!(
        (banked - expected).abs() < 60_000,
        "expected the respawn banked ~24h out, got a {} ms difference",
        banked - expected
    );
}

/// Only `dbSave` spawns are DB-owned; a normal mob dying must not touch the
/// table (there are tens of thousands of them). The same spawn line is killed
/// with the flag and without.
#[test]
fn an_ordinary_monster_death_writes_no_respawn_row() {
    for db_save in [true, false] {
        let (mut world, mut db, _l) = boss_world();
        world.data.spawn_data.spawns.last_mut().unwrap().groups[0].npcs[0].db_save = db_save;
        game_loop::npc::spawn::spawn_all(&mut world);
        crate::game_loop::npc::bosses::boss_respawn::resolve_boot(&mut world, Vec::new());
        let oid = live_boss(&mut world).expect("placed");
        drain_db(&mut db);

        crate::game_loop::npc::death::npc_do_die(&mut world, oid, 0);
        crate::game_loop::npc::death::handle_npc_decay(&mut world, oid);

        assert_eq!(
            drain_db(&mut db)
                .iter()
                .any(|c| matches!(c, db::DbCommand::StoreNpcRespawn { .. })),
            db_save,
            "dbSave = {db_save}"
        );
    }
}

#[test]
fn shutdown_flushes_living_boss_hp() {
    let (mut world, mut db, _l) = boss_world();
    game_loop::npc::spawn::spawn_all(&mut world);
    crate::game_loop::npc::bosses::boss_respawn::resolve_boot(&mut world, Vec::new());
    let oid = live_boss(&mut world).expect("spawned");
    world
        .objects
        .get_component_mut::<Vitals>(&oid)
        .unwrap()
        .cur_hp = 4321.0;
    let _ = drain_db(&mut db);

    crate::game_loop::npc::bosses::boss_respawn::save_all_bosses(&mut world);

    let cmds = drain_db(&mut db);
    assert!(
        cmds.iter().any(
            |c| matches!(c, db::DbCommand::StoreNpcRespawn { npc_id: BOSS_ID, cur_hp, respawn_time: 0, .. }
                if (*cur_hp - 4321.0).abs() < 0.5)
        ),
        "the shutdown flush must write the boss's current HP"
    );
}

// ---------------------------------------------------------------------------
// Real datapack.

#[test]
fn real_dist_flags_raid_bosses_as_db_save() {
    let spawns = dist::spawns();
    let db_save_count: usize = spawns
        .spawns
        .iter()
        .flat_map(|t| t.groups.iter())
        .flat_map(|g| g.npcs.iter())
        .filter(|d| d.db_save)
        .count();
    // 251 `dbSave="true"` lines on this dist, all in RaidbossSpawns.xml.
    assert_eq!(
        db_save_count, 251,
        "expected the dist's 251 dbSave raid-boss spawns"
    );
}

/// `npc.deleteMe()` on a living spawn-list NPC runs `onDecay`, so its spawn
/// line respawns it (`Spawn.decreaseCount`), as a corpse's decay does. A
/// script that removes a spawned NPC (Q10764's chained spirits) does not take
/// it out of the world for good.
#[test]
fn deleting_a_living_spawn_list_npc_schedules_its_respawn() {
    let (mut world, _db, _l) = boss_world();
    world.data.spawn_data.spawns[0].groups[0].npcs[0].db_save = false;
    game_loop::npc::spawn::spawn_all(&mut world);
    let oid = live_boss(&mut world).expect("spawned");
    crate::game_loop::npc::death::on_decay(&mut world, oid);
    assert!(live_boss(&mut world).is_none(), "removed");
    assert_eq!(npc_respawn_delay(&world), 86_400 * 10);
}
