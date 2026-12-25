//! Round 20 parity: the Balthus Knights' start — the knights in Antharas'
//! nest, Tariah's Steel Mind and the gem dragons' yoke in the cage.

use super::balthus_knights_tests::{inside, knight};
use super::crystal_caverns_tests::pass;
use super::talking_island_tests::{PLAYER, npc_here};
use super::tauti_tests::alive;
use super::*;
use crate::game_loop::npc::{death::npc_do_die, npc_id_of};
use crate::game_loop::quests::QuestCtx;
use data::model::components::combat::Casting;
use data::model::components::social::Quests;

const Q10553: &str = "Q10553_WhatMattersMoreThanAbility";
const Q10555: &str = "Q10555_ChargeAtAntharas";
const NEST: &str = "AntharasNest";
const KNIGHT: i32 = 34372;
const TARIAH: i32 = 34377;
const STEEL_MIND: i32 = 32156;

/// Into Antharas' nest, before Stig is spoken to.
fn in_the_nest(class: i32, race: i32) -> (World, i32) {
    let (mut world, _rx) = knight(class, race, Q10555);
    let stig = npc_here(&mut world, 34361);
    menu(&mut world, PLAYER, stig, 10555, 3);
    let id = inside(&mut world, 271);
    (world, id)
}

/// `event` on `npc`'s clock in Antharas' nest, now.
fn clock(world: &mut World, npc: i32, event: &str) {
    let script = world.quests.by_name(NEST).unwrap();
    let mut ctx = QuestCtx::outside_event(world, 1, 0, script.clone());
    ctx.npc = npc;
    script.on_timer_event(&mut ctx, event);
}

/// Whether the knight's clock runs on.
fn on_the_clock(world: &mut World, knight: i32) -> bool {
    let script = world.quests.by_name(NEST).unwrap();
    QuestCtx::outside_event(world, 1, 0, script).has_timer("KNIGHT", knight, 0)
}

fn prey(world: &World, knight: i32) -> i32 {
    world
        .objects
        .get_component::<data::model::npc::Npc>(&knight)
        .and_then(|n| n.vars.get("prey").copied())
        .unwrap_or(0)
}

/// J, fixed: the knights' order to fight went through `asAttackable()`, which
/// folk are not. Each goes for a young dragon by them, and keeps at it.
#[test]
fn the_knights_hold_back_the_young_dragons() {
    let (mut world, id) = in_the_nest(139, 0);
    let knights = alive(&world, id, KNIGHT);
    assert_eq!(knights.len(), 14);
    for &k in &knights {
        clock(&mut world, k, "KNIGHT");
        let young = prey(&world, k);
        assert!(
            matches!(npc_id_of(&world, young), Some(24090 | 24091)),
            "a young dragon by knight {k}"
        );
        assert!(on_the_clock(&mut world, k), "and again");
    }
    // Its young dead, the knight stands.
    let k = knights[0];
    let young = prey(&world, k);
    npc_do_die(&mut world, young, PLAYER);
    {
        let script = world.quests.by_name(NEST).unwrap();
        let mut ctx = QuestCtx::outside_event(&mut world, 1, 0, script);
        ctx.cancel_timer("KNIGHT", k, 0);
    }
    clock(&mut world, k, "KNIGHT");
    assert_eq!(prey(&world, k), young);
    assert!(!on_the_clock(&mut world, k));
}

/// Tariah's Steel Mind is for herself, cast where she stands.
#[test]
fn tariah_steels_herself_where_she_stands() {
    let (mut world, id) = in_the_nest(190, 6);
    {
        let script = world.quests.by_name(NEST).unwrap();
        let mut ctx = QuestCtx::outside_event(&mut world, 1, PLAYER, script);
        ctx.spawn_instance_group(id, "balthus_anta_2523_01m1");
        ctx.spawn_instance_group(id, "balthus_anta_2523_02m3");
    }
    let tariah = alive(&world, id, TARIAH)[0];
    // A spell (0 ≤ 333), and of the three the last.
    world.force_rolls([0, 2]);
    clock(&mut world, tariah, "FIGHT");
    let cast = world
        .objects
        .get_component::<Casting>(&tariah)
        .map(|c| c.0.clone());
    assert_eq!(
        cast.map(|c| (c.skill_id, c.target_object_id)),
        Some((STEEL_MIND, tariah))
    );
}

/// The yoke and the halving hold only on 10553's third step; a blow at a
/// yoked dragon still has the word to use a skill.
#[test]
fn the_yoke_holds_only_on_the_third_step() {
    let (mut world, mut rx) = knight(139, 0, Q10553);
    let mccoy = npc_here(&mut world, 34383);
    menu(&mut world, PLAYER, mccoy, 10553, 2);
    menu(&mut world, PLAYER, mccoy, 10553, 3);
    let id = inside(&mut world, 270);
    for oid in alive(&world, id, 24089) {
        npc_do_die(&mut world, oid, PLAYER);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10553), Some(3));
    pass(&mut world, 8);
    let dragon = alive(&world, id, 24097)[0];
    world
        .objects
        .get_component_mut::<Quests>(&PLAYER)
        .unwrap()
        .0
        .get_mut(Q10553)
        .unwrap()
        .vars
        .insert("cond".into(), "2".into());
    drain(&mut rx);
    let full = hp(&world, dragon);
    combat::npc_receive_damage(
        &mut world,
        dragon,
        PLAYER,
        300.0,
        combat::DamageHit::default(),
    );
    assert!(says(&drain(&mut rx), 1_803_461), "Use a skill");
    let after_blow = hp(&world, dragon);
    assert!(after_blow < full, "the blow lands");
    combat::npc_receive_damage(&mut world, dragon, PLAYER, 1.0, combat::DamageHit::SKILL);
    assert!(
        hp(&world, dragon) > full / 2.0 + 1.0,
        "no halving off the step"
    );
}
