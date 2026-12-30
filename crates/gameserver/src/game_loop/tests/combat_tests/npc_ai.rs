//! Idle NPC behaviour: the random walk and social animations, aggro on a
//! passing player, and the spawn hook.

use super::*;

/// An idle monster with random walk enabled wanders: with no target and
/// inside its drift radius, the 1-in-30 roll fires and it moves to a random
/// spot near its spawn, broadcasting `MoveToLocation`
/// (`AttackableAI.thinkActive`'s random-walk branch).
#[test]
fn idle_monster_random_walks_near_spawn() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    {
        // 40001 is passive (won't aggro the nearby player) but wanders.
        let mut t = world.data.npc_data.get(40001).unwrap().clone();
        t.random_walk = true;
        world.data.npc_data.insert_for_test(t);
    }
    // A player keeps the spawn region active so `npc_ai_tick` visits the mob.
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 9;
    let (npc, extra) = model::npc::Npc::for_test(npc_oid, 40001, 0, 0, 0, 5000, 30);
    world.npc_regions.insert(extra.1.0, npc_oid);
    world.objects.spawn(npc_oid, (npc, extra));
    let cs = data::model::npc_stats::npc_combat_stats(
        world.data.npc_data.get(40001).unwrap(),
        &world.data.stat_bonus,
    );
    world.objects.add_components(&npc_oid, cs);
    drain(&mut a_rx);

    // Force the walk-rate hit (0) and a delta landing well within drift (300):
    // deltaX = 500, deltaY = 500 + 83 = 583 → √(583²−500²) ≈ 299 → (200, −1).
    world.force_rolls([0, 500, 83]);
    ai::npc_ai_tick(&mut world);

    let mv = world
        .objects
        .get_component::<Movement>(&npc_oid)
        .expect("idle mob started a random walk");
    let from_spawn = ((mv.0.dest_x as f64).powi(2) + (mv.0.dest_y as f64).powi(2)).sqrt();
    assert!(
        from_spawn <= world.cfg.npc.max_drift_range as f64,
        "wander destination stays within drift range"
    );
    assert!(
        (mv.0.dest_x, mv.0.dest_y) != (0, 0),
        "actually moved off the spawn spot"
    );
    let packets = drain(&mut a_rx);
    assert!(
        packets
            .iter()
            .any(|p| is_for(p, server_packets::opcodes::MOVE_TO_LOCATION, npc_oid)),
        "the wander is broadcast as MoveToLocation"
    );
}

/// An idle NPC in an active region plays a random social animation once its
/// pending timer elapses, broadcasting `SocialAction` with id 2 or 3
/// (`RandomAnimationTaskManager` → `onRandomAnimation`).
#[test]
fn idle_npc_plays_random_social_animation() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 9;
    let (npc, extra) = model::npc::Npc::for_test(npc_oid, 40001, 0, 0, 0, 5000, 30);
    world.npc_regions.insert(extra.1.0, npc_oid);
    world.objects.spawn(npc_oid, (npc, extra));
    let cs = data::model::npc_stats::npc_combat_stats(
        world.data.npc_data.get(40001).unwrap(),
        &world.data.stat_bonus,
    );
    world.objects.add_components(&npc_oid, cs);
    // Pretend the animation timer already elapsed (skip the 5–60 s wait).
    world.tick = 100;
    world
        .objects
        .get_component_mut::<NpcAi>(&npc_oid)
        .unwrap()
        .next_animation_tick = Some(50);
    drain(&mut a_rx);

    ai::npc_ai_tick(&mut world);

    let packets = drain(&mut a_rx);
    let social = packets
        .iter()
        .find(|p| is_for(p, server_packets::opcodes::SOCIAL_ACTION, npc_oid))
        .expect("idle NPC broadcast a SocialAction");
    let action_id = i32::from_le_bytes(social[5..9].try_into().unwrap());
    assert!(
        (2..=3).contains(&action_id),
        "random idle animation is 2 or 3, got {action_id}"
    );
    // The 6 s throttle is now armed and the next attempt was rescheduled out.
    let ai = world.objects.get_component::<NpcAi>(&npc_oid).unwrap();
    assert_eq!(ai.last_social_tick, 100);
    assert!(
        ai.next_animation_tick.unwrap() > 100,
        "next animation rescheduled into the future"
    );
}

/// A moving NPC does not play idle animations even when its timer is due
/// (Java gates on `!isMoving()`).
#[test]
fn moving_npc_skips_random_animation() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 9;
    let (npc, extra) = model::npc::Npc::for_test(npc_oid, 40001, 0, 0, 0, 5000, 30);
    world.npc_regions.insert(extra.1.0, npc_oid);
    world.objects.spawn(npc_oid, (npc, extra));
    let cs = data::model::npc_stats::npc_combat_stats(
        world.data.npc_data.get(40001).unwrap(),
        &world.data.stat_bonus,
    );
    world.objects.add_components(&npc_oid, cs);
    world.tick = 100;
    world
        .objects
        .get_component_mut::<NpcAi>(&npc_oid)
        .unwrap()
        .next_animation_tick = Some(50);
    // Currently walking somewhere (`isMoving()`), so no idle animation.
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
    drain(&mut a_rx);

    ai::npc_ai_tick(&mut world);

    let packets = drain(&mut a_rx);
    assert!(
        !packets
            .iter()
            .any(|p| p[0] == server_packets::opcodes::SOCIAL_ACTION),
        "a walking NPC plays no idle animation"
    );
    // Still rescheduled, but the throttle stayed unarmed (nothing broadcast).
    let ai = world.objects.get_component::<NpcAi>(&npc_oid).unwrap();
    assert_eq!(ai.last_social_tick, 0);
    assert!(ai.next_animation_tick.unwrap() > 100);
}

