use super::*;

#[test]
fn lucky_exempts_a_newbie_from_the_death_exp_penalty() {
    const LUCKY: i32 = 194;
    let (mut world, _db, _l) = cc2_world();
    let mut lucky = cc_skill(LUCKY, SkillEffect::Lucky, "LUCKY");
    lucky.effect_point = 100;
    lucky.is_debuff = false;
    world.data.skill_data.insert_for_test(lucky);
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);

    set_level(&mut world, CASTER, 5);
    assert!(
        !crate::game_loop::death::is_lucky(&world, CASTER),
        "level alone is not enough — the buff has to be up"
    );
    land(&mut world, CASTER, CASTER, LUCKY);
    assert!(
        crate::game_loop::death::is_lucky(&world, CASTER),
        "a level-5 character holding Lucky is exempt"
    );

    set_level(&mut world, CASTER, 10);
    assert!(
        !crate::game_loop::death::is_lucky(&world, CASTER),
        "…and the buff alone is not enough past level 9"
    );
}

#[test]
fn focus_attack_grants_the_single_target_stat_and_gives_it_back() {
    use data::model::stats::Stat;

    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let mut focus = cc_skill(9414, SkillEffect::PolearmSingleTarget, "NONE");
    focus.target_type = TargetType::Self_;
    world.data.skill_data.insert_for_test(focus);

    let stat = |world: &World| {
        world
            .objects
            .get_component::<model::components::stats::StatModifiers>(&CASTER)
            .map_or(0.0, |m| {
                model::stat_finalize::finalize(m, Stat::PhysicalPolearmTargetSingle, 0.0)
            })
    };
    assert_eq!(stat(&world), 0.0, "nothing before the toggle");

    land(&mut world, CASTER, CASTER, 9414);
    assert!(
        stat(&world) > 0.0,
        "the toggle grants it, got {}",
        stat(&world)
    );

    effects::handle_buff_expire(&mut world, CASTER, 9414);
    assert_eq!(
        stat(&world),
        0.0,
        "and `onExit` takes it back — otherwise the sweep is lost forever"
    );
}

#[test]
fn residence_death_fortune_softens_a_mob_death_but_not_a_pvp_one() {
    use data::model::stats::Stat;

    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    // Exp is set above the level threshold: exactly on it the delevel clamp
    // zeroes the loss and nothing is measured.
    world.data.experience =
        data::ExperienceData::from_table(vec![0, 0, 1000, 2000, 3000, 103_000], 5).into();
    let mob = NPC_OID;
    let killer_player = CASTER + 1;
    add_test_npc(&mut world, mob, 90101, "Monster", 5, 100, 0, 0);
    let _k = ingame_player(&mut world, CID + 1, killer_player, 50, 0, 0);

    let lost_against = |world: &mut World, killer: i32| -> i64 {
        if let Some(p) = world.objects.get_component_mut::<Player>(&CASTER) {
            p.level = 4;
            p.exp = 50_000;
        }
        crate::game_loop::death::apply_death_exp_penalty_ex(world, CASTER, false, Some(killer));
        50_000
            - world
                .objects
                .get_component::<Player>(&CASTER)
                .map_or(0, |p| p.exp)
    };

    let plain_mob = lost_against(&mut world, mob);
    let plain_pvp = lost_against(&mut world, killer_player);
    assert!(plain_mob > 0, "a mob death costs exp to begin with");

    stack_mul_modifier(&mut world, CASTER, Stat::ReduceExpLostByMob, 0.88);

    assert!(
        lost_against(&mut world, mob) < plain_mob,
        "dying to a monster now costs less"
    );
    assert_eq!(
        lost_against(&mut world, killer_player),
        plain_pvp,
        "but dying to a player is untouched — the stat is keyed on the killer"
    );
}

#[test]
fn shadow_sense_grants_its_accuracy_only_at_night() {
    use data::model::stats::Stat;

    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let mut sense = cc_skill(
        294,
        SkillEffect::NightStatModify {
            stat: Stat::AccuracyCombat,
            amount: 3.0,
            mode: model::stats::StatModifierType::Diff,
        },
        "SHADOW_SENSE",
    );
    sense.target_type = TargetType::Self_;
    world.data.skill_data.insert_for_test(sense);

    let accuracy = |world: &World| stat_add(world, CASTER, Stat::AccuracyCombat);

    land(&mut world, CASTER, CASTER, 294);
    assert!(
        has_buff(&world, CASTER, 294),
        "the buff lands regardless of the hour"
    );

    crate::game_loop::stats::night_stats::refresh_one(&mut world, CASTER, false);
    assert_eq!(accuracy(&world), 0.0, "by day it grants nothing");

    crate::game_loop::stats::night_stats::refresh_one(&mut world, CASTER, true);
    assert_eq!(accuracy(&world), 3.0, "at night the accuracy appears");

    crate::game_loop::stats::night_stats::refresh_one(&mut world, CASTER, false);
    assert_eq!(accuracy(&world), 0.0, "and dawn takes it back again");
}
