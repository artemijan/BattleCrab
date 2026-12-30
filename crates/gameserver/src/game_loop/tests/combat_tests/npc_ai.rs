//! Idle NPC behaviour: the random walk and social animations, aggro on a
//! passing player, and the spawn hook.

use super::*;

/// An idle monster with random walk enabled wanders: with no target and
/// inside its drift radius, the 1-in-30 roll fires and it moves to a random
/// spot near its spawn, broadcasting `MoveToLocation`
/// (`AttackableAI.thinkActive`'s random-walk branch). Not one whose template
/// has the walk off, nor one that may not return home: `if
/// (!npc.canReturnToSpawnPoint()) return;` comes before the random walk too,
/// not only before the walk home.
#[test]
fn an_idle_monster_wanders_near_its_spawn_unless_held() {
    for (label, random_walk, return_home, wanders) in [
        ("a wanderer", true, true, true),
        ("random walk off", false, true, false),
        ("may not return home", true, false, false),
    ] {
        let (mut world, _db_rx, _link_rx) = combat_test_world();
        // 40001 is passive: it won't aggro the nearby player.
        edit_npc(&mut world, 40001, |t| t.random_walk = random_walk);
        // A player keeps the spawn region active so `npc_ai_tick` visits the mob.
        let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
        let npc_oid = NPC_OID + 9;
        spawn_monster(&mut world, npc_oid, 0, 0, 5000);
        if !return_home {
            world.objects.add_components(
                &npc_oid,
                crate::game_loop::npc::spawn_scripts::SpawnActivity {
                    random_walk: true,
                    random_animation: false,
                    return_home,
                },
            );
        }
        drain(&mut a_rx);

        // Force the walk-rate hit (0) and a delta landing well within drift (300):
        // deltaX = 500, deltaY = 500 + 83 = 583 → √(583²−500²) ≈ 299 → (200, −1).
        world.force_rolls([0, 500, 83]);
        ai::npc_ai_tick(&mut world);

        let to = world
            .objects
            .get_component::<Movement>(&npc_oid)
            .map(|m| (m.0.dest_x, m.0.dest_y));
        assert_eq!(to.is_some(), wanders, "{label}: {to:?}");
        assert_eq!(
            drain(&mut a_rx).iter().any(|p| is_for(
                p,
                server_packets::opcodes::MOVE_TO_LOCATION,
                npc_oid
            )),
            wanders,
            "{label}: the wander is broadcast as MoveToLocation"
        );
        if let Some((x, y)) = to {
            assert!(
                f64::from(x).hypot(f64::from(y)) <= f64::from(world.cfg.npc.max_drift_range),
                "{label}: within drift range"
            );
            assert_ne!((x, y), (0, 0), "{label}: off the spawn spot");
        }
    }
}

/// An idle NPC in an active region plays a random social animation once its
/// pending timer elapses, broadcasting `SocialAction` with id 2 or 3
/// (`RandomAnimationTaskManager` → `onRandomAnimation`). A moving one
/// (`!isMoving()`) or a stunned one (`hasBlockActions()`) does not: its timer
/// is set again, the 6 s throttle is not.
#[test]
fn only_an_idle_npc_plays_a_random_social_animation() {
    for (label, walking, stunned) in [
        ("idle", false, false),
        ("walking", true, false),
        ("stunned", false, true),
    ] {
        let plays = !walking && !stunned;
        let (mut world, _db_rx, _link_rx) = combat_test_world();
        let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
        let npc_oid = NPC_OID + 9;
        spawn_monster(&mut world, npc_oid, 0, 0, 5000);
        // Pretend the animation timer already elapsed (skip the 5–60 s wait).
        world.tick = 100;
        world.comp_mut::<NpcAi>(npc_oid).next_animation_tick = Some(50);
        if walking {
            world.objects.add_components(
                &npc_oid,
                Movement(model::movement::MoveData {
                    start_x: 0,
                    start_y: 0,
                    start_z: 0,
                    dest_x: 500,
                    dest_y: 0,
                    dest_z: 0,
                    start_tick: 100,
                    total_ticks: 100,
                    speed: 0.0,
                    geo_path: None,
                    progress: None,
                    last_broadcast_tick: None,
                }),
            );
        }
        if stunned {
            world.objects.add_components(
                &npc_oid,
                Buffs(vec![model::skill::active_buff::ActiveBuff {
                    effect_flags: data::model::skill::effect_flag::BLOCK_ACTIONS,
                    ..test_buff()
                }]),
            );
        }
        drain(&mut a_rx);

        ai::npc_ai_tick(&mut world);

        let played: Vec<i32> = drain(&mut a_rx)
            .iter()
            .filter(|p| is_for(p, server_packets::opcodes::SOCIAL_ACTION, npc_oid))
            .map(|p| i32::from_le_bytes(p[5..9].try_into().unwrap()))
            .collect();
        assert_eq!(played.len(), usize::from(plays), "{label}: {played:?}");
        assert!(played.iter().all(|id| (2..=3).contains(id)), "{played:?}");
        let ai = world.comp::<NpcAi>(npc_oid);
        assert_eq!(ai.last_social_tick, if plays { 100 } else { 0 }, "{label}");
        assert!(
            ai.next_animation_tick.unwrap() > 100,
            "{label}: next animation rescheduled into the future"
        );
    }
}