/// An aggressive monster acquires a player who just stands inside its aggro
/// range: after the spawn-calm `_globalAggro` ticks up to 0, the scan seeds
/// hate and the AI attacks unprovoked.
#[test]
fn aggressive_monster_aggros_idle_player() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    {
        // Make 40001 aggressive for this test.
        let mut t = world.data.npc_data.get(40001).unwrap().clone();
        t.is_aggressive = true;
        t.aggro_range = 300;
        world.data.npc_data.insert_for_test(t);
    }
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 9;
    let (npc, extra) = model::npc::Npc::for_test(npc_oid, 40001, 150, 0, 0, 5000, 30);
    world.npc_regions.insert(extra.1.0, npc_oid);
    world.objects.spawn(npc_oid, (npc, extra));
    let cs = data::model::npc_stats::npc_combat_stats(
        world.data.npc_data.get(40001).unwrap(),
        &world.data.stat_bonus,
    );
    world.objects.add_components(&npc_oid, cs);
    // Give the idle victim a deep HP pool: an NPC now re-swings at its true
    // weapon rate (not once per 1 s AI think), so a 100 HP player would be dead
    // — and its target-cleared AI back to ACTIVE — before the 140-tick window
    // ends. The deep pool keeps the fight going so we can observe the lock-on.
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&3001) {
        v.max_hp = 5000;
        v.cur_hp = 5000.0;
    }
    drain(&mut a_rx);

    // 10 think seconds of calm (globalAggro −10 → 0), then the scan seeds hate
    // and the AI locks on, chases in, and swings (the first swings within the
    // 140-tick window forced to plain hits; later swings roll from the rng).
    world.force_rolls([0, 99, 10, 0, 99, 10]);
    advance_world(&mut world, 140);
    assert_eq!(
        world
            .objects
            .get_component::<NpcAi>(&npc_oid)
            .unwrap()
            .intention,
        NpcIntention::Attack
    );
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
    let mut line = crate::game_loop::tests::npc_tests::spawn_line(40001);
    line.loc = Some(data::spawn_data::FixedLoc {
        x: 30,
        y: 0,
        z: 0,
        heading: 0,
    });
    line.respawn_secs = 1;
    world
        .data
        .spawn_data
        .spawns
        .push(crate::game_loop::tests::npc_tests::spawn_line_template(
            line,
        ));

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

// ---------------------------------------------------------------------------
// Round 7 (monster AI).

/// A passive 40001 at (x, y) set on attacking player 3001.
fn mob_on_player(world: &mut World, oid: i32, x: i32, y: i32) {
    add_test_npc(world, oid, 40001, "Monster", 5, x, y, 0);
    add_hate(world, oid, 3001, 100.0, 0.0);
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&oid) {
        ai.intention = NpcIntention::Attack;
        ai.global_aggro = 0;
        ai.attack_timeout_tick = u64::MAX;
    }
}

