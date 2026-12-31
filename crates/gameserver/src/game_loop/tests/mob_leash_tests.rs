//! The fixtures' default leash is 1500 (raids 3000), not the shipped 2000 /
//! 4000.

use super::*;
use data::model::npc::{Npc, NpcAi, NpcIntention};

const PLAYER: i32 = 3001;
const MOB: i32 = NPC_OID;
const MOB_ID: i32 = 45000;

fn place_dragged_mob(
    world: &mut World,
    type_name: &str,
    at: (i32, i32),
    home: (i32, i32, i32),
    chase_range: i32,
) -> i32 {
    add_test_npc(world, MOB, MOB_ID, type_name, 20, at.0, at.1, 0);
    {
        let npc = world.comp_mut::<Npc>(MOB);
        npc.spawn_loc = home;
        npc.chase_range = chase_range;
    }
    hurt(world, MOB);
    engage(world, MOB);
    MOB
}

fn drag_and_think(world: &mut World, type_name: &str, x: i32) -> UnboundedReceiver<bytes::Bytes> {
    let mut rx = ingame_caster(world, 1, PLAYER, x, 0);
    place_dragged_mob(world, type_name, (x, 0), (0, 0, 0), 0);
    drain(&mut rx);
    ai::npc_ai_tick(world);
    rx
}

fn hurt(world: &mut World, oid: i32) {
    let v = world.vitals_mut(oid);
    v.cur_hp = 10.0;
    v.cur_mp = 5.0;
}

fn engage(world: &mut World, oid: i32) {
    add_hate(world, oid, PLAYER, 100.0, 100.0);
    let tick = world.tick;
    let ai = world.comp_mut::<NpcAi>(oid);
    ai.intention = NpcIntention::Attack;
    ai.global_aggro = 0;
    ai.attack_timeout_tick = tick + 10_000;
}

fn walking_home(world: &World, oid: i32, home: (i32, i32)) -> bool {
    world.comp::<NpcAi>(oid).intention == NpcIntention::MoveTo
        && world
            .objects
            .get_component::<Movement>(&oid)
            .is_some_and(|m| (m.0.dest_x, m.0.dest_y) == home)
}

#[test]
fn a_mob_dragged_past_the_leash_walks_home_at_full_hp() {
    let (mut world, ..) = combat_test_world();
    let _rx = drag_and_think(&mut world, "Monster", 2000);

    assert_eq!(at(&world, MOB), (2000, 0, 0), "no teleport");
    assert!(walking_home(&world, MOB, (0, 0)), "MOVE_TO the spawn");
    let v = world.vitals(MOB);
    assert_eq!(v.cur_hp, f64::from(v.max_hp), "healed to full HP");
    assert_eq!(v.cur_mp, f64::from(v.max_mp), "healed to full MP");
    assert_eq!(hate_count(&world, MOB), 0, "forgot every attacker");
}

#[test]
fn the_leash_spares_the_near_the_exempt_and_the_disabled() {
    const WALKER: crate::game_loop::walkers::WalkState = crate::game_loop::walkers::WalkState {
        route_idx: 0,
        node: 0,
        forward: true,
        travelling: false,
        resume_at: 0,
        fought: false,
    };
    for (label, kind, out, chase_range, enabled, walker) in [
        ("inside the 1500", "Monster", 1000, 0, true, false),
        ("chaseRange 5000", "Monster", 4000, 5000, true, false),
        ("the drift floor", "Monster", 250, 100, true, false),
        ("grand boss", "GrandBoss", 8000, 0, true, false),
        ("route walker", "Monster", 2000, 0, true, true),
        ("switched off", "Monster", 2000, 0, false, false),
    ] {
        let (mut world, _db_rx, _link_rx) = combat_test_world();
        world.cfg.npc.aggro_distance_check_enabled = enabled;
        let _rx = ingame_caster(&mut world, 1, PLAYER, out, 0);
        place_dragged_mob(&mut world, kind, (out, 0), (0, 0, 0), chase_range);
        if walker {
            world.objects.add_components(&MOB, WALKER);
        }

        ai::npc_ai_tick(&mut world);

        assert!(!walking_home(&world, MOB, (0, 0)), "{label}: sent home");
        assert_ne!(at(&world, MOB), (0, 0, 0), "{label}: moved home");
        assert_eq!(hate_count(&world, MOB), 1, "{label}: hates the player");
        assert_eq!(world.vitals(MOB).cur_hp, 10.0, "{label}: not healed");
    }
}

#[test]
fn a_raid_leashes_only_when_the_raid_flag_is_set() {
    let (mut world, ..) = combat_test_world();
    let _rx = drag_and_think(&mut world, "RaidBoss", 5000);
    assert!(
        !walking_home(&world, MOB, (0, 0)),
        "raids exempt by default"
    );
    assert_eq!(hate_count(&world, MOB), 1, "keeps its hate");

    world.cfg.npc.aggro_distance_check_raids = true;
    ai::npc_ai_tick(&mut world);
    assert!(
        walking_home(&world, MOB, (0, 0)),
        "raid leashed once enabled"
    );
}

