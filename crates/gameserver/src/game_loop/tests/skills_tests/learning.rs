//! Acquiring and losing skills: the learn gates and books, auto-learn, and
//! what a delevel takes away.

use super::*;

/// Java `restoreCharData` runs `checkPlayerSkills` before the stats are read:
/// at character *select* the stored skills are cut to the level first, so the
/// built `Player` folds the downgraded passive at its new level next to the
/// one that survives, and its enter-world `UserInfo` is right the first time.
#[test]
fn delevel_filter_on_select_keeps_passive_stats() {
    let (mut world, _db_tx, _db_rx, _link) = test_world();
    world.data.player_templates =
        data::PlayerTemplateData::from_vec(vec![human_fighter_template()]).into();
    register_delevel_passives(&mut world.data);
    // Skill 93: its only level is within any character's reach.
    world
        .data
        .skill_trees
        .insert_for_test(0, skill_learn(93, 1, "Survivor", 1, 100));
    world
        .data
        .skill_data
        .insert_for_test(p_atk_passive(93, 1, 7.0));

    let mut chr = dummy_char(4213, "Robe");
    chr.level = 30; // 30 < 40 - 9: level 2 of skill 91 is out of the grace
    chr.skills = vec![(91, 2, 0), (93, 1, 0)];
    let _out = crate::game_loop::tests::lobby_tests::at_lobby(&mut world, 1, vec![chr]);
    select_unchanged(&mut world, 1, 0);

    let Some(ClientSession::Entering(s)) = world.clients.get(&1) else {
        panic!("entering");
    };
    let bundle = s.player();
    assert_eq!(bundle.skills.0.get(&91), Some(&1), "downgraded in the book");
    assert_eq!(bundle.skills.0.get(&93), Some(&1), "the other one stays");
    assert_eq!(
        bundle.stat_modifiers.add.get(&Stat::PhysicalAttack),
        Some(&17.0),
        "10 of the reachable level, not 25, and the survivor's 7"
    );
}

/// A passive that adds `amount` to P. Atk.
fn p_atk_passive(id: i32, level: i32, amount: f64) -> Skill {
    use data::model::skill::effects::{SkillEffect, StatModifierEffect};
    Skill {
        id,
        level,
        operate_type: OperateType::Passive,
        effects: vec![SkillEffect::StatModifier(StatModifierEffect {
            stat: Stat::PhysicalAttack,
            amount,
            ..Default::default()
        })],
        ..Default::default()
    }
}

/// Skill 91 for the delevel tests: level 1 at getLevel 20 adds 10 P. Atk,
/// level 2 at getLevel 40 adds 25.
fn register_delevel_passives(data: &mut GameData) {
    for (level, get_level, amount) in [(1, 20, 10.0), (2, 40, 25.0)] {
        data.skill_trees
            .insert_for_test(0, skill_learn(91, level, "Passive", get_level, 100));
        data.skill_data
            .insert_for_test(p_atk_passive(91, level, amount));
    }
}

/// The skills the auto-learn fixtures' trees name: `getAvailableSkills` drops
/// a tree level above the skill's highest loaded one.
fn register_tree_skills(data: &mut GameData) {
    for (id, level) in [(1000, 1), (91, 1), (91, 2)] {
        data.skill_data.insert_for_test(Skill {
            id,
            level,
            ..Default::default()
        });
    }
}

