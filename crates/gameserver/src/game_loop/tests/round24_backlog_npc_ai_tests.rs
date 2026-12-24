//! Round 24 backlog, NPC/AI slice
//! (`parity-audit-2026-12-24-round24-backlog-npc-ai.md`).

use super::*;
use crate::game_loop::npc;
use crate::model::components::combat::{AttackState, CoreAiDisabled};
use crate::model::components::space::Movement;
use crate::model::npc::{NpcAi, NpcIntention};
use crate::network::server_packets::opcodes;

const PLAYER: i32 = 8941;
const MOB: i32 = 9341;

fn struck_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = combat_test_world();
    let rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    add_test_npc(&mut world, MOB, 99_341, "Monster", 40, 30, 0, 0);
    *world.rng.borrow_mut() = rand::SeedableRng::seed_from_u64(7);
    (world, rx)
}

fn intention(world: &World, oid: i32) -> Option<NpcIntention> {
    world
        .objects
        .get_component::<NpcAi>(&oid)
        .map(|ai| ai.intention)
}

/// `AttackableAI.onActionAttacked` → `setIntention(ATTACK)` thinks at once:
/// the struck mob swings (or closes) inside the blow, not on the next 1 s
/// think, and `clientStartAutoAttack` puts it in combat stance.
#[test]
fn a_struck_mob_thinks_at_once_and_draws() {
    let (mut world, mut rx) = struck_world();
    drain(&mut rx);
    world.tick = 5;

    combat::npc_receive_damage(&mut world, MOB, PLAYER, 10.0, combat::DamageHit::default());

    assert_eq!(intention(&world, MOB), Some(NpcIntention::Attack));
    let swinging = world
        .objects
        .get_component::<AttackState>(&MOB)
        .is_some_and(|st| st.attack_end_tick > world.tick);
    assert!(
        swinging || world.objects.has_component::<Movement>(&MOB),
        "the think ran inside the blow"
    );
    assert!(combat::has_attack_stance(&world, MOB), "isInCombat()");
    let packets = drain(&mut rx);
    assert!(
        packets
            .iter()
            .any(|p| p.first() == Some(&opcodes::AUTO_ATTACK_START)),
        "AutoAttackStart on the first blow"
    );
    // `setRunning()` resends the NpcInfo with the ChangeMoveType.
    let run = packets
        .iter()
        .position(|p| p.first() == Some(&opcodes::CHANGE_MOVE_TYPE));
    let info = packets
        .iter()
        .position(|p| p.first() == Some(&opcodes::NPC_INFO));
    assert!(matches!((run, info), (Some(r), Some(i)) if r < i));
}

/// `if (!me.isCoreAIDisabled())`: a struck mob with its core AI off takes
/// the hate but no ATTACK intention.
#[test]
fn a_struck_mob_with_its_core_ai_off_does_not_attack() {
    let (mut world, _rx) = struck_world();
    world.objects.add_components(&MOB, CoreAiDisabled);

    combat::npc_receive_damage(&mut world, MOB, PLAYER, 10.0, combat::DamageHit::default());

    assert_ne!(intention(&world, MOB), Some(NpcIntention::Attack));
    assert!(
        world
            .objects
            .get_component::<crate::model::npc::AggroList>(&MOB)
            .is_some_and(|a| a.0.contains_key(&PLAYER))
    );
}

/// `thinkActive` still runs with the core AI off: a mob far from its spawn
/// with nothing to fight walks home (`returnHome`: MOVE_TO the spawn).
#[test]
fn a_mob_with_its_core_ai_off_still_walks_home() {
    let (mut world, _rx) = struck_world();
    world.objects.add_components(&MOB, CoreAiDisabled);
    if let Some(n) = world
        .objects
        .get_component_mut::<crate::model::npc::Npc>(&MOB)
    {
        n.spawn_loc = (3000, 0, 0);
    }
    world.tick = npc::ai::NPC_THINK_PERIOD;

    npc::ai::npc_ai_tick(&mut world);

    assert_eq!(intention(&world, MOB), Some(NpcIntention::MoveTo));
}

/// `Monster.isAggressive()` is false under PASSIVE, so the `[A]` mark drops.
#[test]
fn a_pacified_monster_loses_its_aggressive_mark() {
    let mut t = crate::data::npc_data::default_template(99_342);
    t.type_name = "Monster".into();
    t.level = 20;
    t.is_aggressive = true;
    let mut cfg = crate::config::NpcConfig::default();
    cfg.show_npc_aggression = true;
    assert_eq!(
        crate::network::server_packets::npc_title(&t, "", &cfg, None, false),
        "[A]"
    );
    assert_eq!(
        crate::network::server_packets::npc_title(&t, "", &cfg, None, true),
        ""
    );
}

/// `Doppelganger.getTeam()` reads the summoner's team when asked, not a copy
/// taken at the summon.
#[test]
fn a_clone_shows_its_summoners_current_team() {
    use super::doppelganger_tests::{OWNER, clone_attack, world};
    let (mut world, _owner, _stranger) = world();
    let clones = clone_attack(&mut world);
    let clone = clones[0];
    if let Some(p) = world.objects.get_component_mut::<Player>(&OWNER) {
        p.team = 2;
    }
    let view = crate::model::npc::NpcView::of(&world.objects, clone).unwrap();
    assert_eq!(view.team, 2);
}

/// `Defender.addDamageHate` takes nothing from another `Defender`.
#[test]
fn a_defender_takes_no_hate_from_a_defender() {
    let (mut world, ..) = combat_test_world();
    add_test_npc(&mut world, 9343, 99_343, "Defender", 60, 0, 0, 0);
    add_test_npc(&mut world, 9344, 99_344, "Defender", 60, 50, 0, 0);
    assert!(crate::game_loop::siege::defender_refuses_hate(
        &world, 9343, 9344, 100.0, 50.0
    ));
    add_test_npc(&mut world, 9345, 99_345, "Monster", 60, 80, 0, 0);
    assert!(!crate::game_loop::siege::defender_refuses_hate(
        &world, 9343, 9345, 100.0, 50.0
    ));
}

/// `Npc.onDecay` → `stopQuestTimers`: a quest timer bound to an NPC that
/// has gone does not fire, and its name is free again.
#[test]
fn a_quest_timer_dies_with_its_npc() {
    use crate::model::components::social::QuestTimerSeqs;
    let (mut world, _rx) = struck_world();
    world
        .objects
        .add_components(&PLAYER, QuestTimerSeqs::default());
    if let Some(t) = world.objects.get_component_mut::<QuestTimerSeqs>(&PLAYER) {
        t.0.insert(("Q00192_SevenSignsSeriesOfDoubt", "back".into()), (77, MOB));
    }
    npc::despawn_npc_by_oid(&mut world, MOB);

    crate::game_loop::quests::dispatch::handle_quest_timer(
        &mut world,
        "Q00192_SevenSignsSeriesOfDoubt",
        "back",
        PLAYER,
        MOB,
        77,
    );

    assert!(
        world
            .objects
            .get_component::<QuestTimerSeqs>(&PLAYER)
            .is_some_and(|t| t.0.is_empty())
    );
}
