//! `ChangeBody` — a transform picked by one roll, without its skills.
//!
//! Salvation's `handlers/skill/effects/ChangeBody.java`: `onStart` rolls
//! `Rnd.get(100)` and takes the first `(templateId, minChance, maxChance)`
//! row with `min <= roll < max` through `transform(id, false)`; `onExit`
//! reverts it.

use super::*;
use crate::game_loop::skills::effects::handle_buff_expire;
use crate::model::components::skills::SkillBook;
use crate::model::skill::Skill;
use crate::model::skill::effects::SkillEffect;
use crate::model::skill::target::TargetType;

const CASTER: i32 = 3001;
const CID: u32 = 1;
const CURSE: i32 = 9730;
/// Template 500's own Dispel Transform.
const DISPEL_TRANSFORM: i32 = 619;

fn world() -> World {
    let (mut world, ..) = cast_test_world();
    world.data.transforms = crate::data::TransformData::load_from(crate::data::DIST_GAME).into();
    world.data.skill_data.insert_for_test(Skill {
        id: CURSE,
        level: 1,
        target_type: TargetType::Self_,
        abnormal_time: 30,
        abnormal_level: 1,
        abnormal_type: "CHANGE_BODY_TEST".into(),
        effects: vec![SkillEffect::ChangeBody {
            templates: vec![(500, 0, 20), (501, 20, 100)],
        }],
        ..Default::default()
    });
    let _ = ingame_caster(&mut world, CID, CASTER, 0, 0);
    world
}

fn transform_id(world: &World) -> i32 {
    world
        .objects
        .get_component::<Player>(&CASTER)
        .unwrap()
        .transform_id
}

fn knows(world: &World, id: i32) -> bool {
    world
        .objects
        .get_component::<SkillBook>(&CASTER)
        .is_some_and(|b| b.0.contains_key(&id))
}

fn land(world: &mut World, roll: i32) {
    let skill = skill_by_id(world, CURSE, 1).unwrap();
    world.clear_forced_rolls();
    world.force_rolls([roll; 8]);
    effects::apply_skill_effects(world, CASTER, CASTER, &skill);
}

/// The roll picks the row: 19 is still template 500, 20 is 501.
#[test]
fn the_roll_picks_the_template() {
    let mut world = world();
    land(&mut world, 19);
    assert_eq!(transform_id(&world), 500);
    handle_buff_expire(&mut world, CASTER, CURSE);
    assert_eq!(transform_id(&world), 0);

    land(&mut world, 20);
    assert_eq!(transform_id(&world), 501);
}

/// The transform's skills are withheld, and the revert leaves a skill the
/// player knew on their own where it was.
#[test]
fn the_transform_skills_are_withheld() {
    let mut world = world();
    land(&mut world, 0);
    assert_eq!(transform_id(&world), 500);
    assert!(!knows(&world, DISPEL_TRANSFORM));

    handle_buff_expire(&mut world, CASTER, CURSE);
    world
        .objects
        .get_component_mut::<SkillBook>(&CASTER)
        .unwrap()
        .0
        .insert(DISPEL_TRANSFORM, 1);
    land(&mut world, 0);
    handle_buff_expire(&mut world, CASTER, CURSE);
    assert_eq!(transform_id(&world), 0);
    assert!(knows(&world, DISPEL_TRANSFORM));
}

/// `ChangeBody.onStart` runs only for a curse that landed: resisted, it
/// transforms nobody (and so leaves no transform without a buff to end it).
#[test]
fn a_resisted_curse_transforms_nobody() {
    let mut world = world();
    let curser = CASTER + 1;
    let _c = ingame_player(&mut world, CID + 1, curser, 100, 0, 0);
    let mut curse = skill_by_id(&world, CURSE, 1).unwrap();
    curse.id = CURSE + 1;
    curse.target_type = TargetType::Enemy;
    curse.is_debuff = true;
    curse.activate_rate = 0;
    world.data.skill_data.insert_for_test(curse.clone());

    world.force_rolls([99; 8]);
    effects::apply_skill_effects(&mut world, curser, CASTER, &curse);
    assert_eq!(transform_id(&world), 0, "a resisted curse changes nobody");
}

/// Frantic Curse (14524) spreads five templates over the hundred.
#[test]
fn frantic_curse_parses_its_templates() {
    let skills = dist::skills();
    assert!(
        skills
            .get(14524, 1)
            .unwrap()
            .effects
            .iter()
            .any(|e| matches!(
                e,
                SkillEffect::ChangeBody { templates } if *templates == vec![
                    (500, 0, 20),
                    (501, 20, 40),
                    (502, 40, 60),
                    (503, 60, 80),
                    (504, 80, 100),
                ]
            ))
    );
}