/// `AutoLearnSkills`: `rewardSkills` must grant every reachable class skill,
/// not just autoGet ones — and only autoGet ones when the flag is off.
#[test]
fn auto_learn_grants_all_reachable_class_skills() {
    use data::skill_tree::SkillLearn;

    let mk_data = || {
        let mut data = GameData::for_test();
        data.player_templates =
            data::PlayerTemplateData::from_vec(vec![human_fighter_template()]).into();
        // Class 0: a level-1 autoGet skill + a non-autoGet class skill (id 91,
        // levels 1@getLevel5 and 2@getLevel10).
        data.skill_trees.insert_for_test(
            0,
            SkillLearn {
                auto_get: true,
                ..skill_learn(1000, 1, "Auto", 1, 0)
            },
        );
        data.skill_trees
            .insert_for_test(0, skill_learn(91, 1, "Class1", 5, 100));
        data.skill_trees
            .insert_for_test(0, skill_learn(91, 2, "Class2", 10, 200));
        register_tree_skills(&mut data);
        data
    };

    let spawn_level_5 = |world: &mut World| {
        let mut chr = dummy_char(2001, "Al");
        chr.level = 5;
        let bundle = Player::from_char(&world.data, &chr);
        let (link_out, _r) = tokio::sync::mpsc::unbounded_channel();
        let s = get_test_session(1, link_out, bundle);
        let (_session, bundle) = s.into_ingame();
        crate::game_loop::client::lobby::enter_world::spawn_into(bundle, world);
    };

    // Flag ON: the class skill (id 91 @ level 1, the max reachable at char
    // level 5) is auto-learned alongside the autoGet skill.
    {
        let (link_tx, _l) = tokio::sync::mpsc::unbounded_channel();
        let (db_tx, _d) = tokio::sync::mpsc::unbounded_channel();
        let mut world = crate::game_loop::tests::new_world(link_tx, 7, 3, 0, mk_data(), db_tx);
        world.cfg.character.auto_learn_skills = true;
        spawn_level_5(&mut world);
        death::reward_skills(&mut world, 2001);
        let book = &world.objects.get_component::<SkillBook>(&2001).unwrap().0;
        assert_eq!(book.get(&1000), Some(&1), "autoGet skill granted");
        assert_eq!(
            book.get(&91),
            Some(&1),
            "class skill auto-learned at level 5"
        );
    }

    // Flag OFF: only the autoGet skill; the class skill stays unlearned.
    {
        let (link_tx, _l) = tokio::sync::mpsc::unbounded_channel();
        let (db_tx, _d) = tokio::sync::mpsc::unbounded_channel();
        let mut world = crate::game_loop::tests::new_world(link_tx, 7, 3, 0, mk_data(), db_tx);
        assert!(!world.cfg.character.auto_learn_skills, "default is off");
        spawn_level_5(&mut world);
        death::reward_skills(&mut world, 2001);
        let book = &world.objects.get_component::<SkillBook>(&2001).unwrap().0;
        assert_eq!(book.get(&1000), Some(&1), "autoGet skill granted");
        assert_eq!(
            book.get(&91),
            None,
            "class skill NOT auto-learned when flag is off"
        );
    }
}

/// `giveAvailableSkills`' `skillCounter` counts the skills not known before:
/// an upgrade alone brings no `ShortCutInit` and no "learned N new skills"
/// line.
#[test]
fn auto_learn_notice_counts_new_skills_only() {
    use data::skill_tree::SkillLearn;

    let mut data = GameData::for_test();
    data.player_templates =
        data::PlayerTemplateData::from_vec(vec![human_fighter_template()]).into();
    data.skill_trees.insert_for_test(
        0,
        SkillLearn {
            auto_get: true,
            ..skill_learn(1000, 1, "Auto", 1, 0)
        },
    );
    data.skill_trees
        .insert_for_test(0, skill_learn(91, 1, "Class1", 5, 100));
    data.skill_trees
        .insert_for_test(0, skill_learn(91, 2, "Class2", 10, 200));
    register_tree_skills(&mut data);
    let (link_tx, _l) = tokio::sync::mpsc::unbounded_channel();
    let (db_tx, _d) = tokio::sync::mpsc::unbounded_channel();
    let mut world = crate::game_loop::tests::new_world(link_tx, 7, 3, 0, data, db_tx);
    world.cfg.character.auto_learn_skills = true;
    let mut chr = dummy_char(2001, "Al");
    chr.level = 5;
    let bundle = Player::from_char(&world.data, &chr);
    let mut rx = ingame_bundle(&mut world, 1, vec![], bundle);
    drain(&mut rx);

    death::reward_skills(&mut world, 2001);
    assert!(
        has_sm(&drain(&mut rx), server_packets::sm_ids::S1_2),
        "two new skills are announced"
    );

    world
        .objects
        .get_component_mut::<Player>(&2001)
        .unwrap()
        .level = 10;
    death::reward_skills(&mut world, 2001);
    assert_eq!(
        world
            .objects
            .get_component::<SkillBook>(&2001)
            .unwrap()
            .0
            .get(&91),
        Some(&2),
        "the upgrade is granted"
    );
    assert!(
        !has_sm(&drain(&mut rx), server_packets::sm_ids::S1_2),
        "an upgrade is not a new skill"
    );
}

