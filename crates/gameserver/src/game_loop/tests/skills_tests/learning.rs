use super::*;

#[test]
fn delevel_filter_on_select_keeps_passive_stats() {
    let (mut world, _db_tx, _db_rx, _link) = test_world();
    world.data.player_templates =
        data::PlayerTemplateData::from_vec(vec![human_fighter_template()]).into();
    register_delevel_passives(&mut world.data);
    world
        .data
        .skill_trees
        .insert_for_test(0, skill_learn(93, 1, "Survivor", 1, 100));
    world
        .data
        .skill_data
        .insert_for_test(p_atk_passive(93, 1, 7.0));

    let mut chr = dummy_char(4213, "Robe");
    chr.level = 30;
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

fn register_delevel_passives(data: &mut GameData) {
    for (level, get_level, amount) in [(1, 20, 10.0), (2, 40, 25.0)] {
        data.skill_trees
            .insert_for_test(0, skill_learn(91, level, "Passive", get_level, 100));
        data.skill_data
            .insert_for_test(p_atk_passive(91, level, amount));
    }
}

fn world_of(data: GameData) -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (link_tx, link_rx) = tokio::sync::mpsc::unbounded_channel();
    let (db_tx, db_rx) = tokio::sync::mpsc::unbounded_channel();
    (new_world(link_tx, 7, 3, 0, data, db_tx), db_rx, link_rx)
}

fn fighter_data() -> GameData {
    let mut data = GameData::for_test();
    data.player_templates =
        data::PlayerTemplateData::from_vec(vec![human_fighter_template()]).into();
    data
}

fn auto_learn_data() -> GameData {
    let mut data = fighter_data();
    data.skill_trees.insert_for_test(
        0,
        data::skill_tree::SkillLearn {
            auto_get: true,
            ..skill_learn(1000, 1, "Auto", 1, 0)
        },
    );
    data.skill_trees
        .insert_for_test(0, skill_learn(91, 1, "Class1", 5, 100));
    data.skill_trees
        .insert_for_test(0, skill_learn(91, 2, "Class2", 10, 200));
    // A tree level above the skill's highest loaded one is not offered.
    for (id, level) in [(1000, 1), (91, 1), (91, 2)] {
        data.skill_data.insert_for_test(Skill {
            id,
            level,
            ..Default::default()
        });
    }
    data
}

#[test]
fn auto_learn_grants_the_reachable_skills_and_announces_the_new_ones() {
    let (mut world, _db, _link) = world_of(auto_learn_data());
    let mut chr = dummy_char(2001, "Al");
    chr.level = 5;
    let bundle = Player::from_char(&world.data, &chr);
    let mut rx = ingame_bundle(&mut world, 1, vec![], bundle);
    let mut reward = |world: &mut World| {
        drain(&mut rx);
        death::reward_skills(world, 2001);
        let book = &world.comp::<SkillBook>(2001).0;
        (
            [1000, 91].map(|id| book.get(&id).copied()),
            has_sm(&drain(&mut rx), server_packets::sm_ids::S1_2),
        )
    };

    assert!(!world.cfg.character.auto_learn_skills, "default is off");
    let (known, _) = reward(&mut world);
    assert_eq!(known, [Some(1), None], "flag off: only the autoGet skill");

    world.cfg.character.auto_learn_skills = true;
    assert_eq!(
        reward(&mut world),
        ([Some(1), Some(1)], true),
        "flag on: the class skill at the level reachable at 5, announced"
    );

    world.player_mut(2001).level = 10;
    assert_eq!(
        reward(&mut world),
        ([Some(1), Some(2)], false),
        "the upgrade is granted, but is not a new skill"
    );
}

