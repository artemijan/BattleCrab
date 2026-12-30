//! Round 25 backlog, NPC/AI slice.

use super::*;
use crate::game_loop::npc;
use data::model::components::space::{Movement, Position};
use data::model::components::stats::{NpcRegenTask, Speeds, Vitals};
use data::model::npc::{AggroList, NpcAi, NpcIntention};
use network::server_packets::opcodes;

const PLAYER: i32 = 8951;
const MOB: i32 = 9351;
const QUEST: &str = "Q00457_LostAndFound";

fn world_with_mob() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = combat_test_world();
    let rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    add_test_npc(&mut world, MOB, 99_351, "Monster", 40, 30, 0, 0);
    *world.rng.borrow_mut() = rand::SeedableRng::seed_from_u64(7);
    (world, rx)
}

fn ai(world: &World, oid: i32) -> NpcAi {
    *world.objects.get_component::<NpcAi>(&oid).unwrap()
}

/// `onActionAttacked`: already fighting, a blow whose most-hated is not the
/// AI's target re-issues `setIntention(ATTACK, attacker)`, which takes the
/// attacker as the target and thinks.
#[test]
fn a_blow_retargets_a_fighting_mob_whose_target_is_not_the_most_hated() {
    let (mut world, _rx) = world_with_mob();
    const GONE: i32 = 777_777;
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&MOB) {
        ai.intention = NpcIntention::Attack;
        ai.target = GONE;
    }
    world
        .objects
        .get_component_mut::<AggroList>(&MOB)
        .unwrap()
        .0
        .entry(PLAYER)
        .or_default()
        .hate = 500.0;

    combat::npc_receive_damage(&mut world, MOB, PLAYER, 5.0, combat::DamageHit::default());

    assert_eq!(ai(&world, MOB).target, PLAYER);
}

/// `Defender.addDamageHate` refuses another Defender's hate, but `addDamage`
/// still notifies ATTACKED: the struck Defender runs and enters stance with
/// no hate on the attacker.
#[test]
fn a_defender_struck_by_a_defender_still_reacts() {
    let (mut world, _rx) = world_with_mob();
    add_test_npc(&mut world, 9352, 99_352, "Defender", 60, 60, 0, 0);
    add_test_npc(&mut world, 9353, 99_353, "Defender", 60, 90, 0, 0);

    combat::npc_receive_damage(&mut world, 9352, 9353, 20.0, combat::DamageHit::default());

    assert!(
        combat::has_attack_stance(&world, 9352),
        "clientStartAutoAttack"
    );
    assert!(
        world
            .objects
            .get_component::<Speeds>(&9352)
            .is_some_and(|s| s.running),
        "setRunning"
    );
    assert!(
        !world
            .objects
            .get_component::<AggroList>(&9352)
            .is_some_and(|a| a.0.contains_key(&9353)),
        "no hate, no damage tally"
    );
}

/// A boss's and an area NPC's `isInCombat()` is the attack stance, not a
/// hate list.
#[test]
fn in_combat_reads_the_attack_stance_not_the_hate_list() {
    let (mut world, _rx) = world_with_mob();
    world
        .objects
        .get_component_mut::<AggroList>(&MOB)
        .unwrap()
        .0
        .entry(PLAYER)
        .or_default()
        .hate = 10.0;
    assert!(!npc::bosses::common::in_combat(&world, MOB));
    assert!(!npc::area::npc_in_combat(&world, MOB));

    combat::npc_client_start_auto_attack(&mut world, MOB);

    assert!(npc::bosses::common::in_combat(&world, MOB));
    assert!(npc::area::npc_in_combat(&world, MOB));
}

/// `teleToLocation`: z on the geodata (none here, so as given) plus 5, and a
/// heading of 0 keeps the current one.
#[test]
fn an_npc_teleport_lifts_z_and_keeps_a_zero_heading() {
    let (mut world, _rx) = world_with_mob();
    if let Some(p) = world.objects.get_component_mut::<Position>(&MOB) {
        p.heading = 1234;
    }

    npc::relocate_npc(&mut world, MOB, 200, 0, -100, 0);

    let p = *world.objects.get_component::<Position>(&MOB).unwrap();
    assert_eq!((p.x, p.y, p.z, p.heading), (200, 0, -95, 1234));
}

