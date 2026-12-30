//! `AbsorbDamage` and `CheatDeath`, from the Essence branch.
//!
//! Blessing Barrier (11621) soaks hits from a `DIFF` pool until it is spent;
//! Shillien Protection (19212) turns one death blow into full pools.

use super::*;
use crate::game_loop::combat::DamageHit;
use data::model::components::stats::{PlayerVitals, Vitals};
use data::model::skill::Skill;
use data::model::skill::effects::SkillEffect;

const PLAYER: i32 = 3001;
const MOB: i32 = NPC_OID;
const BARRIER: i32 = 11621;
const SHILLIEN_PROTECTION: i32 = 19212;

fn world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = cast_test_world();
    let rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    add_test_npc(&mut world, MOB, 20001, "Monster", 5, 50, 0, 0);
    (world, rx)
}

fn set_hp(world: &mut World, hp: f64) {
    let v = world.objects.get_component_mut::<Vitals>(&PLAYER).unwrap();
    (v.max_hp, v.cur_hp) = (5000, hp);
    let p = world
        .objects
        .get_component_mut::<PlayerVitals>(&PLAYER)
        .unwrap();
    p.cur_cp = 0.0;
}

fn hp(world: &World) -> f64 {
    world
        .objects
        .get_component::<Vitals>(&PLAYER)
        .unwrap()
        .cur_hp
}

fn max_hp(world: &World) -> f64 {
    f64::from(
        world
            .objects
            .get_component::<Vitals>(&PLAYER)
            .unwrap()
            .max_hp,
    )
}

fn buffed(world: &World, id: i32) -> bool {
    crate::game_loop::skills::abnormal::has_buff(world, PLAYER, id)
}

fn hit(world: &mut World, damage: f64, hit: DamageHit) {
    combat::apply_physical_damage(world, MOB, PLAYER, damage, hit);
}

/// A buff that carries just `effect`, as the client's two named above do.
fn listener_buff(world: &mut World, id: i32, effect: SkillEffect) -> Skill {
    let s = Skill {
        id,
        level: 1,
        is_continuous: true,
        abnormal_time: 3600,
        abnormal_level: 1,
        abnormal_type: format!("TYPE_{id}"),
        effects: vec![effect],
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(s.clone());
    s
}

/// Blessing Barrier with a pool of 50, so two hits spend it.
fn barrier(world: &mut World) -> Skill {
    let effect = SkillEffect::AbsorbDamage {
        damage: 50.0,
        per: false,
    };
    listener_buff(world, BARRIER, effect)
}

/// A `DIFF` shield soaks hits until its pool is spent; the hit that empties
/// it lands the rest and the buff ends.
#[test]
fn the_barrier_soaks_until_its_pool_runs_out() {
    let (mut world, _rx) = world();
    let s = barrier(&mut world);
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &s);
    set_hp(&mut world, 3000.0);

    hit(&mut world, 30.0, DamageHit::default());
    assert_eq!(hp(&world), 3000.0);
    assert!(buffed(&world, BARRIER));

    // The buff's exit recomputes the max pools ahead of the 10 that lands.
    hit(&mut world, 30.0, DamageHit::default());
    assert!(!buffed(&world, BARRIER));
    assert_eq!(hp(&world), max_hp(&world).min(3000.0) - 10.0);
}

/// "DOT effects are not taken into account": a tick goes straight through.
#[test]
fn a_dot_tick_passes_the_barrier() {
    let (mut world, _rx) = world();
    let s = barrier(&mut world);
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &s);
    set_hp(&mut world, 3000.0);
    hit(
        &mut world,
        40.0,
        DamageHit {
            dot: true,
            ..Default::default()
        },
    );
    assert_eq!(hp(&world), 2960.0);
    assert!(buffed(&world, BARRIER));
}

/// Shillien Protection: the death blow leaves the bearer at full HP and MP and
/// the buff goes; the next lethal blow kills.
#[test]
fn shillien_protection_cheats_one_death() {
    let (mut world, _rx) = world();
    let effect = SkillEffect::CheatDeath {
        hp: -1,
        mp: -1,
        cp: -1,
        hp_percent: 100,
        mp_percent: 100,
        cp_percent: 100,
        removed: true,
        trigger_skills: Vec::new(),
    };
    let s = listener_buff(&mut world, SHILLIEN_PROTECTION, effect);
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &s);
    assert!(buffed(&world, SHILLIEN_PROTECTION));
    set_hp(&mut world, 100.0);
    world
        .objects
        .get_component_mut::<Vitals>(&PLAYER)
        .unwrap()
        .cur_mp = 1.0;

    hit(&mut world, 500.0, DamageHit::default());
    assert!(!buffed(&world, SHILLIEN_PROTECTION));
    let v = world.objects.get_component::<Vitals>(&PLAYER).unwrap();
    assert!(!v.dead);
    assert_eq!(v.cur_hp, f64::from(v.max_hp));
    assert_eq!(v.cur_mp, f64::from(v.max_mp));

    set_hp(&mut world, 100.0);
    hit(&mut world, 500.0, DamageHit::default());
    assert!(world.objects.get_component::<Vitals>(&PLAYER).unwrap().dead);
}

/// Round 8 (J): the percent legs are a share of the recoverable pool. Java's
/// `_hpPercent / 100` is int division, so the Phoenix Cubic's 70 % (10042)
/// left its owner at 0 HP, MP and CP; the port gives the 70 % Java means.
/// `removed = false` keeps the buff, so its exit does not recompute the pools.
#[test]
fn a_partial_cheat_death_restores_its_share() {
    let (mut world, _rx) = world();
    let effect = SkillEffect::CheatDeath {
        hp: -1,
        mp: -1,
        cp: -1,
        hp_percent: 70,
        mp_percent: -1,
        cp_percent: -1,
        removed: false,
        trigger_skills: Vec::new(),
    };
    let s = listener_buff(&mut world, SHILLIEN_PROTECTION, effect);
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &s);
    set_hp(&mut world, 100.0);

    hit(&mut world, 500.0, DamageHit::default());
    let v = world.objects.get_component::<Vitals>(&PLAYER).unwrap();
    assert!(!v.dead);
    assert_eq!(v.cur_hp, 3500.0);
}
