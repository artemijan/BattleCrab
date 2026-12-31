use super::*;

use data::model::components::combat::{AttackState, Casting};
use data::model::components::space::Movement;
use data::model::npc::NpcIntention;

const PLAYER: i32 = 3001;
const MOB: i32 = NPC_OID;
const MOB_ID: i32 = 45000;

fn mob_chasing_player(world: &mut World) {
    add_test_npc(world, MOB, MOB_ID, "Monster", 20, 0, 0, 0);
    add_hate(world, MOB, PLAYER, 100.0, 100.0);
    ai_intention_test(world, MOB, NpcIntention::Attack);
}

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

/// Every NPC has an `AttackState` from spawn, so only an `attack_end_tick` past
/// now shows that it swung.
fn is_swinging(world: &World, oid: i32) -> bool {
    world.comp_is::<AttackState>(oid, |st| st.attack_end_tick > world.tick)
}

fn movement_only_tick(world: &mut World) {
    each_tick(world, 1, visibility::movement_tick);
}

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

#[track_caller]
fn assert_arrives_without_thinking(world: &mut World, why: &str) {
    assert!(walk_until_arrival(world).is_some(), "still walks: {why}");
    assert!(!is_swinging(world, MOB), "no arrival think: {why}");
}

#[test]
fn a_mob_attacks_on_the_tick_it_arrives_in_range() {
    let (mut world, mut rx) = mob_on_its_way();
    assert!(
        !is_swinging(&world, MOB),
        "it has not swung yet — it is still walking in"
    );
    drain(&mut rx);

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

#[test]
fn arrival_does_not_think_while_the_mob_is_casting() {
    let (mut world, _rx) = mob_on_its_way();
    world
        .objects
        .add_components(&MOB, Casting(cast_of(1, PLAYER)));
    assert_arrives_without_thinking(&mut world, "the cast owns the mob until it resolves");
}

#[test]
fn arrival_does_not_think_in_an_inactive_region() {
    let (mut world, _rx) = mob_on_its_way();
    world.clients.clear();
    assert_arrives_without_thinking(&mut world, "movement is not region-gated, thinking is");
}