#[test]
fn login_notice_counts_new_skills_only() {
    let enter = |known: Vec<(i32, i32, i32)>| {
        let (mut world, _db, _link) = world_of(auto_learn_data());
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
        let book = world.comp::<SkillBook>(2001).0.clone();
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

#[test]
fn learning_keeps_the_shortcut_enchant() {
    use data::model::components::skills::SkillEnchants;

    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    world.player_mut(3001).sp = 500;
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
    world.comp_mut::<SkillBook>(3001).0.insert(1003, 1);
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

#[test]
fn delevel_downgrades_then_removes_skills() {
    let mk_data = || {
        let mut data = fighter_data();
        register_delevel_passives(&mut data);
        data.skill_trees
            .insert_for_test(0, skill_learn(92, 1, "S3", 7, 100));
        data
    };

    let run = |decrease_flag: bool, new_level: i32, skill_id: i32| -> (Option<i32>, f64) {
        let (mut world, _db, _link) = world_of(mk_data());
        world.cfg.character.decrease_skill_level = decrease_flag;

        let mut chr = dummy_char(2001, "Al");
        chr.level = 40;
        chr.skills = vec![(91, 2, 0), (92, 1, 0)];
        let bundle = Player::from_char(&world.data, &chr);
        let _rx = ingame_bundle(&mut world, 1, vec![], bundle);
        let p_atk = |w: &World| crate::game_loop::helpers::stat_add(w, 2001, Stat::PhysicalAttack);
        assert_eq!(p_atk(&world), 25.0, "level 2 is folded in at first");

        world.player_mut(2001).level = new_level;
        death::check_player_skills(&mut world, 2001);
        let known = world.comp::<SkillBook>(2001).0.get(&skill_id).copied();
        (known, p_atk(&world))
    };

    assert_eq!(
        run(true, 30, 91),
        (Some(1), 10.0),
        "downgraded to the highest reachable level"
    );
    assert_eq!(
        run(true, 5, 91),
        (None, 0.0),
        "removed when no level is reachable"
    );
    assert_eq!(
        run(true, 1, 92),
        (Some(1), 0.0),
        "grace keeps a getLevel-7 skill at level 1"
    );
    assert_eq!(
        run(false, 5, 91),
        (Some(2), 25.0),
        "kept when DecreaseSkillOnDelevel is off"
    );
}

#[test]
fn skill_acquire_gates_send_system_messages() {
    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    drain(&mut rx);

    world
        .data
        .skill_trees
        .insert_for_test(0, skill_learn(1001, 1, "Too High", 10, 0));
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

    let book = world.comp::<SkillBook>(3001);
    assert!(!book.0.contains_key(&1001) && !book.0.contains_key(&1002));
}

#[test]
fn skill_acquire_requires_and_consumes_the_book() {
    use data::skill_tree::SkillLearn;

    const BOOK: i32 = 8618;

    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    world.cfg.character.divine_inspiration_sp_book_needed = true;
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    world.player_mut(3001).sp = 500;
    world.data.skill_trees.insert_for_test(
        0,
        SkillLearn {
            required_items: vec![(BOOK, 1)],
            ..skill_learn(1003, 1, "Book Gated", 1, 100)
        },
    );
    stub_skill(&mut world, 1003, 1);
    drain(&mut rx);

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
        !world.comp::<SkillBook>(3001).0.contains_key(&1003),
        "book-gated skill not learned without the book"
    );
    assert_eq!(
        world.player(3001).sp,
        500,
        "SP untouched when the item gate refuses"
    );

    give_item(&mut world, 3001, 9100, BOOK, 1);
    handle_request_acquire_skill(
        &mut world,
        1,
        &acquire_skill_body(1003, 1, cp::combat::RequestAcquireSkill::CLASS),
    );
    assert_eq!(world.comp::<SkillBook>(3001).0.get(&1003), Some(&1));
    assert_eq!(world.bag(3001).count_of(BOOK), 0, "the book is consumed");
    assert_eq!(world.player(3001).sp, 400, "500 SP - levelUpSp(100)");
    assert!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&server_packets::sm_ids::S1_DISAPPEARED),
        "the disappear message for the consumed book"
    );
}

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
    world.data.skill_data.insert_for_test(Skill {
        id: 1003,
        level: 1,
        ..Default::default()
    });

    let view = crate::game_loop::character::player_info::player_view(&world, 3001).expect("view");
    let skills = world.comp::<SkillBook>(3001);
    let pkt = network::enter_world::acquire_skill_list(
        view.p,
        skills,
        None,
        &world.data,
        world.cfg.character.maximum_player_level,
    );

    // 0x90, i16 entry count, then: i32 id, i32 level, i64 sp, u8 getLevel, u8
    // dualClass, u8 isNew, u8 reqCount, (i32 itemId, i64 count) per
    // requirement, u8 removeCount.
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

#[test]
fn divine_inspiration_book_waiver_also_waives_sp() {
    use data::skill_tree::{DIVINE_INSPIRATION_SKILL_ID, SkillLearn};

    const BOOK: i32 = 8618;

    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    world.cfg.character.divine_inspiration_sp_book_needed = false;
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    world.player_mut(3001).sp = 500;
    world.data.skill_trees.insert_for_test(
        0,
        SkillLearn {
            required_items: vec![(BOOK, 1)],
            ..skill_learn(DIVINE_INSPIRATION_SKILL_ID, 1, "Divine Inspiration", 1, 100)
        },
    );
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
            .comp::<SkillBook>(3001)
            .0
            .get(&DIVINE_INSPIRATION_SKILL_ID),
        Some(&1),
        "learned with no book in the bag"
    );
    assert_eq!(
        world.player(3001).sp,
        500,
        "Java's early return skips the SP deduction too"
    );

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