/// `broadcastMoveToLocation`'s throttle runs from the move's
/// `lastBroadcastTime`: a direct chase (announced by `MoveToPawn` alone)
/// resends on its first update, then every 10 ticks, and a mid-leg speed
/// rebase does not restart it.
#[test]
fn the_chase_resend_runs_from_the_last_announcement() {
    let (mut world, mut rx) = world_with_mob();
    let speed = world
        .objects
        .get_component::<Speeds>(&MOB)
        .unwrap()
        .move_speed();
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&MOB) {
        ai.intention = NpcIntention::Attack;
        ai.target = PLAYER;
        ai.pawn_offset = 40;
    }
    world.tick = 100;
    world.objects.add_components(
        &MOB,
        Movement(data::model::movement::MoveData {
            start_x: 30,
            start_y: 0,
            start_z: 0,
            dest_x: 3030,
            dest_y: 0,
            dest_z: 0,
            start_tick: 100,
            total_ticks: 1000,
            speed,
            geo_path: None,
            progress: None,
            last_broadcast_tick: None,
        }),
    );
    drain(&mut rx);
    let mut resends = Vec::new();
    for tick in 100..=121 {
        world.tick = tick;
        if tick == 105 {
            // A haste lands mid-leg: the broadcast stamp is kept.
            if let Some(s) = world.objects.get_component_mut::<Speeds>(&MOB) {
                s.run_spd *= 2.0;
                s.walk_spd *= 2.0;
            }
        }
        crate::game_loop::space::visibility::movement_tick(&mut world);
        if drain_count(&mut rx, opcodes::MOVE_TO_PAWN) > 0 {
            resends.push(tick);
        }
    }
    assert_eq!(resends, vec![101, 111, 121]);
}

/// Only `setIntention(FOLLOW)` keeps the FOLLOW intention the move broadcast
/// reads: such a follower is announced with `MoveToPawn`, one from a plain
/// `startFollow` with `MoveToLocation`.
#[test]
fn a_plain_follow_is_not_a_follow_intention() {
    const FOLLOWER: i32 = 9352;
    let announced = |start: fn(&mut World, i32, i32)| {
        let (mut world, mut rx) = world_with_mob();
        add_test_npc(&mut world, FOLLOWER, 99_351, "Monster", 40, 800, 0, 0);
        start(&mut world, FOLLOWER, PLAYER);
        assert!(world.objects.has_component::<Movement>(&FOLLOWER));
        drain(&mut rx);
        world.tick += 1;
        crate::game_loop::space::visibility::movement_tick(&mut world);
        drain(&mut rx)
            .iter()
            .filter(|p| matches!(p[0], opcodes::MOVE_TO_LOCATION | opcodes::MOVE_TO_PAWN))
            .map(|p| p[0])
            .collect::<Vec<u8>>()
    };
    assert_eq!(
        announced(npc::ai::follow::start_follow),
        [opcodes::MOVE_TO_LOCATION]
    );
    assert_eq!(
        announced(npc::ai::follow::start_follow_intention),
        [opcodes::MOVE_TO_PAWN]
    );
}

/// "No path found": an NPC goes straight to the requested point, off the
/// geodata.
#[test]
fn an_npc_with_no_path_moves_straight() {
    let (mut world, _rx) = world_with_mob();

    npc::ai::movement::npc_no_path_move(&mut world, MOB, (530, 40, 0));

    let Some(Movement(m)) = world.objects.get_component::<Movement>(&MOB) else {
        panic!("no move started");
    };
    assert_eq!((m.dest_x, m.dest_y, m.dest_z), (530, 40, 0));
    assert!(m.geo_path.is_none());
}

/// `dangerousFall`: a monster whose destination is more than 100 below or
/// above it within 500 asks for a path although the line is not cut, and the
/// request carries `isAttackable()` for the grid search.
#[test]
fn a_dangerous_fall_asks_for_a_path() {
    let (mut world, _rx) = world_with_mob();
    world.path_finding = 1;
    let (tx, paths) = std::sync::mpsc::channel();
    world.path = tx;

    npc::ai::move_npc_to(&mut world, MOB, 230, 0, -200);

    let sent = requests(&paths);
    assert_eq!(sent.len(), 1);
    assert!(sent[0].attackable && !sent[0].playable);
    assert_eq!(sent[0].to, (230, 0, -200));
}