/// The login half of `rewardSkills` counts like the in-world one: an upgrade
/// is not a new skill, so a login that only upgrades says nothing, and one
/// that adds a skill announces it.
#[test]
fn login_notice_counts_new_skills_only() {
    use data::skill_tree::SkillLearn;

    let enter = |known: Vec<(i32, i32, i32)>| {
        let mut data = GameData::for_test();
        data.player_templates =
            data::PlayerTemplateData::from_vec(vec![human_fighter_template()]).into();
        data.skill_trees.insert_for_test(
            0,
            SkillLearn {
                auto_get: true,
                ..skill_learn(1000, 1, "Auto", 1, 0)
            },
        );
        data.skill_trees
            .insert_for_test(0, skill_learn(91, 1, "Class1", 5, 100));
        data.skill_trees
            .insert_for_test(0, skill_learn(91, 2, "Class2", 10, 200));
        register_tree_skills(&mut data);
        let (link_tx, _l) = tokio::sync::mpsc::unbounded_channel();
        let (db_tx, _d) = tokio::sync::mpsc::unbounded_channel();
        let mut world = crate::game_loop::tests::new_world(link_tx, 7, 3, 0, data, db_tx);
        world.cfg.character.auto_learn_skills = true;
        let mut chr = dummy_char(2001, "Al");
        chr.level = 10;
        chr.skills = known;
        let bundle = Player::from_char(&world.data, &chr);
        let (out_tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        world.clients.insert(
            1,
            ClientSession::Entering(Box::new(get_test_session(1, out_tx, bundle))),
        );
        handle_enter_world(&mut world, 1);
        let book = world
            .objects
            .get_component::<SkillBook>(&2001)
            .unwrap()
            .0
            .clone();
        (
            book.get(&91).copied(),
            has_sm(&drain(&mut rx), server_packets::sm_ids::S1_2),
        )
    };
    assert_eq!(
        enter(vec![(1000, 1, 0), (91, 1, 0)]),
        (Some(2), false),
        "an upgrade alone is not announced"
    );
    assert_eq!(
        enter(vec![(91, 1, 0)]),
        (Some(2), true),
        "the new autoGet skill is"
    );
}

/// Learning the next level of an enchanted skill keeps the enchant on its
/// shortcut, as the skill keeps it (Java's `giveSkill` passes sub-level 0).
#[test]
fn learning_keeps_the_shortcut_enchant() {
    use data::model::components::skills::SkillEnchants;

    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    world.objects.get_component_mut::<Player>(&3001).unwrap().sp = 500;
    world
        .data
        .skill_trees
        .insert_for_test(0, skill_learn(1003, 2, "Enchanted", 1, 100));
    stub_skill(&mut world, 1003, 1);
    stub_skill(&mut world, 1003, 2);
    world.data.skill_data.insert_enchanted_for_test(Skill {
        id: 1003,
        level: 2,
        sub_level: 1001,
        ..Default::default()
    });
    world
        .objects
        .get_component_mut::<SkillBook>(&3001)
        .unwrap()
        .0
        .insert(1003, 1);
    world
        .objects
        .add_components(&3001, SkillEnchants([(1003, 1001)].into_iter().collect()));
    crate::game_loop::client::shortcuts::handle_request_short_cut_reg(
        &mut world,
        1,
        &shortcut_reg_body(2, 0, 1003, 1),
    );
    crate::game_loop::client::shortcuts::update_skill_shortcuts(&mut world, 3001, 1003, 1, 1001);
    drain(&mut rx);

    handle_request_acquire_skill(
        &mut world,
        1,
        &acquire_skill_body(1003, 2, cp::combat::RequestAcquireSkill::CLASS),
    );
    let sc = player_shortcuts(&world, 3001)
        .into_iter()
        .find(|sc| sc.id == 1003)
        .unwrap();
    assert_eq!((sc.level, sc.sub_level), (2, 1001));
}

/// `Player.checkPlayerSkills` on delevel: a skill above the `(level − 9)` grace
/// is downgraded to the highest still-reachable level, then removed once even
/// level 1 is out of range — and kept untouched when `DecreaseSkillOnDelevel`
/// is off. The passive's stats follow the book each time.
#[test]
fn delevel_downgrades_then_removes_skills() {
    let mk_data = || {
        let mut data = GameData::for_test();
        data.player_templates =
            data::PlayerTemplateData::from_vec(vec![human_fighter_template()]).into();
        register_delevel_passives(&mut data);
        // Skill 92: a single level @ getLevel 7 — the 9-level grace keeps it
        // at any character level.
        data.skill_trees
            .insert_for_test(0, skill_learn(92, 1, "S3", 7, 100));
        data
    };

    // Spawn a level-40 character who knows the skills, then force the level down
    // (a delevel already applied to the model) and run the check. Returns the
    // skill's level and the P. Atk the passives add.
    let run = |decrease_flag: bool, new_level: i32, skill_id: i32| -> (Option<i32>, f64) {
        let (link_tx, _l) = tokio::sync::mpsc::unbounded_channel();
        let (db_tx, _d) = tokio::sync::mpsc::unbounded_channel();
        let mut world = crate::game_loop::tests::new_world(link_tx, 7, 3, 0, mk_data(), db_tx);
        world.cfg.character.decrease_skill_level = decrease_flag;

        let mut chr = dummy_char(2001, "Al");
        chr.level = 40;
        chr.skills = vec![(91, 2, 0), (92, 1, 0)];
        let bundle = Player::from_char(&world.data, &chr);
        let (link_out, _r) = tokio::sync::mpsc::unbounded_channel();
        let s = get_test_session(1, link_out, bundle);
        let (_session, bundle) = s.into_ingame();
        crate::game_loop::client::lobby::enter_world::spawn_into(bundle, &mut world);
        let p_atk = |w: &World| crate::game_loop::helpers::stat_add(w, 2001, Stat::PhysicalAttack);
        assert_eq!(p_atk(&world), 25.0, "level 2 is folded in at first");

        world
            .objects
            .get_component_mut::<Player>(&2001)
            .unwrap()
            .level = new_level;
        death::check_player_skills(&mut world, 2001);
        let known = world
            .objects
            .get_component::<SkillBook>(&2001)
            .unwrap()
            .0
            .get(&skill_id)
            .copied();
        (known, p_atk(&world))
    };

    // 40 → 30: skill 91 @ level 2 (getLevel 40) is out of the grace (30 < 31)
    // → downgrade to the highest reachable level (1, getLevel 20).
    assert_eq!(
        run(true, 30, 91),
        (Some(1), 10.0),
        "downgraded to the highest reachable level"
    );
    // 40 → 5: even level 1 (getLevel 20) is out of the grace (5 < 11) → removed.
    assert_eq!(
        run(true, 5, 91),
        (None, 0.0),
        "removed when no level is reachable"
    );
    // Skill 92 (getLevel 7) at level 1: the grace keeps it (1 ≥ 7 − 9).
    assert_eq!(
        run(true, 1, 92),
        (Some(1), 0.0),
        "grace keeps a getLevel-7 skill at level 1"
    );
    // Flag off: kept despite being out of range.
    assert_eq!(
        run(false, 5, 91),
        (Some(2), 25.0),
        "kept when DecreaseSkillOnDelevel is off"
    );
}

/// `RequestAcquireSkill.checkPlayerSkill` gates: an under-level request sends
/// `YOU_DO_NOT_MEET_THE_SKILL_LEVEL_REQUIREMENTS`, an unaffordable one sends
/// `YOU_DO_NOT_HAVE_ENOUGH_SP_TO_LEARN_THIS_SKILL` — instead of silently dropping.
#[test]
fn skill_acquire_gates_send_system_messages() {
    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0); // dummy_char: class 0, level 1, sp 0
    drain(&mut rx);

    // Under-level: get_level 10 > player level 1.
    world
        .data
        .skill_trees
        .insert_for_test(0, skill_learn(1001, 1, "Too High", 10, 0));
    // Reachable level, but costs more SP than the player has (sp 0).
    world
        .data
        .skill_trees
        .insert_for_test(0, skill_learn(1002, 1, "Too Pricey", 1, 100));
    stub_skill(&mut world, 1001, 1);
    stub_skill(&mut world, 1002, 1);

    handle_request_acquire_skill(
        &mut world,
        1,
        &acquire_skill_body(1001, 1, cp::combat::RequestAcquireSkill::CLASS),
    );
    assert_eq!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE),
        vec![server_packets::sm_ids::YOU_DO_NOT_MEET_THE_SKILL_LEVEL_REQUIREMENTS],
    );

    handle_request_acquire_skill(
        &mut world,
        1,
        &acquire_skill_body(1002, 1, cp::combat::RequestAcquireSkill::CLASS),
    );
    assert_eq!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE),
        vec![server_packets::sm_ids::YOU_DO_NOT_HAVE_ENOUGH_SP_TO_LEARN_THIS_SKILL],
    );

    // Neither gate learned the skill.
    let book = world.objects.get_component::<SkillBook>(&3001).unwrap();
    assert!(!book.0.contains_key(&1001) && !book.0.contains_key(&1002));
}

