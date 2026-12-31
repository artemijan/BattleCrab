use super::*;

use data::model::skill::effect_flag;
use data::model::skill::effects::SkillEffect;
use data::model::stats::Stat;

const PLAYER: i32 = 9001;
const CID: u32 = 1;

#[test]
fn block_move_stops_movement_and_nothing_else() {
    let (mut world, _db, _l) = cast_test_world();
    let _c = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    assert!(
        !abnormal::is_movement_disabled(&world, PLAYER),
        "mobile to begin with"
    );

    give_flag_buff(&mut world, PLAYER, 110, effect_flag::IMMOBILIZED);
    assert!(
        abnormal::is_movement_disabled(&world, PLAYER),
        "BlockMove pins them in place"
    );
    assert!(
        !abnormal::is_blocked_from_actions(&world, PLAYER),
        "immobilise is not a stun — attacking and casting stay available"
    );
}

#[test]
fn the_incoming_skill_picks_which_reflect_stat_is_read() {
    const FOE: i32 = 9002;
    const PHYSICAL: i32 = 0;
    const MAGIC: i32 = 1;
    let cast = |stat: Stat, magic_type: i32| {
        let (mut world, _db, _l) = cast_test_world();
        let _c = ingame_caster(&mut world, CID, PLAYER, 0, 0);
        let _f = ingame_caster(&mut world, CID + 1, FOE, 50, 0);
        set_add_modifier(&mut world, FOE, stat, 100.0);
        let skill = model::skill::Skill {
            id: 9_201,
            level: 1,
            magic_type,
            is_debuff: true,
            is_continuous: true,
            activate_rate: 100,
            abnormal_type: "PA_DOWN".into(),
            abnormal_level: 1,
            abnormal_time: 60,
            effects: vec![SkillEffect::StatModifier(test_stat_modifier_effect())],
            ..Default::default()
        };
        world.data.skill_data.insert_for_test(skill.clone());
        world.force_rolls([0; 32]);
        crate::game_loop::skills::cast::activate_on_target(&mut world, PLAYER, FOE, &skill);
        let holds = |oid: i32| game_loop::skills::abnormal::has_buff(&world, oid, skill.id);
        (holds(PLAYER), holds(FOE))
    };
    let (reflected, landed) = ((true, false), (false, true));

    assert_eq!(cast(Stat::ReflectSkillPhysic, PHYSICAL), reflected);
    assert_eq!(cast(Stat::ReflectSkillPhysic, MAGIC), landed);
    assert_eq!(cast(Stat::ReflectSkillMagic, MAGIC), reflected);
    assert_eq!(cast(Stat::ReflectSkillMagic, PHYSICAL), landed);
}

#[test]
fn a_reflected_debuff_lands_on_the_caster_and_the_damage_on_the_target() {
    const FOE: i32 = 9002;
    let (mut world, _db, _l) = cast_test_world();
    let _c = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let _f = ingame_caster(&mut world, CID + 1, FOE, 50, 0);
    set_add_modifier(&mut world, FOE, Stat::ReflectSkillMagic, 100.0);
    let skill = model::skill::Skill {
        id: 9_200,
        level: 1,
        magic_type: 1,
        is_debuff: true,
        is_continuous: true,
        activate_rate: 100,
        abnormal_type: "PA_DOWN".into(),
        abnormal_level: 1,
        abnormal_time: 60,
        effects: vec![
            SkillEffect::MagicalDamage {
                power: 50.0,
                debuff_modifier: 1.0,
                races: Vec::new(),
                race_modifier: 1.0,
            },
            SkillEffect::StatModifier(test_stat_modifier_effect()),
        ],
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(skill.clone());
    let hp = |world: &World, oid: i32| world.vitals(oid).cur_hp;
    let (caster_before, foe_before) = (hp(&world, PLAYER), hp(&world, FOE));
    world.force_rolls([0; 32]);
    crate::game_loop::skills::cast::activate_on_target(&mut world, PLAYER, FOE, &skill);

    assert!(
        hp(&world, FOE) < foe_before,
        "the damage still hits the target"
    );
    assert_eq!(
        hp(&world, PLAYER),
        caster_before,
        "the caster takes no damage"
    );
    assert!(
        game_loop::skills::abnormal::has_buff(&world, PLAYER, 9_200),
        "the debuff turns on the caster"
    );
    assert!(
        !game_loop::skills::abnormal::has_buff(&world, FOE, 9_200),
        "and not on the target"
    );
}