/// An aggressive monster acquires a player who just stands inside its aggro
/// range: after the spawn-calm `_globalAggro` ticks up to 0, the scan seeds
/// hate and the AI attacks unprovoked.
#[test]
fn aggressive_monster_aggros_idle_player() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    edit_npc(&mut world, 40001, |t| {
        t.is_aggressive = true;
        t.aggro_range = 300;
    });
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 9;
    spawn_monster(&mut world, npc_oid, 150, 0, 5000);
    // Give the idle victim a deep HP pool: an NPC now re-swings at its true
    // weapon rate (not once per 1 s AI think), so a 100 HP player would be dead
    // — and its target-cleared AI back to ACTIVE — before the 140-tick window
    // ends. The deep pool keeps the fight going so we can observe the lock-on.
    let v = world.vitals_mut(3001);
    v.max_hp = 5000;
    v.cur_hp = 5000.0;
    drain(&mut a_rx);

    // 10 think seconds of calm (globalAggro −10 → 0), then the scan seeds hate
    // and the AI locks on, chases in, and swings (the first swings within the
    // 140-tick window forced to plain hits; later swings roll from the rng).
    world.force_rolls([0, 99, 10, 0, 99, 10]);
    advance_world(&mut world, 140);
    assert_eq!(world.comp::<NpcAi>(npc_oid).intention, NpcIntention::Attack);
    let packets = drain(&mut a_rx);
    assert!(
        packets
            .iter()
            .any(|p| is_for(p, server_packets::opcodes::ATTACK, npc_oid)),
        "unprovoked attack on the idle player"
    );
    assert!(pvit(&world, 3001).cur_hp < 5000.0, "the swing landed");
}

/// The `on_spawn` hook fires for registered NPCs on every (re)spawn — a
/// synthetic script stamps the NPC's script value at spawn.
#[test]
fn on_spawn_hook_fires_for_registered_npcs() {
    struct SpawnStamp;
    impl crate::game_loop::quests::QuestScript for SpawnStamp {
        fn id(&self) -> i32 {
            -1
        }
        fn name(&self) -> &'static str {
            "SpawnStamp"
        }
        fn html_dir(&self) -> &'static str {
            ""
        }
        fn start_npcs(&self) -> &[i32] {
            &[]
        }
        fn talk_npcs(&self) -> &[i32] {
            &[]
        }
        fn spawn_npcs(&self) -> &[i32] {
            &[40001]
        }
        fn on_talk(&self, _ctx: &mut crate::game_loop::quests::QuestCtx) -> Option<String> {
            None
        }
        fn on_spawn(&self, ctx: &mut crate::game_loop::quests::QuestCtx) {
            ctx.set_npc_script_value(7);
        }
    }
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    world.quests = Arc::new(crate::game_loop::quests::QuestRegistry::new(vec![
        Arc::new(SpawnStamp),
    ]));
    let stamp = |world: &World, oid: i32| {
        world
            .objects
            .get_component::<model::npc::Npc>(&oid)
            .map(|n| n.script_value)
    };
    let mut line = spawn_line(40001);
    line.loc = Some(data::spawn_data::FixedLoc {
        x: 30,
        y: 0,
        z: 0,
        heading: 0,
    });
    line.respawn_secs = 1;
    world.data.spawn_data.spawns.push(spawn_line_template(line));

    let oid = npc::spawn::spawn_one(&mut world, 0, 0, 0).expect("spawned");
    assert_eq!(stamp(&world, oid), Some(7), "a spawn line");

    // The respawn is a fresh NPC under the same id.
    npc::death::on_decay(&mut world, oid);
    assert_eq!(stamp(&world, oid), None, "decayed");
    advance_ticks(&mut world, 10);
    assert_eq!(stamp(&world, oid), Some(7), "its respawn");

    let placed = npc::spawn::spawn_npc_at(&mut world, 40001, 60, 0, 0, 0).expect("spawned");
    assert_eq!(stamp(&world, placed), Some(7), "a script's or GM's spawn");
}

