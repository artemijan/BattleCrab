//! `Distrust` — Curse Discord (1163) turns a monster on a random neighbour.
//!
//! Salvation's `handlers/skill/effects/Distrust.java` and `ai/DistrustAI.java`.
//! `onStart` picks a living monster within 1100 (no chest, raid or raid
//! minion) and swaps in an AI whose `thinkAttack` swings at that monster and
//! nothing else; `onExit` restores the plain AI and sends the mob ACTIVE.

use super::*;
use crate::game_loop::skills::effects::handle_buff_expire;
use crate::model::components::combat::DistrustTarget;
use crate::model::components::stats::Vitals;
use crate::model::npc::{AggroList, NpcAi, NpcIntention};
use crate::model::skill::Skill;
use crate::model::skill::effects::SkillEffect;
use crate::model::skill::target::TargetType;

const CASTER: i32 = 3001;
const CID: u32 = 1;
const MOB: i32 = 90100;
const CHEST: i32 = 90101;
const RAID: i32 = 90102;
const SKILL: i32 = 9700;
const A: i32 = NPC_OID;
const B: i32 = NPC_OID + 1;

fn distrust_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = cast_test_world();
    world.data.skill_data.insert_for_test(Skill {
        id: SKILL,
        level: 1,
        name: "Distrust".into(),
        target_type: TargetType::Enemy,
        magic_type: 1,
        abnormal_time: 600,
        abnormal_level: 1,
        abnormal_type: "DISTRUST".into(),
        can_be_dispelled: true,
        is_debuff: true,
        effects: vec![SkillEffect::Distrust],
        ..Default::default()
    });
    (world, db, l)
}

fn land(world: &mut World, target: i32) {
    let skill = skill_by_id(world, SKILL, 1).expect("registered");
    effects::apply_skill_effects(world, CASTER, target, &skill);
}

fn forced(world: &World, oid: i32) -> Option<i32> {
    world
        .objects
        .get_component::<DistrustTarget>(&oid)
        .map(|&DistrustTarget(t)| t)
}

fn intention(world: &World, oid: i32) -> NpcIntention {
    world
        .objects
        .get_component::<NpcAi>(&oid)
        .unwrap()
        .intention
}

/// Aggro `npc` onto the caster, the way the debuff's landing would.
fn hate_caster(world: &mut World, npc: i32) {
    world
        .objects
        .get_component_mut::<NpcAi>(&npc)
        .unwrap()
        .intention = NpcIntention::Attack;
    world
        .objects
        .get_component_mut::<AggroList>(&npc)
        .unwrap()
        .0
        .entry(CASTER)
        .or_default()
        .hate = 500.0;
}

fn advance(world: &mut World, n: u64) {
    for _ in 0..n {
        world.tick += 1;
        apply_due_tasks(world);
        if world.tick.is_multiple_of(ai::NPC_THINK_PERIOD) {
            ai::npc_ai_tick(world);
        }
        visibility::movement_tick(world);
    }
}

/// The distrusted mob swings at its neighbour, not at the caster it hates.
#[test]
fn a_distrusted_mob_attacks_its_neighbour_instead_of_the_caster() {
    let (mut world, _db, _l) = distrust_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, A, MOB, "Monster", 40, 100, 0, 0);
    add_test_npc(&mut world, B, MOB, "Monster", 40, 300, 0, 0);

    land(&mut world, A);
    assert_eq!(
        forced(&world, A),
        Some(B),
        "the only other monster in range"
    );

    hate_caster(&mut world, A);
    let caster_hp = world
        .objects
        .get_component::<Vitals>(&CASTER)
        .unwrap()
        .cur_hp;
    // Every roll of the fight is pinned low, so each swing lands: the walk
    // leaves room for a handful of swings, and left to chance they all miss
    // about once in a hundred runs.
    world.force_rolls(std::iter::repeat_n(0, 10_000));
    advance(&mut world, 100);
    assert!(world.forced_rolls_len() > 0, "the whole fight was pinned");
    world.clear_forced_rolls();

    assert!(
        world
            .objects
            .get_component::<AggroList>(&B)
            .is_some_and(|a| a.0.contains_key(&A)),
        "the neighbour was hit by the distrusted mob"
    );
    assert_eq!(
        world
            .objects
            .get_component::<Vitals>(&CASTER)
            .unwrap()
            .cur_hp,
        caster_hp,
        "and the caster was left alone"
    );
}

/// Chests, raids and monsters beyond 1100 are never picked; with nothing
/// left, no forced target is set.
#[test]
fn chests_raids_and_far_monsters_are_never_picked() {
    let (mut world, _db, _l) = distrust_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, A, MOB, "Monster", 40, 100, 0, 0);
    add_test_npc(&mut world, B, CHEST, "Chest", 40, 200, 0, 0);
    add_test_npc(&mut world, B + 1, RAID, "RaidBoss", 40, 250, 0, 0);
    add_test_npc(&mut world, B + 2, MOB, "Monster", 40, 1300, 0, 0);

    land(&mut world, A);
    assert_eq!(forced(&world, A), None);
}

/// A raid boss as the effected creature answers the caster `INVALID_TARGET`.
#[test]
fn a_raid_target_is_invalid() {
    let (mut world, _db, _l) = distrust_world();
    let mut rx = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, A, RAID, "RaidBoss", 40, 100, 0, 0);
    add_test_npc(&mut world, B, MOB, "Monster", 40, 300, 0, 0);
    drain(&mut rx);

    land(&mut world, A);
    assert_eq!(forced(&world, A), None);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::INVALID_TARGET
    ));
}

/// `DistrustAI.thinkAttack`: once the forced target is dead the mob goes
/// ACTIVE, and while the debuff lasts it attacks nobody else.
#[test]
fn a_dead_forced_target_sends_the_mob_active() {
    let (mut world, _db, _l) = distrust_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, A, MOB, "Monster", 40, 100, 0, 0);
    add_test_npc(&mut world, B, MOB, "Monster", 40, 300, 0, 0);
    land(&mut world, A);
    world.objects.get_component_mut::<Vitals>(&B).unwrap().dead = true;

    hate_caster(&mut world, A);
    advance(&mut world, ai::NPC_THINK_PERIOD);
    assert_eq!(intention(&world, A), NpcIntention::Active);
    assert_eq!(forced(&world, A), Some(B), "the debuff still holds");
}

/// `Distrust.onExit`: the forced target goes and the mob returns to ACTIVE.
#[test]
fn expiry_clears_the_forced_target() {
    let (mut world, _db, _l) = distrust_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, A, MOB, "Monster", 40, 100, 0, 0);
    add_test_npc(&mut world, B, MOB, "Monster", 40, 300, 0, 0);
    land(&mut world, A);
    hate_caster(&mut world, A);

    handle_buff_expire(&mut world, A, SKILL);
    assert_eq!(forced(&world, A), None);
    assert_eq!(intention(&world, A), NpcIntention::Active);
}

/// Curse Discord is the one carrier: a 20-second `DISTRUST` debuff.
#[test]
fn curse_discord_carries_distrust() {
    let skills = dist::skills();
    let s = skills.get(1163, 1).unwrap();
    assert!(matches!(s.effects.as_slice(), [SkillEffect::Distrust]));
    assert_eq!(s.abnormal_time, 20);
}
