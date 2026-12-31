//! `CtrlEvent.EVT_ARRIVED` → `CreatureAI.onEvtArrived` → `onEvtThink()`.
//!
//! Java runs `MovementTaskManager` every 100 ms; the tick that lands a creature
//! on its destination fires `EVT_ARRIVED`, and `CreatureAI.onEvtArrived` ends
//! with `onEvtThink()`. For a chasing monster that means `thinkAttack()` →
//! `doAutoAttack(target)` on the very same 100 ms tick it closes the gap —
//! because `Creature.moveToLocation`'s offset branch already shortened the
//! chase destination to `range - 5`, so *arriving* is *being in attack range*.
//!
//! Without that hook the mob sits in range until the next 1 s `AttackableAI`
//! think, which is a visible 0–1000 ms hitch before a monster's first swing.

use super::*;

use data::model::components::combat::{AttackState, Casting};
use data::model::components::space::Movement;
use data::model::npc::NpcIntention;

const PLAYER: i32 = 3001;
const MOB: i32 = NPC_OID;
const MOB_ID: i32 = 45000;

/// A monster at its spawn, already locked on to the player, far enough away
/// that it has to walk in.
fn mob_chasing_player(world: &mut World) {
    add_test_npc(world, MOB, MOB_ID, "Monster", 20, 0, 0, 0);
    add_hate(world, MOB, PLAYER, 100.0, 100.0);
    ai_intention_test(world, MOB, NpcIntention::Attack);
}

/// That monster on its way in: one AI think has started the chase.
fn mob_on_its_way() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, PLAYER, 400, 0);
    mob_chasing_player(&mut world);
    drain(&mut rx);
    ai::npc_ai_tick(&mut world);
    assert!(
        world.objects.has_component::<Movement>(&MOB),
        "the mob is out of range and started closing"
    );
    (world, rx)
}

/// A swing is in flight: `AttackState` rides along on every NPC from spawn, so
/// presence proves nothing — `attack_end_tick` past *now* is the real signal
/// that `do_auto_attack` just ran.
fn is_swinging(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<AttackState>(&oid)
        .is_some_and(|st| st.attack_end_tick > world.tick)
}

/// Advance movement one 100 ms tick — and *only* movement. No `npc_ai_tick`,
/// so anything the mob does here came from the arrival hook, not the 1 s think.
fn movement_only_tick(world: &mut World) {
    each_tick(world, 1, visibility::movement_tick);
}

/// Walk the chase out on movement ticks alone. Returns the tick the mob
/// arrived on, and asserts it never swung early.
fn walk_until_arrival(world: &mut World) -> Option<u64> {
    for _ in 0..600 {
        movement_only_tick(world);
        if !world.objects.has_component::<Movement>(&MOB) {
            return Some(world.tick);
        }
        assert!(
            !is_swinging(world, MOB),
            "no swing before the mob is actually in range"
        );
    }
    None
}

/// The mob finishes its walk, and does not swing on arriving.
#[track_caller]
fn assert_arrives_without_thinking(world: &mut World, why: &str) {
    assert!(walk_until_arrival(world).is_some(), "still walks: {why}");
    assert!(!is_swinging(world, MOB), "no arrival think: {why}");
}

/// The regression: a mob that walks into attack range swings on the arrival
/// tick itself, not up to a second later.
#[test]
fn a_mob_attacks_on_the_tick_it_arrives_in_range() {
    let (mut world, mut rx) = mob_on_its_way();
    assert!(
        !is_swinging(&world, MOB),
        "it has not swung yet — it is still walking in"
    );
    drain(&mut rx);

    // The chase is several seconds long at monster speed, so a mob that waited
    // for the next 1 s AI think would be caught standing idle here.
    let arrival_tick = walk_until_arrival(&mut world).expect("the mob finished its chase");

    assert!(
        is_swinging(&world, MOB),
        "the mob swung the moment it arrived, without waiting for the 1 s AI think"
    );
    assert!(
        world.comp::<AttackState>(MOB).attack_end_tick > arrival_tick,
        "the swing was started on the arrival tick, not left over from earlier"
    );
    let packets = drain(&mut rx);
    assert!(
        packets
            .iter()
            .any(|p| is_for(p, server_packets::opcodes::ATTACK, MOB)),
        "the arrival swing is broadcast as Attack"
    );
}

/// `AbstractAI.notifyEvent`: "we don't process it if we're casting" — a mob
/// that arrives mid-cast lets the cast finish instead of thinking again.
#[test]
fn arrival_does_not_think_while_the_mob_is_casting() {
    let (mut world, _rx) = mob_on_its_way();
    world
        .objects
        .add_components(&MOB, Casting(cast_of(1, PLAYER)));
    assert_arrives_without_thinking(&mut world, "the cast owns the mob until it resolves");
}

/// `AttackableAI.onEvtThink` bails unless the region and its neighbors are
/// active. The arrival hook runs off the movement sweep, which is not
/// region-filtered, so it has to make that test itself.
#[test]
fn arrival_does_not_think_in_an_inactive_region() {
    let (mut world, _rx) = mob_on_its_way();
    // Everyone logs out mid-chase: nothing keeps the mob's region active.
    world.clients.clear();
    assert_arrives_without_thinking(&mut world, "movement is not region-gated, thinking is");
}