/// A passive 40001 at (x, y) set on attacking player 3001.
fn mob_on_player(world: &mut World, oid: i32, x: i32, y: i32) {
    add_test_npc(world, oid, 40001, "Monster", 5, x, y, 0);
    add_hate(world, oid, 3001, 100.0, 0.0);
    ai_intention_test(world, oid, NpcIntention::Attack);
}

fn is_swinging(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<data::model::components::combat::AttackState>(&oid)
        .is_some_and(|st| st.attack_end_tick > world.tick)
}

/// `thinkAttack`: `if (npc.isMoving()) range *= 2;` — a mob still on the move
/// engages at twice its reach, so a chaser swings as it closes.
#[test]
fn a_moving_mob_engages_at_twice_its_reach() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let _a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 9;
    mob_on_player(&mut world, npc_oid, 0, 0);
    let reach = {
        let me = combat::combatant(&world, npc_oid).unwrap();
        let them = combat::combatant(&world, 3001).unwrap();
        me.atk_range as f64 + me.collision_radius + them.collision_radius
    };
    world.position_mut(npc_oid).x = (reach * 1.5) as i32;

    // Standing, 1.5 reach is out of range: it closes in.
    world.force_roll(99); // no crowd shuffle
    ai::npc_ai_tick(&mut world);
    assert!(
        world.objects.has_component::<Movement>(&npc_oid),
        "a standing mob chases"
    );
    assert!(!is_swinging(&world, npc_oid), "and does not swing yet");

    // On the move, the same distance is inside twice its reach.
    world.force_roll(99);
    ai::npc_ai_tick(&mut world);
    assert!(
        is_swinging(&world, npc_oid),
        "a moving mob swings at 1.5 reach"
    );
}

/// `thinkAttack`: a mob that cannot see its target walks towards it only when
/// it is closer than 6000 (3D).
#[test]
fn an_unseen_target_is_walked_to_only_from_within_6000() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    install_wall_region(&mut world);
    world.cfg.general.grids_always_on = true;
    let _a_rx = ingame_caster(&mut world, 1, 3001, 4000, 4000);
    let npc_oid = NPC_OID + 9;
    mob_on_player(&mut world, npc_oid, 100, 100);
    let heading_for_it = |world: &World| {
        world.objects.has_component::<Movement>(&npc_oid)
            || world
                .objects
                .has_component::<data::model::components::space::PathWait>(&npc_oid)
    };

    // Behind the wall at x 160..176 and 6055 away in 3D.
    world.position_mut(3001).z = 2500;
    ai::npc_ai_tick(&mut world);
    assert!(!heading_for_it(&world), "too far to go after");

    // At ground level the same spot is 5515 away.
    world.position_mut(3001).z = 0;
    ai::npc_ai_tick(&mut world);
    assert!(heading_for_it(&world), "close enough to walk round to");
}

/// `thinkActive`'s "chance to forget attackers": at full HP and MP an idle mob
/// that was struck drops its list on a 1-in-500 roll.
#[test]
fn an_idle_mob_at_full_health_may_forget_its_attackers() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let _a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 9;
    add_test_npc(&mut world, npc_oid, 40001, "Monster", 5, 100, 0, 0);
    {
        let v = world.vitals_mut(npc_oid);
        v.cur_hp = f64::from(v.max_hp);
        v.cur_mp = f64::from(v.max_mp);
    }
    // Struck once, hate since gone: no target, but on the attack-by list.
    add_hate(&mut world, npc_oid, 3001, 0.0, 25.0);
    let listed = |world: &World| {
        world
            .objects
            .get_component::<AggroList>(&npc_oid)
            .is_some_and(|a| !a.0.is_empty())
    };

    world.force_roll(1);
    ai::npc_ai_tick(&mut world);
    assert!(listed(&world), "a missed roll keeps the list");

    world.force_roll(0);
    ai::npc_ai_tick(&mut world);
    assert!(!listed(&world), "the 1-in-500 roll forgets everyone");
}

