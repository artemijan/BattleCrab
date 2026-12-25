//! Round 52 backlog, script reduceCurrentHp messages
//! (`parity-audit-2026-12-24-round52-backlog-ai.md`): a script's
//! `npc.reduceCurrentHp(amount, attacker, null)` runs the whole three-argument
//! `Creature.reduceCurrentHp` — the attacker's `sendDamageMessage`, the
//! `Summon`/`Doppelganger` received-damage line — and the `onAttack` it
//! queues carries its own null skill. Deterministic: no roll and no wall
//! clock is read.

use super::*;
use crate::game_loop::quests::QuestCtx;
use data::model::components::stats::Vitals;
use network::server_packets::sm_ids;

const ME: i32 = 5201;
const MOB: i32 = NPC_OID + 5_201;
const RATEL: i32 = 27527;

fn ctx(world: &mut World, player: i32) -> QuestCtx<'_> {
    QuestCtx::outside_event(
        world,
        1,
        player,
        Arc::new(crate::scripts::ai::others::combat_npcs::Gordon),
    )
}

fn hp(world: &World, oid: i32) -> f64 {
    world.objects.get_component::<Vitals>(&oid).unwrap().cur_hp
}

/// `attacker.sendDamageMessage(this, null, (int) amount, false, false)`: a
/// player credited with a script's blow hears "$c1 has inflicted $s3 damage
/// on $c2", as from any other hit.
#[test]
fn a_script_hit_tells_the_attacking_player_the_damage() {
    let (mut world, ..) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, ME, 0, 0);
    add_test_npc(&mut world, MOB, 20001, "Monster", 40, 100, 0, 0);
    let start = hp(&world, MOB);
    drain(&mut rx);
    ctx(&mut world, ME).npc_reduce_current_hp(MOB, 10.0, ME);
    assert_eq!(hp(&world, MOB), start - 10.0);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::C1_HAS_INFLICTED_S3_DAMAGE_ON_C2
    ));
}

/// `Doppelganger.reduceCurrentHp(damage, attacker, skill)`: a script's blow
/// on a clone tells its summoner what the clone took.
#[test]
fn a_script_hit_on_a_clone_tells_its_summoner() {
    let (mut world, mut owner, _stranger) = super::doppelganger_tests::world();
    let clones = super::doppelganger_tests::clone_attack(&mut world);
    let clone = clones[0];
    drain(&mut owner);
    ctx(&mut world, super::doppelganger_tests::OWNER).npc_reduce_current_hp(
        clone,
        1.0,
        super::doppelganger_tests::MOB,
    );
    assert!(has_sm(
        &drain(&mut owner),
        sm_ids::C1_HAS_RECEIVED_S3_DAMAGE_FROM_C2
    ));
}

/// The call's `onAttack` sees its own null skill, not the skill of the hit a
/// script is answering: `FaeronTrainingGrounds` halves a Ratel only on a skill
/// hit, so a script blow dealt while a skill hit is in flight leaves the
/// Ratel standing. The outer hit's skill is back afterwards.
#[test]
fn a_script_hit_queues_an_on_attack_without_a_skill() {
    let (mut world, _rx) = super::ertheia_newbie_tests::ertheia_world(5, 183);
    let player = super::ertheia_newbie_tests::PLAYER;
    let ratel = super::ertheia_newbie_tests::npc_here(&mut world, RATEL);
    let max = ctx(&mut world, player).npc_max_hp(ratel);
    world.quest_attack_skill = Some(1177);
    ctx(&mut world, player).npc_reduce_current_hp(ratel, max * 0.25, player);
    assert_eq!(world.quest_attack_skill, Some(1177));
    assert!(!game_loop::helpers::is_dead(&world, ratel));
    assert!((hp(&world, ratel) - max * 0.75).abs() < 1e-6);
}
