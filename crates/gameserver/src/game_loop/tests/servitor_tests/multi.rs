//! `SummonMulti` — several servitors at once, paid for in summon points.
//!
//! Superior Summon Mastery (11254) grants `MAX_SUMMON_POINTS 4`; Summon Cute
//! Bear (11256) costs 2, so two bears fit and a third does not.

use super::*;
use crate::game_loop::servitor::{max_summon_points, servitors_of, summon_points_used};
use crate::model::skill::condition::SkillCondition;

const BEAR: i32 = 14929;
const CUTE_BEAR: i32 = 11256;
const MASTERY: i32 = 11254;

fn multi_world() -> World {
    let (mut world, _db, _l) = servitor_world();
    let mut t = crate::data::npc_data::default_template(BEAR);
    t.type_name = "Servitor".into();
    t.level = 80;
    t.base_hp_max = 400.0;
    t.collision_radius = 10.0;
    world.data.npc_data.insert_for_test(t);
    let skills = dist::skills();
    for id in [CUTE_BEAR, MASTERY] {
        world
            .data
            .skill_data
            .insert_for_test(skills.get(id, 1).unwrap().clone());
    }
    let _ = ingame_caster(&mut world, CID, OWNER, 0, 0);
    world
}

/// Learn the mastery, and Cute Bear too, which a relog re-casts.
fn grant_points(world: &mut World) {
    let book = &mut world
        .objects
        .get_component_mut::<crate::model::components::skills::SkillBook>(&OWNER)
        .unwrap()
        .0;
    book.insert(MASTERY, 1);
    book.insert(CUTE_BEAR, 1);
    crate::game_loop::stats::passive_skills::recompute_conditioned_passives(world, OWNER);
}

fn cast_bear(world: &mut World) {
    let skill = skill_by_id(world, CUTE_BEAR, 1).unwrap();
    crate::game_loop::skills::effects::apply_skill_effects(world, OWNER, OWNER, &skill);
}

fn can_summon_bear(world: &World) -> bool {
    let skill = skill_by_id(world, CUTE_BEAR, 1).unwrap();
    let cond = skill
        .conditions
        .iter()
        .find(|c| matches!(c, SkillCondition::CanSummonMulti { .. }))
        .unwrap()
        .clone();
    crate::game_loop::skills::conditions::check_for_test(world, OWNER, OWNER, &[cond])
}

#[test]
fn superior_summon_mastery_grants_four_points() {
    let mut world = multi_world();
    assert_eq!(max_summon_points(&world, OWNER), 0);
    grant_points(&mut world);
    assert_eq!(max_summon_points(&world, OWNER), 4);
}

/// Two bears at 2 points each fill the four; a third is refused by both the
/// condition and the effect, and the first two stay out.
#[test]
fn two_bears_fit_and_a_third_does_not() {
    let mut world = multi_world();
    assert!(!can_summon_bear(&world), "no points without the mastery");
    grant_points(&mut world);
    assert!(can_summon_bear(&world));
    cast_bear(&mut world);
    cast_bear(&mut world);
    assert_eq!(servitors_of(&world, OWNER).len(), 2);
    assert_eq!(summon_points_used(&world, OWNER), 4);
    assert!(!can_summon_bear(&world));
    cast_bear(&mut world);
    assert_eq!(servitors_of(&world, OWNER).len(), 2);
}

/// One ordinary, point-free servitor out refuses a multi summon beside it.
#[test]
fn a_lone_ordinary_servitor_refuses_a_multi_summon() {
    let mut world = multi_world();
    grant_points(&mut world);
    summon_servitor(&mut world, OWNER, PANTHER, 1, 1200, 0, 0).unwrap();
    assert!(!can_summon_bear(&world));
}

/// An ordinary `Summon` sends every servitor home first.
#[test]
fn an_ordinary_summon_replaces_all_of_them() {
    let mut world = multi_world();
    grant_points(&mut world);
    cast_bear(&mut world);
    cast_bear(&mut world);
    let panther = summon_servitor(&mut world, OWNER, PANTHER, 1, 1200, 0, 0).unwrap();
    assert_eq!(servitors_of(&world, OWNER), vec![panther]);
}