/// `checkPlayerSkill`'s required-item leg: a book-gated entry (the class trees'
/// `<item id count/>` children) is refused without the book, and consumes it
/// with the disappear message when the player has it.
#[test]
fn skill_acquire_requires_and_consumes_the_book() {
    use data::skill_tree::SkillLearn;
    use model::inventory::Inventory;

    const BOOK: i32 = 8618; // Ancient Book: Divine Inspiration (Modern Language)

    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    world.cfg.character.divine_inspiration_sp_book_needed = true;
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    world.objects.get_component_mut::<Player>(&3001).unwrap().sp = 500;
    world.data.skill_trees.insert_for_test(
        0,
        SkillLearn {
            required_items: vec![(BOOK, 1)],
            ..skill_learn(1003, 1, "Book Gated", 1, 100)
        },
    );
    stub_skill(&mut world, 1003, 1);
    drain(&mut rx);

    // No book in the bag → `YOU_DO_NOT_HAVE_THE_NECESSARY_MATERIALS_OR_PREREQUISITES_TO_LEARN_THIS_SKILL`,
    // and neither the skill nor the SP moves.
    handle_request_acquire_skill(
        &mut world,
        1,
        &acquire_skill_body(1003, 1, cp::combat::RequestAcquireSkill::CLASS),
    );
    assert_eq!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE),
        vec![server_packets::sm_ids::YOU_DO_NOT_HAVE_THE_NECESSARY_MATERIALS_OR_PREREQUISITES_TO_LEARN_THIS_SKILL],
    );
    assert!(
        !world
            .objects
            .get_component::<SkillBook>(&3001)
            .unwrap()
            .0
            .contains_key(&1003),
        "book-gated skill not learned without the book"
    );
    assert_eq!(
        world.objects.get_component::<Player>(&3001).unwrap().sp,
        500,
        "SP untouched when the item gate refuses"
    );

    // With the book: learned, book destroyed, `S1_DISAPPEARED` (count 1), SP paid.
    let World { objects, data, .. } = &mut world;
    objects
        .get_component_mut::<Inventory>(&3001)
        .unwrap()
        .add_item(&data.item_data, 9100, BOOK, 1);
    handle_request_acquire_skill(
        &mut world,
        1,
        &acquire_skill_body(1003, 1, cp::combat::RequestAcquireSkill::CLASS),
    );
    assert_eq!(
        world
            .objects
            .get_component::<SkillBook>(&3001)
            .unwrap()
            .0
            .get(&1003),
        Some(&1)
    );
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&3001)
            .unwrap()
            .count_of(BOOK),
        0,
        "the book is consumed"
    );
    assert_eq!(
        world.objects.get_component::<Player>(&3001).unwrap().sp,
        400,
        "500 SP - levelUpSp(100)"
    );
    assert!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&server_packets::sm_ids::S1_DISAPPEARED),
        "the disappear message for the consumed book"
    );
}