/// "Minions following leader": a minion past 200 of its leader heads for
/// Java's point near it, and with its leader dead it stands rather than
/// walking to a spawn it does not have.
#[test]
fn a_minion_follows_its_leader_and_never_walks_home() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let _a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let (leader, minion) = (NPC_OID + 9, NPC_OID + 10);
    add_test_npc(&mut world, leader, 40001, "Monster", 5, 1000, 0, 0);
    add_test_npc(&mut world, minion, 40001, "Monster", 5, 1500, 0, 0);
    world
        .objects
        .add_components(&minion, crate::game_loop::npc::minions::MinionOf(leader));

    // x1 = 60 + 140 = 200, y1 = √(200² − 200²) = 0, folded to
    // (1000 − 200 + 30, 0 − 0 + 30).
    world.force_rolls([140, 0]);
    ai::npc_ai_tick(&mut world);
    let mv = world.comp::<Movement>(minion);
    assert!(
        (mv.0.dest_x - 830).abs() <= 16 && (mv.0.dest_y - 30).abs() <= 16,
        "Java's point beside the leader, got ({}, {})",
        mv.0.dest_x,
        mv.0.dest_y
    );

    // Leader dead, minion far from where it was placed: it stays put.
    world.objects.remove_component::<Movement>(&minion);
    world.vitals_mut(leader).dead = true;
    world.comp_mut::<model::npc::Npc>(minion).spawn_loc = (0, 0, 0);
    ai::npc_ai_tick(&mut world);
    assert!(!world.objects.has_component::<Movement>(&minion));
}

/// The AggroDistanceCheck leash needs `npc.getSpawn()`, which a minion lacks.
#[test]
fn a_minion_is_not_leashed_to_a_spawn_of_its_own() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    world.cfg.npc.aggro_distance_check_enabled = true;
    world.cfg.npc.aggro_distance_check_range = 1000;
    let _a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let (leader, minion) = (NPC_OID + 9, NPC_OID + 10);
    add_test_npc(&mut world, leader, 40001, "Monster", 5, 200, 0, 0);
    mob_on_player(&mut world, minion, 100, 0);
    world
        .objects
        .add_components(&minion, crate::game_loop::npc::minions::MinionOf(leader));
    world.comp_mut::<model::npc::Npc>(minion).spawn_loc = (3000, 0, 0);

    world.force_roll(99);
    ai::npc_ai_tick(&mut world);

    assert!(
        world.position(minion).x < 1000,
        "not snapped to a spawn point"
    );
    assert!(
        hate_on(&world, minion, 3001) > 0.0,
        "and still in the fight"
    );
}

/// `thinkAttack`'s archer kite is `setIntention(MOVE_TO, …)`: the think has
/// no MOVE_TO case, so the retreat is not undone by the next think's chase.
#[test]
fn a_backing_archer_holds_a_move_to_intention() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    edit_npc(&mut world, 40001, |t| {
        t.ai_type = data::npc_data::AiType::Archer;
    });
    let _a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 9;
    mob_on_player(&mut world, npc_oid, 30, 0);

    // No crowd shuffle; the 15-in-100 archer roll hits.
    world.force_rolls([99, 0]);
    ai::npc_ai_tick(&mut world);

    assert_eq!(world.comp::<NpcAi>(npc_oid).intention, NpcIntention::MoveTo);
    assert!(world.objects.has_component::<Movement>(&npc_oid));
}

/// The aggro scan takes every playable in range: an aggressive monster aggros
/// a servitor whose owner is out of range, and may chase it
/// (`Summon.isAutoAttackable` is its owner's answer).
#[test]
fn an_aggressive_monster_aggros_a_summon_in_range() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    edit_npc(&mut world, 40001, |t| {
        t.is_aggressive = true;
        t.aggro_range = 300;
    });
    let _a_rx = ingame_caster(&mut world, 1, 3001, 2000, 0);
    let summon = 9_100;
    add_test_npc(&mut world, summon, 12077, "Servitor", 5, 0, 0, 0);
    world.set_summon_owner(summon, servitor_of(3001));
    let npc_oid = NPC_OID + 9;
    add_test_npc(&mut world, npc_oid, 40001, "Monster", 5, 150, 0, 0);
    world.comp_mut::<NpcAi>(npc_oid).global_aggro = 0;

    ai::npc_ai_tick(&mut world);

    assert_eq!(hate_on(&world, npc_oid, summon), 1.0, "first sight, 1 hate");
    assert_eq!(
        hate_on(&world, npc_oid, 3001),
        0.0,
        "the owner is out of range"
    );
    assert_eq!(world.comp::<NpcAi>(npc_oid).intention, NpcIntention::Attack);
    assert!(is_auto_attackable(&world, npc_oid, summon));
}