/// `ServitorHold` toggles every servitor; `UnsummonServitor` with one of
/// them targeted dismisses only that one, and with no target the rest.
#[test]
fn orders_reach_every_servitor() {
    let mut world = multi_world();
    grant_points(&mut world);
    cast_bear(&mut world);
    cast_bear(&mut world);
    let bears = servitors_of(&world, OWNER);
    handle_servitor_action(&mut world, CID, OWNER, "ServitorHold", 0);
    for bear in &bears {
        assert!(
            !world
                .objects
                .get_component::<ServitorOf>(bear)
                .unwrap()
                .following
        );
    }

    world.objects.add_components(
        &OWNER,
        crate::model::components::combat::TargetRef(Some(bears[1])),
    );
    handle_servitor_action(&mut world, CID, OWNER, "UnsummonServitor", 0);
    assert_eq!(servitors_of(&world, OWNER), vec![bears[0]]);
    world
        .objects
        .add_components(&OWNER, crate::model::components::combat::TargetRef(None));
    handle_servitor_action(&mut world, CID, OWNER, "UnsummonServitor", 0);
    assert!(servitors_of(&world, OWNER).is_empty());
}

/// Logout keeps a row per servitor, and login brings both back.
#[test]
fn both_bears_come_back_after_a_relog() {
    let mut world = multi_world();
    world.cfg.character.restore_servitor_on_reconnect = true;
    grant_points(&mut world);
    cast_bear(&mut world);
    cast_bear(&mut world);
    on_owner_leave_world(&mut world, OWNER);
    assert!(servitors_of(&world, OWNER).is_empty());
    assert_eq!(
        world
            .objects
            .get_component::<crate::model::components::summons::PlayerSummons>(&OWNER)
            .unwrap()
            .0
            .len(),
        2
    );
    crate::game_loop::servitor::restore_servitor_on_login(&mut world, OWNER);
    assert_eq!(servitors_of(&world, OWNER).len(), 2);
}

/// Spirit of the Cat (929), a Summoner transformation, sends every servitor
/// home.
#[test]
fn spirit_of_the_cat_unsummons_every_servitor() {
    let mut world = multi_world();
    grant_points(&mut world);
    cast_bear(&mut world);
    cast_bear(&mut world);
    let spirit = dist::skills().get(929, 1).unwrap().clone();
    assert!(
        spirit
            .effects
            .iter()
            .any(|e| matches!(e, SkillEffect::UnsummonServitors))
    );
    crate::game_loop::skills::effects::apply_skill_effects(&mut world, OWNER, OWNER, &spirit);
    assert!(servitors_of(&world, OWNER).is_empty());
}

fn set_hp(world: &mut World, oid: i32, cur: f64, max: i32) {
    let v = world.objects.get_component_mut::<Vitals>(&oid).unwrap();
    (v.max_hp, v.cur_hp) = (max, cur);
}

fn hp(world: &World, oid: i32) -> f64 {
    world.objects.get_component::<Vitals>(&oid).unwrap().cur_hp
}

/// Servitor Balance Life (11299): the owner and both bears end on the
/// pooled HP percentage — here (250 + 1000 + 1000) / 3000 = 75 %.
#[test]
fn servitor_balance_life_pools_owner_and_servitors() {
    let mut world = multi_world();
    grant_points(&mut world);
    cast_bear(&mut world);
    cast_bear(&mut world);
    let bears = servitors_of(&world, OWNER);
    set_hp(&mut world, OWNER, 250.0, 1000);
    for &bear in &bears {
        set_hp(&mut world, bear, 1000.0, 1000);
    }
    // The effect alone: the skill's HealOverTime buff would recompute the
    // owner's real max HP over the hand-set pool.
    let mut balance = dist::skills().get(11299, 1).unwrap().clone();
    balance
        .effects
        .retain(|e| matches!(e, SkillEffect::RebalanceHpSummon));
    assert_eq!(balance.effects.len(), 1);
    crate::game_loop::skills::effects::apply_skill_effects(&mut world, OWNER, OWNER, &balance);
    assert_eq!(hp(&world, OWNER), 750.0);
    for &bear in &bears {
        assert_eq!(hp(&world, bear), 750.0);
    }
}

/// Sacrificial Soul (11152) aimed at a summon kills every servitor and says
/// so; aimed at anything else it does nothing.
#[test]
fn sacrificial_soul_kills_every_servitor() {
    let mut world = multi_world();
    grant_points(&mut world);
    cast_bear(&mut world);
    cast_bear(&mut world);
    let bears = servitors_of(&world, OWNER);
    let soul = dist::skills().get(11152, 1).unwrap().clone();
    assert!(
        soul.effects
            .iter()
            .any(|e| matches!(e, SkillEffect::SacrificeSummon))
    );

    crate::game_loop::skills::effects::apply_skill_effects(&mut world, OWNER, OWNER, &soul);
    assert!(
        bears
            .iter()
            .all(|&b| !crate::game_loop::helpers::is_dead(&world, b))
    );

    crate::game_loop::skills::effects::apply_skill_effects(&mut world, OWNER, bears[0], &soul);
    assert!(
        bears
            .iter()
            .all(|&b| crate::game_loop::helpers::is_dead(&world, b))
    );
}