/// `AcquireSkillList`'s per-entry required-item block (Java writes
/// `getRequiredItems()` as `count` then `(int id, long count)` each) — it was a
/// hard-coded zero, so the client never showed the book beside the skill.
#[test]
fn acquire_skill_list_carries_the_required_book() {
    use data::skill_tree::SkillLearn;

    const BOOK: i32 = 8618;

    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    let _rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    world.data.skill_trees.insert_for_test(
        0,
        SkillLearn {
            required_items: vec![(BOOK, 2)],
            ..skill_learn(1003, 1, "Book Gated", 1, 100)
        },
    );
    // `getAvailableSkills` drops a tree level above the skill's highest loaded
    // one, so the skill itself must exist.
    world.data.skill_data.insert_for_test(Skill {
        id: 1003,
        level: 1,
        ..Default::default()
    });

    let view = crate::game_loop::character::player_info::player_view(&world, 3001).expect("view");
    let skills = world.objects.get_component::<SkillBook>(&3001).unwrap();
    let pkt = network::enter_world::acquire_skill_list(
        view.p,
        skills,
        None,
        &world.data,
        world.cfg.character.maximum_player_level,
    );

    // 0x90, i16 entry count, then: i32 id, i32 level, i64 sp, u8 getLevel,
    // u8 dualClass, u8 isNew, u8 reqCount, (i32 itemId, i64 count)…,
    // u8 removeCount.
    assert_eq!(pkt[0], 0x90);
    assert_eq!(
        i16::from_le_bytes([pkt[1], pkt[2]]),
        1,
        "one learnable skill"
    );
    assert_eq!(i32::from_le_bytes(pkt[3..7].try_into().unwrap()), 1003);
    assert_eq!(i32::from_le_bytes(pkt[7..11].try_into().unwrap()), 1);
    assert_eq!(pkt[21], 1, "a skill the player does not know is new");
    assert_eq!(pkt[22], 1, "one required item");
    assert_eq!(i32::from_le_bytes(pkt[23..27].try_into().unwrap()), BOOK);
    assert_eq!(i64::from_le_bytes(pkt[27..35].try_into().unwrap()), 2);
    assert_eq!(pkt[35], 0, "no remove-skills");
    assert_eq!(pkt.len(), 36);
}

