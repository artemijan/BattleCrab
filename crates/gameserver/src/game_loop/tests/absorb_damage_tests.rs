use super::*;
use crate::game_loop::combat::DamageHit;
use data::model::components::stats::PlayerVitals;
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

fn set_hp_without_cp(world: &mut World, hp: f64) {
    let v = world.vitals_mut(PLAYER);
    (v.max_hp, v.cur_hp) = (5000, hp);
    world.comp_mut::<PlayerVitals>(PLAYER).cur_cp = 0.0;
}

fn max_hp(world: &World) -> f64 {
    f64::from(world.vitals(PLAYER).max_hp)
}

fn buffed(world: &World, id: i32) -> bool {
    crate::game_loop::skills::abnormal::has_buff(world, PLAYER, id)
}

fn mob_hits(world: &mut World, damage: f64, hit: DamageHit) {
    combat::apply_physical_damage(world, MOB, PLAYER, damage, hit);
}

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

fn barrier(world: &mut World) -> Skill {
    let effect = SkillEffect::AbsorbDamage {
        damage: 50.0,
        per: false,
    };
    listener_buff(world, BARRIER, effect)
}

#[test]
fn the_barrier_soaks_until_its_pool_runs_out() {
    let (mut world, _rx) = world();
    let s = barrier(&mut world);
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &s);
    set_hp_without_cp(&mut world, 3000.0);

    mob_hits(&mut world, 30.0, DamageHit::default());
    assert_eq!(hp(&world, PLAYER), 3000.0);
    assert!(buffed(&world, BARRIER));

    mob_hits(&mut world, 30.0, DamageHit::default());
    assert!(!buffed(&world, BARRIER));
    assert_eq!(hp(&world, PLAYER), max_hp(&world).min(3000.0) - 10.0);
}

#[test]
fn a_dot_tick_passes_the_barrier() {
    let (mut world, _rx) = world();
    let s = barrier(&mut world);
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &s);
    set_hp_without_cp(&mut world, 3000.0);
    mob_hits(
        &mut world,
        40.0,
        DamageHit {
            dot: true,
            ..Default::default()
        },
    );
    assert_eq!(hp(&world, PLAYER), 2960.0);
    assert!(buffed(&world, BARRIER));
}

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
    set_hp_without_cp(&mut world, 100.0);
    world.vitals_mut(PLAYER).cur_mp = 1.0;

    mob_hits(&mut world, 500.0, DamageHit::default());
    assert!(!buffed(&world, SHILLIEN_PROTECTION));
    let v = world.vitals(PLAYER);
    assert!(!v.dead);
    assert_eq!(v.cur_hp, f64::from(v.max_hp));
    assert_eq!(v.cur_mp, f64::from(v.max_mp));

    set_hp_without_cp(&mut world, 100.0);
    mob_hits(&mut world, 500.0, DamageHit::default());
    assert!(world.vitals(PLAYER).dead);
}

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
    set_hp_without_cp(&mut world, 100.0);

    mob_hits(&mut world, 500.0, DamageHit::default());
    let v = world.vitals(PLAYER);
    assert!(!v.dead);
    assert_eq!(v.cur_hp, 3500.0);
}
