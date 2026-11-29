//! Raid-boss persistence (G21 slice 3): `DBSpawnManager` / `npc_respawns`.

use super::*;

use crate::db::NpcRespawnRow;
use crate::game_loop;
use crate::model::components::stats::Vitals;

const BOSS_ID: i32 = 25999;

/// Register a raid-boss template plus a `dbSave` spawn line for it, exactly as
/// `RaidbossSpawns.xml` declares one (24 h respawn).
fn boss_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    let mut t = crate::data::npc_data::default_template(BOSS_ID);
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
        .push(crate::data::spawn_data::SpawnTemplate {
            file: "test/boss.xml".to_string(),
            ai: None,
            spawn_by_default: true,
            parameters: Default::default(),
            groups: vec![crate::data::spawn_data::SpawnGroup {
                name: None,
                spawn_by_default: true,
                npcs: vec![crate::data::spawn_data::NpcSpawnDef {
                    npc_id: BOSS_ID,
                    count: 1,
                    loc: Some(crate::data::spawn_data::FixedLoc {
                        x: 5000,
                        y: 5000,
                        z: 0,
                        heading: 0,
                    }),
                    respawn_secs: 86_400,
                    respawn_random_secs: 0,
                    respawn_pattern: None,
                    chase_range: 0,
                    db_save: true,
                    locations: Vec::new(),
                    minions: Vec::new(),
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
            matches!(task, crate::scheduler::ScheduledTask::NpcRespawn { .. })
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
        game_loop::npc::spawn_all(&mut world);
        crate::game_loop::boss_respawn::resolve_boot(&mut world, Vec::new());
        let oid = live_boss(&mut world).expect("boss placed");
        crate::game_loop::npc::npc_do_die(&mut world, oid, 0);
        // The corpse has to decay before `decreaseCount` schedules the respawn.
        crate::game_loop::npc::handle_npc_decay(&mut world, oid);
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
    game_loop::npc::spawn_all(&mut world);
    let oid = live_boss(&mut world).expect("a non-dbSave line spawns statically");
    crate::game_loop::npc::npc_do_die(&mut world, oid, 0);
    crate::game_loop::npc::handle_npc_decay(&mut world, oid);
    let delay = npc_respawn_delay(&world);
    assert_eq!(
        delay,
        86_400 * 10,
        "an ordinary spawn's window must not be scaled"
    );
}

#[test]
fn static_pass_defers_db_save_spawns_instead_of_placing_them() {
    // The whole ownership split: `spawn_all` must NOT place a dbSave boss, or
    // the DB restore below would double-spawn it.
    let (mut world, _db, _l) = boss_world();

    game_loop::npc::spawn_all(&mut world);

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
    game_loop::npc::spawn_all(&mut world);

    crate::game_loop::boss_respawn::resolve_boot(&mut world, Vec::new());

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
    game_loop::npc::spawn_all(&mut world);

    crate::game_loop::boss_respawn::resolve_boot(&mut world, vec![row(0, 1200.0, 300.0)]);

    let oid = live_boss(&mut world).expect("alive row → boss spawns");
    let v = world.objects.get_component::<Vitals>(&oid).unwrap();
    assert_eq!(v.cur_hp, 1200.0, "stored HP must survive the restart");
    assert_eq!(v.cur_mp, 300.0, "stored MP too");
}

#[test]
fn a_boss_still_on_its_respawn_timer_does_not_spawn() {
    let (mut world, _db, _l) = boss_world();
    game_loop::npc::spawn_all(&mut world);

    // Due in an hour.
    crate::game_loop::boss_respawn::resolve_boot(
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
    game_loop::npc::spawn_all(&mut world);

    // Due an hour ago — the server was down past the window.
    crate::game_loop::boss_respawn::resolve_boot(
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
    game_loop::npc::spawn_all(&mut world);

    crate::game_loop::boss_respawn::resolve_boot(&mut world, vec![row(now_ms() - 1000, 0.0, 0.0)]);

    let oid = live_boss(&mut world).expect("spawns");
    let v = world.objects.get_component::<Vitals>(&oid).unwrap();
    assert!(v.cur_hp > 0.0, "must not spawn on 0 HP");
    assert!(!v.dead);
}

#[test]
fn stored_hp_above_the_template_max_is_clamped() {
    let (mut world, _db, _l) = boss_world();
    game_loop::npc::spawn_all(&mut world);

    crate::game_loop::boss_respawn::resolve_boot(&mut world, vec![row(0, 999_999.0, 999_999.0)]);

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
    game_loop::npc::spawn_all(&mut world);
    crate::game_loop::boss_respawn::resolve_boot(&mut world, Vec::new());
    let oid = live_boss(&mut world).expect("spawned");
    let _ = drain_db(&mut db); // discard the spawn-time insert

    // Kill it and run the corpse through to decay.
    {
        let v = world.objects.get_component_mut::<Vitals>(&oid).unwrap();
        v.cur_hp = 0.0;
        v.dead = true;
    }
    crate::game_loop::npc::handle_npc_decay(&mut world, oid);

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

#[test]
fn an_ordinary_monster_death_writes_no_respawn_row() {
    // Only dbSave spawns are DB-owned; a normal mob dying must not touch the
    // table (there are tens of thousands of them).
    let (mut world, mut db, _l) = boss_world();
    add_test_npc(&mut world, NPC_OID, 40001, "Monster", 5, 100, 0, 0);
    let _ = drain_db(&mut db);
    {
        let v = world.objects.get_component_mut::<Vitals>(&NPC_OID).unwrap();
        v.cur_hp = 0.0;
        v.dead = true;
    }
    crate::game_loop::npc::handle_npc_decay(&mut world, NPC_OID);

    let cmds = drain_db(&mut db);
    assert!(
        !cmds
            .iter()
            .any(|c| matches!(c, db::DbCommand::StoreNpcRespawn { .. })),
        "a plain monster must not write to npc_respawns"
    );
}

#[test]
fn shutdown_flushes_living_boss_hp() {
    let (mut world, mut db, _l) = boss_world();
    game_loop::npc::spawn_all(&mut world);
    crate::game_loop::boss_respawn::resolve_boot(&mut world, Vec::new());
    let oid = live_boss(&mut world).expect("spawned");
    world
        .objects
        .get_component_mut::<Vitals>(&oid)
        .unwrap()
        .cur_hp = 4321.0;
    let _ = drain_db(&mut db);

    crate::game_loop::boss_respawn::save_all_bosses(&mut world);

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
    // 107 `dbSave="true"` lines on this dist: 103 in RaidbossSpawns.xml and
    // 4 in Hellbound/Hellbound.xml.
    assert_eq!(
        db_save_count, 107,
        "expected the dist's 107 dbSave raid-boss spawns"
    );
}

/// `DatabaseSpawnManager.updateStatus`'s pattern arm: a `dbSave` boss with a
/// `respawnPattern` (Essence raids, `0 1-23/2 * * *`) is due back at the
/// pattern's next match, not after its `respawnTime`, and the raid
/// multipliers do not touch it.
#[test]
fn a_respawn_pattern_brings_the_boss_back_at_the_next_match() {
    let (mut world, _db, _l) = boss_world();
    world.cfg.npc.raid_min_respawn_multiplier = 0.5;
    world.cfg.npc.raid_max_respawn_multiplier = 0.5;
    let pattern = "0 1-23/2 * * *";
    world.data.spawn_data.spawns[0].groups[0].npcs[0].respawn_pattern = Some(pattern.into());
    game_loop::npc::spawn_all(&mut world);
    crate::game_loop::boss_respawn::resolve_boot(&mut world, Vec::new());
    let oid = live_boss(&mut world).expect("boss placed");
    crate::game_loop::npc::npc_do_die(&mut world, oid, 0);
    let before = now_ms();
    crate::game_loop::npc::handle_npc_decay(&mut world, oid);
    let after = now_ms();

    let p = commons::cron::SchedulingPattern::parse(pattern).unwrap();
    let (lo, hi) = (p.delay_from(after).unwrap(), p.delay_from(before).unwrap());
    let delay = npc_respawn_delay(&world);
    assert!(
        (crate::scheduler::ms_to_ticks(lo)..=crate::scheduler::ms_to_ticks(hi)).contains(&delay),
        "{delay} ticks, expected the pattern's delay ({lo}..={hi} ms)"
    );
    assert!(
        delay <= 2 * 3600 * 10,
        "the next odd hour is at most 2 h away"
    );
}

/// The `(id, status)` pairs of the `ExRaidBossSpawnInfo` answering `ids`.
fn spawn_info(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    ids: &[i32],
) -> Vec<(i32, i32)> {
    let mut body = (ids.len() as i32).to_le_bytes().to_vec();
    for id in ids {
        body.extend(id.to_le_bytes());
    }
    on_packet(
        world,
        1,
        ex_packet(
            crate::network::client_packets::ex_opcodes::EX_RAID_BOSS_SPAWN_INFO,
            &body,
        ),
    );
    let pkt = find_ex_opcode(
        rx,
        crate::network::server_packets::opcodes::EX_RAID_BOSS_SPAWN_INFO,
    )
    .unwrap();
    let ints: Vec<i32> = pkt[3..]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&c| i32::from_le_bytes(c))
        .collect();
    assert_eq!(ints[0], 0);
    assert_eq!(ints[1] as usize * 3, ints.len() - 2);
    ints[2..].chunks(3).map(|e| (e[0], e[1])).collect()
}

/// **`RequestRaidBossSpawnInfo`**: a standing `dbSave` boss is alive, in
/// combat with a hate list, dead once killed; an unknown id reads dead.
/// A registered grand boss that is gone reads dead, but Baium asleep
/// (status 0) reads alive.
#[test]
fn the_raid_boss_spawn_info_reads_each_status() {
    const BAIUM: i32 = 29020;
    let (mut world, _db, _l) = boss_world();
    game_loop::npc::spawn_all(&mut world);
    crate::game_loop::boss_respawn::resolve_boot(&mut world, Vec::new());
    let mut rx = ingame_player(&mut world, 1, 7001, 0, 0, 0);
    drain(&mut rx);
    let oid = live_boss(&mut world).unwrap();

    assert_eq!(
        spawn_info(&mut world, &mut rx, &[BOSS_ID, 12345, BOSS_ID]),
        [(12345, 0), (BOSS_ID, 1)],
        "each id once, in HashMap order"
    );
    world
        .objects
        .get_component_mut::<model::npc::AggroList>(&oid)
        .unwrap()
        .0
        .insert(7001, Default::default());
    assert_eq!(spawn_info(&mut world, &mut rx, &[BOSS_ID]), [(BOSS_ID, 2)]);
    world
        .objects
        .get_component_mut::<model::npc::AggroList>(&oid)
        .unwrap()
        .0
        .clear();
    crate::game_loop::npc::npc_do_die(&mut world, oid, 0);
    assert_eq!(spawn_info(&mut world, &mut rx, &[BOSS_ID]), [(BOSS_ID, 0)]);

    // A grand boss whose NPC is gone.
    world.grand_boss_npcs.insert(BAIUM, 0x2100_0FFF);
    let mut baium = crate::model::grand_boss::GrandBoss {
        boss_id: BAIUM,
        loc_x: 0,
        loc_y: 0,
        loc_z: 0,
        heading: 0,
        respawn_time: 0,
        current_hp: 0.0,
        current_mp: 0.0,
        status: 0,
    };
    world.grand_bosses.insert(BAIUM, baium.clone());
    assert_eq!(spawn_info(&mut world, &mut rx, &[BAIUM]), [(BAIUM, 1)]);
    baium.status = 3;
    world.grand_bosses.insert(BAIUM, baium);
    assert_eq!(spawn_info(&mut world, &mut rx, &[BAIUM]), [(BAIUM, 0)]);
}