/// `DivineInspirationSpBookNeeded = False` (this dist): `checkPlayerSkill`
/// returns early for skill 1405, so it needs no book — and because that `return`
/// sits above Java's SP deduction, no SP either. Only 1405 is waived.
#[test]
fn divine_inspiration_book_waiver_also_waives_sp() {
    use data::skill_tree::{DIVINE_INSPIRATION_SKILL_ID, SkillLearn};

    const BOOK: i32 = 8618;

    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    world.cfg.character.divine_inspiration_sp_book_needed = false;
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    world.objects.get_component_mut::<Player>(&3001).unwrap().sp = 500;
    world.data.skill_trees.insert_for_test(
        0,
        SkillLearn {
            required_items: vec![(BOOK, 1)],
            ..skill_learn(DIVINE_INSPIRATION_SKILL_ID, 1, "Divine Inspiration", 1, 100)
        },
    );
    // A second book-gated skill that is *not* Divine Inspiration — the waiver is
    // keyed to skill 1405, not to "has required items".
    world.data.skill_trees.insert_for_test(
        0,
        SkillLearn {
            required_items: vec![(BOOK, 1)],
            ..skill_learn(1003, 1, "Book Gated", 1, 100)
        },
    );
    stub_skill(&mut world, DIVINE_INSPIRATION_SKILL_ID, 1);
    stub_skill(&mut world, 1003, 1);
    drain(&mut rx);

    handle_request_acquire_skill(
        &mut world,
        1,
        &acquire_skill_body(
            DIVINE_INSPIRATION_SKILL_ID,
            1,
            cp::combat::RequestAcquireSkill::CLASS,
        ),
    );
    assert_eq!(
        world
            .objects
            .get_component::<SkillBook>(&3001)
            .unwrap()
            .0
            .get(&DIVINE_INSPIRATION_SKILL_ID),
        Some(&1),
        "learned with no book in the bag"
    );
    assert_eq!(
        world.objects.get_component::<Player>(&3001).unwrap().sp,
        500,
        "Java's early return skips the SP deduction too"
    );

    // The other book-gated skill is still refused.
    drain(&mut rx);
    handle_request_acquire_skill(
        &mut world,
        1,
        &acquire_skill_body(1003, 1, cp::combat::RequestAcquireSkill::CLASS),
    );
    assert_eq!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE),
        vec![server_packets::sm_ids::YOU_DO_NOT_HAVE_THE_NECESSARY_MATERIALS_OR_PREREQUISITES_TO_LEARN_THIS_SKILL],
        "the waiver is keyed to skill 1405 alone"
    );
}