fn swinging(world: &World, oid: i32) -> bool {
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
    world
        .objects
        .get_component_mut::<Position>(&npc_oid)
        .unwrap()
        .x = (reach * 1.5) as i32;

    // Standing, 1.5 reach is out of range: it closes in.
    world.force_roll(99); // no crowd shuffle
    ai::npc_ai_tick(&mut world);
    assert!(
        world.objects.has_component::<Movement>(&npc_oid),
        "a standing mob chases"
    );
    assert!(!swinging(&world, npc_oid), "and does not swing yet");

    // On the move, the same distance is inside twice its reach.
    world.force_roll(99);
    ai::npc_ai_tick(&mut world);
    assert!(
        swinging(&world, npc_oid),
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
    world
        .objects
        .get_component_mut::<Position>(&3001)
        .unwrap()
        .z = 2500;
    ai::npc_ai_tick(&mut world);
    assert!(!heading_for_it(&world), "too far to go after");

    // At ground level the same spot is 5515 away.
    world
        .objects
        .get_component_mut::<Position>(&3001)
        .unwrap()
        .z = 0;
    ai::npc_ai_tick(&mut world);
    assert!(heading_for_it(&world), "close enough to walk round to");
}

/// `RandomAnimationTaskManager` skips an NPC under `hasBlockActions()`.
#[test]
fn a_stunned_npc_plays_no_idle_animation() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 9;
    add_test_npc(&mut world, npc_oid, 40001, "Monster", 5, 0, 0, 0);
    world.tick = 100;
    world
        .objects
        .get_component_mut::<NpcAi>(&npc_oid)
        .unwrap()
        .next_animation_tick = Some(50);
    world.objects.add_components(
        &npc_oid,
        Buffs(vec![model::skill::active_buff::ActiveBuff {
            effect_flags: data::model::skill::effect_flag::BLOCK_ACTIONS,
            ..test_buff()
        }]),
    );
    drain(&mut a_rx);

    ai::npc_ai_tick(&mut world);

    assert!(
        !drain(&mut a_rx).iter().any(|p| is_for(
            p,
            server_packets::opcodes::SOCIAL_ACTION,
            npc_oid
        )),
        "a stunned NPC does not idle"
    );
    let ai = world.objects.get_component::<NpcAi>(&npc_oid).unwrap();
    assert!(ai.next_animation_tick.unwrap() > 100, "still rescheduled");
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
        let v = world.objects.get_component_mut::<Vitals>(&npc_oid).unwrap();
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

/// `if (!npc.canReturnToSpawnPoint()) return;` comes before the random walk
/// too, not only before the walk home.
#[test]
fn a_mob_that_may_not_return_home_does_not_wander_either() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    {
        let mut t = world.data.npc_data.get(40001).unwrap().clone();
        t.random_walk = true;
        world.data.npc_data.insert_for_test(t);
    }
    let _a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 9;
    add_test_npc(&mut world, npc_oid, 40001, "Monster", 5, 100, 0, 0);
    world.objects.add_components(
        &npc_oid,
        crate::game_loop::npc::spawn_scripts::SpawnActivity {
            random_walk: true,
            random_animation: false,
            return_home: false,
        },
    );

    world.force_rolls([0, 500, 83]);
    ai::npc_ai_tick(&mut world);

    assert!(!world.objects.has_component::<Movement>(&npc_oid));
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
    let mv = world
        .objects
        .get_component::<Movement>(&minion)
        .expect("the minion heads back to its leader");
    assert!(
        (mv.0.dest_x - 830).abs() <= 16 && (mv.0.dest_y - 30).abs() <= 16,
        "Java's point beside the leader, got ({}, {})",
        mv.0.dest_x,
        mv.0.dest_y
    );

    // Leader dead, minion far from where it was placed: it stays put.
    world.objects.remove_component::<Movement>(&minion);
    world
        .objects
        .get_component_mut::<Vitals>(&leader)
        .unwrap()
        .dead = true;
    world
        .objects
        .get_component_mut::<model::npc::Npc>(&minion)
        .unwrap()
        .spawn_loc = (0, 0, 0);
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
    world
        .objects
        .get_component_mut::<model::npc::Npc>(&minion)
        .unwrap()
        .spawn_loc = (3000, 0, 0);

    world.force_roll(99);
    ai::npc_ai_tick(&mut world);

    assert!(
        world.objects.get_component::<Position>(&minion).unwrap().x < 1000,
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
    {
        let mut t = world.data.npc_data.get(40001).unwrap().clone();
        t.ai_type = data::npc_data::AiType::Archer;
        world.data.npc_data.insert_for_test(t);
    }
    let _a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 9;
    mob_on_player(&mut world, npc_oid, 30, 0);

    // No crowd shuffle; the 15-in-100 archer roll hits.
    world.force_rolls([99, 0]);
    ai::npc_ai_tick(&mut world);

    assert_eq!(
        world
            .objects
            .get_component::<NpcAi>(&npc_oid)
            .unwrap()
            .intention,
        NpcIntention::MoveTo
    );
    assert!(world.objects.has_component::<Movement>(&npc_oid));
}

/// The aggro scan takes every playable in range: an aggressive monster aggros
/// a servitor whose owner is out of range, and may chase it
/// (`Summon.isAutoAttackable` is its owner's answer).
#[test]
fn an_aggressive_monster_aggros_a_summon_in_range() {
    use data::model::components::summons::ServitorOf;
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    {
        let mut t = world.data.npc_data.get(40001).unwrap().clone();
        t.is_aggressive = true;
        t.aggro_range = 300;
        world.data.npc_data.insert_for_test(t);
    }
    let _a_rx = ingame_caster(&mut world, 1, 3001, 2000, 0);
    let summon = 9_100;
    add_test_npc(&mut world, summon, 12077, "Servitor", 5, 0, 0, 0);
    world.set_summon_owner(
        summon,
        ServitorOf {
            owner_object_id: 3001,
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
    );
    let npc_oid = NPC_OID + 9;
    add_test_npc(&mut world, npc_oid, 40001, "Monster", 5, 150, 0, 0);
    world
        .objects
        .get_component_mut::<NpcAi>(&npc_oid)
        .unwrap()
        .global_aggro = 0;

    ai::npc_ai_tick(&mut world);

    assert_eq!(hate_on(&world, npc_oid, summon), 1.0, "first sight, 1 hate");
    assert_eq!(
        hate_on(&world, npc_oid, 3001),
        0.0,
        "the owner is out of range"
    );
    assert_eq!(
        world
            .objects
            .get_component::<NpcAi>(&npc_oid)
            .unwrap()
            .intention,
        NpcIntention::Attack
    );
    assert!(is_auto_attackable(&world, npc_oid, summon));
}
