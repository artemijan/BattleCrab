use super::*;
use data::SkillCheckSettings;
use data::model::components::skills::SkillBook;

const ILLEGAL_SKILL: i32 = 999_001;

fn world_with_one_class_skill(check: SkillCheckSettings) -> World {
    let (mut world, ..) = test_world();
    world.data.skill_check = check;
    world
        .data
        .skill_trees
        .insert_for_test(0, skill_learn(3, 1, "Power Strike", 1, 0));
    world
}

fn char_with_skills(object_id: i32, skills: &[(i32, i32, i32)]) -> CharData {
    let mut chr = dummy_char(object_id, "Checked");
    chr.class_id = 0;
    chr.base_class_id = 0;
    chr.skills = skills.to_vec();
    chr
}

fn book_of(bundle: &data::model::PlayerData) -> Vec<(i32, i32)> {
    let mut v: Vec<(i32, i32)> = bundle.skills.0.iter().map(|(&i, &l)| (i, l)).collect();
    v.sort_unstable();
    v
}

#[test]
fn enable_finds_an_illegal_row_and_remove_drops_it() {
    let row = (ILLEGAL_SKILL, 1);
    for (label, settings, kept, found) in [
        (
            "off by default",
            SkillCheckSettings::default(),
            true,
            vec![],
        ),
        (
            "check and remove",
            SkillCheckSettings {
                enable: true,
                remove: true,
                gm: true,
            },
            false,
            vec![row],
        ),
        (
            "check only",
            SkillCheckSettings {
                enable: true,
                remove: false,
                gm: true,
            },
            true,
            vec![row],
        ),
    ] {
        let world = world_with_one_class_skill(settings);
        let chr = char_with_skills(4101, &[(3, 1, 0), (ILLEGAL_SKILL, 1, 0)]);
        let bundle = data::model::Player::from_char(&world.data, &chr);

        let book = if kept {
            vec![(3, 1), row]
        } else {
            vec![(3, 1)]
        };
        assert_eq!(book_of(&bundle), book, "{label}: the book");
        assert_eq!(bundle.illegal_skills, found, "{label}: the finding");
    }
}

#[test]
fn skill_check_gm_false_exempts_a_gm_and_true_checks_them() {
    for (gm_key, expect_checked) in [(false, false), (true, true)] {
        let mut world = world_with_one_class_skill(SkillCheckSettings {
            enable: true,
            remove: true,
            gm: gm_key,
        });
        // `test_world`'s access table is empty, so nothing is a GM; load the
        // real one, where 100 is.
        world.data.admin = data::AdminData::load_from(data::DIST_GAME).into();
        let mut chr = char_with_skills(4104, &[(ILLEGAL_SKILL, 1, 0)]);
        chr.access_level = 100;
        let bundle = data::model::Player::from_char(&world.data, &chr);

        assert_eq!(
            !bundle.illegal_skills.is_empty(),
            expect_checked,
            "SkillCheckGM = {gm_key}: a GM should {} be checked",
            if expect_checked { "" } else { "not" }
        );
        assert_eq!(
            book_of(&bundle).is_empty(),
            expect_checked,
            "SkillCheckGM = {gm_key}: and the skill should {} be removed",
            if expect_checked { "" } else { "not" }
        );
    }
}

#[test]
fn an_ordinary_character_is_checked_whatever_skill_check_gm_says() {
    for gm_key in [false, true] {
        let world = world_with_one_class_skill(SkillCheckSettings {
            enable: true,
            remove: true,
            gm: gm_key,
        });
        let chr = char_with_skills(4105, &[(ILLEGAL_SKILL, 1, 0)]);
        let bundle = data::model::Player::from_char(&world.data, &chr);
        assert_eq!(
            bundle.illegal_skills,
            vec![(ILLEGAL_SKILL, 1)],
            "SkillCheckGM = {gm_key} must not affect a plain character"
        );
    }
}

#[test]
fn an_excluded_from_check_skill_is_kept_though_no_tree_grants_it() {
    let mut world = world_with_one_class_skill(SkillCheckSettings {
        enable: true,
        remove: true,
        gm: true,
    });
    let mut skill = passive_clan_test_skill(ILLEGAL_SKILL);
    skill.excluded_from_check = true;
    world.data.skill_data.insert_for_test(skill);

    let chr = char_with_skills(4106, &[(ILLEGAL_SKILL, 1, 0)]);
    let bundle = data::model::Player::from_char(&world.data, &chr);
    assert_eq!(book_of(&bundle), vec![(ILLEGAL_SKILL, 1)]);
    commons::assert_empty!(bundle.illegal_skills);
}

#[test]
fn noble_skills_come_from_the_column_and_survive_the_check() {
    let mut world = world_with_one_class_skill(SkillCheckSettings {
        enable: true,
        remove: true,
        gm: true,
    });
    world
        .data
        .skill_trees
        .set_noble_skills_for_test(vec![(1323, 1)]);

    let mut chr = char_with_skills(4107, &[(1323, 1, 0)]);
    chr.noble = true;
    let bundle = data::model::Player::from_char(&world.data, &chr);
    assert_eq!(
        book_of(&bundle),
        vec![(1323, 1)],
        "the nobless keeps Noblesse Blessing"
    );

    let chr = char_with_skills(4108, &[(1323, 1, 0)]);
    let bundle = data::model::Player::from_char(&world.data, &chr);
    assert!(
        book_of(&bundle).is_empty(),
        "a non-nobless holding the row loses it"
    );
    assert_eq!(bundle.illegal_skills, vec![(1323, 1)]);
}

#[test]
fn hero_and_noble_skills_are_filtered_out_of_the_flush() {
    let (mut world, ..) = test_world();
    world
        .data
        .skill_trees
        .set_noble_skills_for_test(vec![(1323, 1)]);
    world
        .data
        .skill_trees
        .set_hero_skills_for_test(vec![(395, 1)]);
    let _rx = ingame_player(&mut world, 1, 4109, 0, 0, 0);
    if let Some(book) = world.objects.get_component_mut::<SkillBook>(&4109) {
        book.0.insert(1323, 1);
        book.0.insert(395, 1);
        book.0.insert(3, 1);
    }

    let save = crate::game_loop::net::build_save_data(&world, 4109).expect("save data");
    let stored: Vec<i32> = save.skills.iter().map(|&(id, _, _)| id).collect();
    assert_eq!(
        stored,
        vec![3],
        "only the learned class skill is written; hero 395 and noble 1323 are not"
    );
}