#[test]
fn restore_life_off_sends_the_mob_home_hurt() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    world.cfg.npc.aggro_distance_check_restore_life = false;
    let _rx = drag_and_think(&mut world, "Monster", 2000);

    assert!(walking_home(&world, MOB, (0, 0)), "still goes home");
    assert_eq!(world.vitals(MOB).cur_hp, 10.0, "but keeps its wounds");
}

#[test]
fn a_leashed_mob_stays_selected_while_it_walks_home() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, PLAYER, 2000, 0);
    place_dragged_mob(&mut world, "Monster", (2000, 0), (0, 0, 0), 0);

    handle_action(&mut world, 1, &action_body(MOB, 0));
    drain(&mut rx);

    ai::npc_ai_tick(&mut world);

    assert!(walking_home(&world, MOB, (0, 0)));
    assert_eq!(
        world.comp::<TargetRef>(PLAYER).0,
        Some(MOB),
        "the puller keeps the mob selected"
    );
    let packets = drain(&mut rx);
    assert!(
        !packets
            .iter()
            .any(|p| is_for(p, server_packets::opcodes::DELETE_OBJECT, MOB)),
        "no DeleteObject"
    );
    assert!(
        packets
            .iter()
            .any(|p| is_for(p, server_packets::opcodes::MOVE_TO_LOCATION, MOB)),
        "the walk home is announced"
    );
}

#[test]
fn the_escort_returns_home_with_its_leader() {
    use data::npc_data::MinionHolder;
    const MINION_ID: i32 = 45001;

    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, PLAYER, 2000, 0);

    let mut m = data::npc_data::default_template(MINION_ID);
    m.type_name = "Monster".into();
    m.base_hp_max = 200.0;
    world.data.npc_data.insert_for_test(m);
    let mut leader = data::npc_data::default_template(MOB_ID);
    leader.type_name = "Monster".into();
    leader.level = 20;
    leader.base_hp_max = 1000.0;
    leader.minions = vec![MinionHolder {
        npc_id: MINION_ID,
        count: 2,
        group: "Privates".into(),
    }];
    world.data.npc_data.insert_for_test(leader);
    // `add_test_npc` puts the leader on the allocator's next id, so move the
    // allocator past it.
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

    assert!(walking_home(&world, MOB, (0, 0)), "leader walks home");
    for oid in escort {
        assert!(
            walking_home(&world, oid, (0, 0)),
            "minion walks to the leader's spawn point"
        );
        let v = world.vitals(oid);
        assert_eq!(v.cur_hp, f64::from(v.max_hp), "minion healed to full");
        assert_eq!(hate_count(&world, oid), 0, "minion forgot its attacker");
    }
}

#[test]
fn an_attack_timeout_teleport_home_forgets_the_attacker() {
    const PREY: i32 = MOB + 50;
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    // The mob hunts an NPC with no player in view: with one in view, the ACTIVE
    // switch drops `isInCombat()` before the timeout reads it.
    let _rx = ingame_caster(&mut world, 1, PLAYER, 1200, 0);
    world.cfg.general.grid_neighbor_turn_on_secs = 0;
    world.cfg.general.grid_neighbor_turn_off_secs = 90;
    add_test_npc(&mut world, PREY, MOB_ID, "Monster", 20, 1100, 0, 0);
    place_dragged_mob(&mut world, "Monster", (1000, 0), (0, 0, 0), 0);
    if let Some(aggro) = world
        .objects
        .get_component_mut::<data::model::npc::AggroList>(&MOB)
    {
        aggro.0.clear();
    }
    add_hate(&mut world, MOB, PREY, 100.0, 100.0);
    ai::refresh_active_regions(&mut world);
    crate::game_loop::combat::death::restart::teleport_player(&mut world, PLAYER, 60_000, 0, 0);
    world.tick += 100;
    let tick = world.tick;
    world.comp_mut::<NpcAi>(MOB).attack_timeout_tick = tick - 1;
    world.objects.add_components(
        &MOB,
        data::model::components::combat::AttackState {
            stance_until_tick: tick + 100,
            auto_attacking: true,
            ..Default::default()
        },
    );

    ai::npc_ai_tick(&mut world);

    assert_eq!(
        at(&world, MOB),
        (0, 0, 5),
        "teleported onto its spawn (teleToLocation's z + 5)"
    );
    assert_eq!(hate_count(&world, MOB), 0, "forgot the attacker");
    assert_eq!(world.comp::<NpcAi>(MOB).intention, NpcIntention::Active);
}