/// The regen task starts on the first loss and fires one period later, then
/// every period — each NPC on its own phase.
#[test]
fn an_npc_regenerates_on_its_own_phase() {
    let (mut world, ..) = combat_test_world();
    let mut t = data::npc_data::default_template(99_354);
    t.type_name = "Monster".into();
    t.level = 20;
    t.base_hp_reg = 8.5;
    world.data.npc_data.insert_for_test(t);
    add_test_npc(&mut world, 9354, 99_354, "Monster", 20, 100, 0, 0);
    let hp = |world: &World| world.objects.get_component::<Vitals>(&9354).unwrap().cur_hp;
    world.tick = 7;
    world
        .objects
        .get_component_mut::<Vitals>(&9354)
        .unwrap()
        .cur_hp = 10.0;

    crate::game_loop::stats::regen::run_npc_regen_tick(&mut world);
    assert_eq!(
        world
            .objects
            .get_component::<NpcRegenTask>(&9354)
            .map(|t| t.next_tick),
        Some(37)
    );
    for tick in 8..37 {
        world.tick = tick;
        crate::game_loop::stats::regen::run_npc_regen_tick(&mut world);
    }
    assert_eq!(hp(&world), 10.0, "nothing before the first period");
    world.tick = 37;
    crate::game_loop::stats::regen::run_npc_regen_tick(&mut world);
    assert!(
        hp(&world) > 10.0,
        "the first beat, one period after the loss"
    );

    // Full again: the task stops.
    let max = world.objects.get_component::<Vitals>(&9354).unwrap().max_hp;
    world
        .objects
        .get_component_mut::<Vitals>(&9354)
        .unwrap()
        .cur_hp = f64::from(max);
    world.tick = 38;
    crate::game_loop::stats::regen::run_npc_regen_tick(&mut world);
    assert!(!world.objects.has_component::<NpcRegenTask>(&9354));
}

/// `getQuestTimer(name, npc, player)`: the same name on two NPCs is two
/// timers, and `cancelQuestTimer` takes only the one asked for.
#[test]
fn quest_timers_are_keyed_by_npc_and_player() {
    let (mut world, _rx) = world_with_mob();
    use crate::game_loop::quests::timers;
    timers::start_quest_timer(&mut world, QUEST, "CHECK", 1000, MOB, PLAYER, false);
    timers::start_quest_timer(&mut world, QUEST, "CHECK", 1000, 0, PLAYER, false);
    assert!(world.quest_timers.has(QUEST, "CHECK", MOB, PLAYER));
    assert!(world.quest_timers.has(QUEST, "CHECK", 0, PLAYER));

    timers::cancel_quest_timer(&mut world, QUEST, "CHECK", 0, PLAYER);
    assert!(world.quest_timers.has(QUEST, "CHECK", MOB, PLAYER));
    assert!(!world.quest_timers.has(QUEST, "CHECK", 0, PLAYER));

    // `cancelQuestTimers(name)`: all of them.
    timers::start_quest_timer(&mut world, QUEST, "CHECK", 1000, 0, 0, false);
    timers::cancel_quest_timers(&mut world, QUEST, "CHECK");
    assert_eq!(world.quest_timers.len(), 0);
}

/// A player-less timer is kept with no player; a repeating one stays and
/// re-arms when it fires; a player's timers stop at logout.
#[test]
fn player_less_and_repeating_quest_timers() {
    let (mut world, _rx) = world_with_mob();
    use crate::game_loop::quests::timers;
    timers::start_quest_timer(&mut world, QUEST, "despawn", 300_000, MOB, 0, false);
    assert!(world.quest_timers.has(QUEST, "despawn", MOB, 0));

    timers::start_quest_timer(&mut world, QUEST, "CHECK", 1000, MOB, PLAYER, true);
    let seq = world.next_request_seq() - 1;
    assert!(timers::take_due_quest_timer(
        &mut world,
        (QUEST, "CHECK", MOB, PLAYER),
        seq,
        Some(10)
    ));
    assert!(
        world.quest_timers.has(QUEST, "CHECK", MOB, PLAYER),
        "a repeating timer stays"
    );
    // A one-shot leaves the map when it fires.
    timers::start_quest_timer(&mut world, QUEST, "STOP", 2000, MOB, PLAYER, false);
    let seq = world.next_request_seq() - 1;
    assert!(timers::take_due_quest_timer(
        &mut world,
        (QUEST, "STOP", MOB, PLAYER),
        seq,
        None
    ));
    assert!(!world.quest_timers.has(QUEST, "STOP", MOB, PLAYER));

    timers::drop_player_timer_holders(&mut world, PLAYER);
    assert!(!world.quest_timers.has(QUEST, "CHECK", MOB, PLAYER));
    assert!(world.quest_timers.has(QUEST, "despawn", MOB, 0));
}
