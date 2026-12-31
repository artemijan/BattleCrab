use super::*;
use commons::number::ToNumber;
use data::model::components::combat::AttackState;

/// A mob that may not return to its spawn point does not random-walk either.
#[test]
fn an_idle_monster_wanders_near_its_spawn_unless_held() {
    for (label, random_walk, return_home, wanders) in [
        ("a wanderer", true, true, true),
        ("random walk off", false, true, false),
        ("may not return home", true, false, false),
    ] {
        let (mut world, _db_rx, _link_rx) = combat_test_world();
        edit_npc(&mut world, 40001, |t| t.random_walk = random_walk);
        // A player keeps the spawn region active, so `npc_ai_tick` visits the
        // mob.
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

        // Rolls: the walk-rate hit, then deltas that land at offset (200, -1),
        // inside the drift of 300.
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

/// A moving or stunned NPC plays no animation: its timer is set again, but not
/// the 6 s throttle.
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
    let v = world.vitals_mut(3001);
    v.max_hp = 5000;
    v.cur_hp = 5000.0;
    drain(&mut a_rx);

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
        crate::game_loop::helpers::is_npc(world, oid).then(|| script_value(world, oid))
    };
    add_spawn_point(&mut world, 40001, (30, 0), 1);

    let oid = npc::spawn::spawn_one(&mut world, 0, 0, 0).expect("spawned");
    assert_eq!(stamp(&world, oid), Some(7), "a spawn line");

    npc::death::on_decay(&mut world, oid);
    assert_eq!(stamp(&world, oid), None, "decayed");
    advance_ticks(&mut world, 10);
    assert_eq!(stamp(&world, oid), Some(7), "its respawn");

    let placed = npc::spawn::spawn_npc_at(&mut world, 40001, 60, 0, 0, 0).expect("spawned");
    assert_eq!(stamp(&world, placed), Some(7), "a script's or GM's spawn");
}

fn mob_on_player(world: &mut World, oid: i32, x: i32, y: i32) {
    add_test_npc(world, oid, 40001, "Monster", 5, x, y, 0);
    add_hate(world, oid, 3001, 100.0, 0.0);
    ai_intention_test(world, oid, NpcIntention::Attack);
}

fn is_swinging(world: &World, oid: i32) -> bool {
    world.comp_is::<AttackState>(oid, |st| st.attack_end_tick > world.tick)
}

#[test]
fn a_moving_mob_engages_at_twice_its_reach() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let _a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 9;
    mob_on_player(&mut world, npc_oid, 0, 0);
    let reach = {
        let me = combat::combatant(&world, npc_oid).unwrap();
        let them = combat::combatant(&world, 3001).unwrap();
        f64::from(me.atk_range) + me.collision_radius + them.collision_radius
    };
    world.position_mut(npc_oid).x = (reach * 1.5).to_i32();

    world.force_roll(99);
    ai::npc_ai_tick(&mut world);
    assert!(
        world.objects.has_component::<Movement>(&npc_oid),
        "a standing mob chases"
    );
    assert!(!is_swinging(&world, npc_oid), "and does not swing yet");

    world.force_roll(99);
    ai::npc_ai_tick(&mut world);
    assert!(
        is_swinging(&world, npc_oid),
        "a moving mob swings at 1.5 reach"
    );
}

#[test]
fn an_unseen_target_is_walked_to_only_from_within_6000() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    install_wall_region(&mut world);
    world.cfg.general.grids_always_on = true;
    let _a_rx = ingame_caster(&mut world, 1, 3001, 4000, 4000);
    let npc_oid = NPC_OID + 9;
    mob_on_player(&mut world, npc_oid, 100, 100);

    world.position_mut(3001).z = 2500;
    ai::npc_ai_tick(&mut world);
    assert!(!is_moving(&world, npc_oid), "too far to go after");

    world.position_mut(3001).z = 0;
    ai::npc_ai_tick(&mut world);
    assert!(is_moving(&world, npc_oid), "close enough to walk round to");
}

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

    // x1 = 60 + 140 = 200 and y1 = 0, folded to (1000 - 200 + 30, 30).
    world.force_rolls([140, 0]);
    ai::npc_ai_tick(&mut world);
    let mv = world.comp::<Movement>(minion);
    assert!(
        (mv.0.dest_x - 830).abs() <= 16 && (mv.0.dest_y - 30).abs() <= 16,
        "Java's point beside the leader, got ({}, {})",
        mv.0.dest_x,
        mv.0.dest_y
    );

    world.objects.remove_component::<Movement>(&minion);
    world.vitals_mut(leader).dead = true;
    world.comp_mut::<model::npc::Npc>(minion).spawn_loc = (0, 0, 0);
    ai::npc_ai_tick(&mut world);
    assert!(!world.objects.has_component::<Movement>(&minion));
}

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

#[test]
fn a_backing_archer_holds_a_move_to_intention() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    edit_npc(&mut world, 40001, |t| {
        t.ai_type = data::npc_data::AiType::Archer;
    });
    let _a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 9;
    mob_on_player(&mut world, npc_oid, 30, 0);

    // Rolls: no crowd shuffle, then the 15-in-100 archer roll hits.
    world.force_rolls([99, 0]);
    ai::npc_ai_tick(&mut world);

    assert_eq!(world.comp::<NpcAi>(npc_oid).intention, NpcIntention::MoveTo);
    assert!(world.objects.has_component::<Movement>(&npc_oid));
}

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
