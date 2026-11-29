//! Acquiring and losing skills: the learn gates and books, auto-learn, and
//! what a delevel takes away.

use super::*;

/// Delevel skill filtering runs at character *select*, before `from_char`, so
/// the built `Player` folds only the surviving passives and its enter-world
/// `UserInfo` is right the first time (the casting-speed-349 bug). A robe
/// mystic delevelled to 4 has Weapon Mastery 2 (getLevel 14) fall outside the
/// 9-level grace and drop to level 1, but keeps Spellcraft, so casting speed
/// stays 366 (base 333 × WIT 20's 1.0 × Spellcraft's +10 % in a robe).
#[test]
fn delevel_filter_on_select_keeps_passive_stats() {
    const DIST: &str = crate::data::DIST_GAME;
    let (link_tx, _link_rx) = tokio::sync::mpsc::unbounded_channel();
    let (db_tx, _db_rx) = tokio::sync::mpsc::unbounded_channel();
    let mut data = GameData::for_test();
    data.player_templates = dist::player_templates_owned();
    data.stat_bonus = crate::data::stat_bonus::StatBonus::load_from(DIST);
    data.item_data = dist::items_owned();
    data.skill_data = dist::skills_owned();
    data.skill_trees = dist::skill_trees_owned();
    let world = World::new(link_tx, 7, 3, 0, data, db_tx);

    let mut chr = dummy_char(4213, "Robe");
    chr.class_id = 10;
    chr.base_class_id = 10;
    chr.level = 4; // 4 < 14 − 9: Weapon Mastery 2 is out of the grace
    chr.items = vec![
        paperdoll_row(1001, 6, 5),
        paperdoll_row(1002, 425, 6),
        paperdoll_row(1003, 461, 11),
    ];
    // Spellcraft (163, in no Essence tree, so the delevel check never touches
    // it) + Magician's Curiosity (118, getLevel 1) +
    // Weapon Mastery 2 (249, getLevel 14) that a level-4 delevel downgrades.
    chr.skills = vec![(163, 1, 0), (118, 1, 0), (249, 2, 0)];

    // The select-time filter (what `filter_skills_on_select` runs).
    let mut skills: std::collections::HashMap<i32, i32> =
        chr.skills.iter().map(|&(id, lvl, _)| (id, lvl)).collect();
    let changes = death::maybe_skill_remove_on_delevel(
        &world,
        chr.object_id,
        chr.class_id,
        chr.level,
        &mut skills,
    );
    assert!(
        changes.iter().any(|&(id, a)| id == 249 && a == Some(1)),
        "Weapon Mastery downgraded at level 4"
    );
    chr.skills = skills.into_iter().map(|(id, lvl)| (id, lvl, 0)).collect();

    // `from_char` on the corrected skills: Weapon Mastery at 1, Spellcraft
    // kept, so the casting-speed bonus is folded in and the first UserInfo is
    // 366 (not the bare 333).
    let bundle = Player::from_char(&world.data, &chr);
    assert_eq!(
        bundle.skills.0.get(&249),
        Some(&1),
        "Weapon Mastery downgraded in the book"
    );
    assert!(bundle.skills.0.contains_key(&163), "Spellcraft survives");
    assert_eq!(
        bundle.combat.m_atk_spd, 366,
        "Spellcraft's casting-speed bonus intact"
    );
}

/// A live level-down (`check_player_skills`) downgrades a now-too-high passive
/// and re-folds the stat block: Weapon Mastery 2 (249, getLevel 14, +m.atk)
/// drops to level 1 at level 4, lowering m.atk, while Spellcraft (in no tree)
/// stays and keeps casting speed at 366. Only passive skills move stats — step 4.
#[test]
fn live_delevel_removes_passive_and_recomputes_stats() {
    const DIST: &str = crate::data::DIST_GAME;
    let (link_tx, _link_rx) = tokio::sync::mpsc::unbounded_channel();
    let (db_tx, _db_rx) = tokio::sync::mpsc::unbounded_channel();
    let mut data = GameData::for_test();
    data.player_templates = dist::player_templates_owned();
    data.stat_bonus = crate::data::stat_bonus::StatBonus::load_from(DIST);
    data.item_data = dist::items_owned();
    data.skill_data = dist::skills_owned();
    data.skill_trees = dist::skill_trees_owned();
    let mut world = World::new(link_tx, 7, 3, 0, data, db_tx);

    let mut chr = dummy_char(4214, "Mage");
    chr.class_id = 10;
    chr.base_class_id = 10;
    chr.level = 4;
    chr.items = vec![
        paperdoll_row(1001, 6, 5),
        paperdoll_row(1002, 425, 6),
        paperdoll_row(1003, 461, 11),
    ];
    // Spellcraft (163, in no tree) + Weapon Mastery 2 (249, getLevel 14, passive +m.atk).
    chr.skills = vec![(163, 1, 0), (249, 2, 0)];
    let bundle = Player::from_char(&world.data, &chr);
    let m_atk_with_mastery = bundle.combat.m_atk;
    bundle.spawn_into(&mut world);

    // Level-down check downgrades Weapon Mastery (4 < 14 − 9) and re-folds
    // the stats.
    death::check_player_skills(&mut world, 4214);
    assert_eq!(
        world
            .objects
            .get_component::<SkillBook>(&4214)
            .unwrap()
            .0
            .get(&249),
        Some(&1),
        "Weapon Mastery downgraded"
    );
    assert!(
        world
            .objects
            .get_component::<SkillBook>(&4214)
            .unwrap()
            .0
            .contains_key(&163),
        "Spellcraft kept"
    );
    // Weapon Mastery 2's extra +m.atk is gone; Spellcraft's casting-speed bonus (366)
    // is now un-corrupted by 249 and correctly folded from the reduced book.
    assert!(
        pcs(&world, 4214).m_atk < m_atk_with_mastery,
        "downgrading Weapon Mastery lowered m.atk"
    );
    assert_eq!(
        pcs(&world, 4214).m_atk_spd,
        366,
        "recompute re-folds only the surviving passives"
    );
}

/// `AutoLearnSkills`: `rewardSkills` must grant every reachable class skill,
/// not just autoGet ones — and only autoGet ones when the flag is off.
#[test]
fn auto_learn_grants_all_reachable_class_skills() {
    use crate::data::skill_tree::SkillLearn;

    let mk_data = || {
        let mut data = GameData::for_test();
        data.player_templates =
            crate::data::PlayerTemplateData::from_vec(vec![human_fighter_template()]);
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
        data
    };

    let spawn_level_5 = |world: &mut World| {
        let mut chr = dummy_char(2001, "Al");
        chr.level = 5;
        let bundle = Player::from_char(&world.data, &chr);
        let (link_out, _r) = tokio::sync::mpsc::unbounded_channel();
        let s = get_test_session(1, link_out, bundle);
        let (_session, bundle) = s.into_ingame();
        bundle.spawn_into(world);
    };

    // Flag ON: the class skill (id 91 @ level 1, the max reachable at char
    // level 5) is auto-learned alongside the autoGet skill.
    {
        let (link_tx, _l) = tokio::sync::mpsc::unbounded_channel();
        let (db_tx, _d) = tokio::sync::mpsc::unbounded_channel();
        let mut world = World::new(link_tx, 7, 3, 0, mk_data(), db_tx);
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
        let mut world = World::new(link_tx, 7, 3, 0, mk_data(), db_tx);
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

/// `Player.checkPlayerSkills` on delevel: a skill above the `(level − 9)` grace
/// is downgraded to the highest still-reachable level, then removed once even
/// level 1 is out of range — and kept untouched when `DecreaseSkillOnDelevel`
/// is off.
#[test]
fn delevel_downgrades_then_removes_skills() {
    let mk_data = || {
        let mut data = GameData::for_test();
        data.player_templates =
            crate::data::PlayerTemplateData::from_vec(vec![human_fighter_template()]);
        // Skill 91: level 1 @ getLevel 20, level 2 @ getLevel 40.
        data.skill_trees
            .insert_for_test(0, skill_learn(91, 1, "S1", 20, 100));
        data.skill_trees
            .insert_for_test(0, skill_learn(91, 2, "S2", 40, 200));
        // Skill 92: a single level @ getLevel 7 — the 9-level grace keeps it
        // at any character level.
        data.skill_trees
            .insert_for_test(0, skill_learn(92, 1, "S3", 7, 100));
        data
    };

    // Spawn a level-40 character who knows the skills, then force the level down
    // (a delevel already applied to the model) and run the check.
    let run = |decrease_flag: bool, new_level: i32, skill_id: i32| -> Option<i32> {
        let (link_tx, _l) = tokio::sync::mpsc::unbounded_channel();
        let (db_tx, _d) = tokio::sync::mpsc::unbounded_channel();
        let mut world = World::new(link_tx, 7, 3, 0, mk_data(), db_tx);
        world.cfg.character.decrease_skill_level = decrease_flag;

        let mut chr = dummy_char(2001, "Al");
        chr.level = 40;
        chr.skills = vec![(91, 2, 0), (92, 1, 0)];
        let bundle = Player::from_char(&world.data, &chr);
        let (link_out, _r) = tokio::sync::mpsc::unbounded_channel();
        let s = get_test_session(1, link_out, bundle);
        let (_session, bundle) = s.into_ingame();
        bundle.spawn_into(&mut world);

        world
            .objects
            .get_component_mut::<Player>(&2001)
            .unwrap()
            .level = new_level;
        death::check_player_skills(&mut world, 2001);
        world
            .objects
            .get_component::<SkillBook>(&2001)
            .unwrap()
            .0
            .get(&skill_id)
            .copied()
    };

    // 40 → 30: skill 91 @ level 2 (getLevel 40) is out of the grace (30 < 31)
    // → downgrade to the highest reachable level (1, getLevel 20).
    assert_eq!(
        run(true, 30, 91),
        Some(1),
        "downgraded to the highest reachable level"
    );
    // 40 → 5: even level 1 (getLevel 20) is out of the grace (5 < 11) → removed.
    assert_eq!(run(true, 5, 91), None, "removed when no level is reachable");
    // Skill 92 (getLevel 7) at level 1: the grace keeps it (1 ≥ 7 − 9).
    assert_eq!(
        run(true, 1, 92),
        Some(1),
        "grace keeps a getLevel-7 skill at level 1"
    );
    // Flag off: kept despite being out of range.
    assert_eq!(
        run(false, 5, 91),
        Some(2),
        "kept when DecreaseSkillOnDelevel is off"
    );
}

/// `RequestAcquireSkill.checkPlayerSkill` gates: an under-level request sends
/// `YOU_DO_NOT_MEET_THE_SKILL_LEVEL_REQUIREMENTS`, an unaffordable one a
/// failed `ExAcquireSkillResult` carrying
/// `YOU_DO_NOT_HAVE_ENOUGH_SP_TO_LEARN_THIS_SKILL`.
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
    load_skills(&mut world, &[1001, 1002]);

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
        acquire_results(&drain(&mut rx)),
        vec![(
            1002,
            1,
            false,
            server_packets::sm_ids::YOU_DO_NOT_HAVE_ENOUGH_SP_TO_LEARN_THIS_SKILL
        )],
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
    use crate::data::skill_tree::SkillLearn;
    use model::inventory::Inventory;

    const BOOK: i32 = 8618; // Ancient Book: Divine Inspiration (Modern Language)

    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    world.cfg.character.divine_inspiration_sp_book_needed = true;
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    world.objects.get_component_mut::<Player>(&3001).unwrap().sp = 500;
    world.data.skill_trees.insert_for_test(
        0,
        SkillLearn {
            required_items: vec![vec![(BOOK, 1)]],
            ..skill_learn(1003, 1, "Book Gated", 1, 100)
        },
    );
    load_skills(&mut world, &[1003]);
    drain(&mut rx);

    // No book in the bag → a failed `ExAcquireSkillResult` with
    // `NOT_ENOUGH_ITEMS_TO_LEARN_THE_SKILL`, and neither the skill nor the SP
    // moves.
    handle_request_acquire_skill(
        &mut world,
        1,
        &acquire_skill_body(1003, 1, cp::combat::RequestAcquireSkill::CLASS),
    );
    assert_eq!(
        acquire_results(&drain(&mut rx)),
        vec![(
            1003,
            1,
            false,
            server_packets::sm_ids::NOT_ENOUGH_ITEMS_TO_LEARN_THE_SKILL
        )],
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
    let packets = drain(&mut rx);
    assert!(
        ids_after_opcode(&packets, server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&server_packets::sm_ids::S1_DISAPPEARED),
        "the disappear message for the consumed book"
    );
    assert_eq!(
        acquire_results(&packets),
        vec![(
            1003,
            1,
            true,
            server_packets::sm_ids::YOU_HAVE_LEARNED_THE_SKILL_S1
        )],
        "giveSkill's success result"
    );
}

/// An `<item id="a,b">` group is paid by whichever alternative the bag
/// covers — the first one held, in the listed order — and only that one is
/// taken.
#[test]
fn skill_acquire_pays_a_group_with_the_alternative_held() {
    use crate::data::skill_tree::SkillLearn;
    use model::inventory::Inventory;

    const OLD_TABLET: i32 = 90045;
    const NEW_TABLET: i32 = 98423;

    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    world.data.item_data = dist::items_owned();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    world.data.skill_trees.insert_for_test(
        0,
        SkillLearn {
            required_items: vec![vec![(OLD_TABLET, 5), (NEW_TABLET, 5)]],
            ..skill_learn(1003, 1, "Tablet Gated", 1, 0)
        },
    );
    load_skills(&mut world, &[1003]);
    let World { objects, data, .. } = &mut world;
    let inv = objects.get_component_mut::<Inventory>(&3001).unwrap();
    inv.add_item(&data.item_data, 9100, OLD_TABLET, 4);
    inv.add_item(&data.item_data, 9101, NEW_TABLET, 7);
    drain(&mut rx);

    handle_request_acquire_skill(
        &mut world,
        1,
        &acquire_skill_body(1003, 1, cp::combat::RequestAcquireSkill::CLASS),
    );
    let inv = world.objects.get_component::<Inventory>(&3001).unwrap();
    assert_eq!(
        inv.count_of(OLD_TABLET),
        4,
        "four old tablets do not cover five"
    );
    assert_eq!(inv.count_of(NEW_TABLET), 2, "the new ones pay");
    assert_eq!(
        world
            .objects
            .get_component::<SkillBook>(&3001)
            .unwrap()
            .0
            .get(&1003),
        Some(&1)
    );
}

/// `<preRequisiteSkill>`: an unmet one refuses with Java's message — the
/// Onyx Beast one for skill 617, the items one for any other.
#[test]
fn skill_acquire_checks_the_prerequisite_skills() {
    use crate::data::skill_tree::SkillLearn;

    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    world.data.skill_trees.insert_for_test(
        0,
        SkillLearn {
            pre_req_skills: vec![(617, 1)],
            ..skill_learn(1003, 1, "Needs Onyx", 1, 0)
        },
    );
    world.data.skill_trees.insert_for_test(
        0,
        SkillLearn {
            pre_req_skills: vec![(1003, 1)],
            ..skill_learn(1004, 1, "Needs 1003", 1, 0)
        },
    );
    load_skills(&mut world, &[1003, 1004]);
    drain(&mut rx);

    for id in [1003, 1004] {
        handle_request_acquire_skill(
            &mut world,
            1,
            &acquire_skill_body(id, 1, cp::combat::RequestAcquireSkill::CLASS),
        );
    }
    assert_eq!(
        acquire_results(&drain(&mut rx)),
        vec![
            (
                1003,
                1,
                false,
                server_packets::sm_ids::YOU_MUST_LEARN_THE_ONYX_BEAST_SKILL_BEFORE_YOU_CAN_LEARN_FURTHER_SKILLS
            ),
            (1004, 1, false, server_packets::sm_ids::NOT_ENOUGH_ITEMS_TO_LEARN_THE_SKILL),
        ]
    );
}

/// `ExAcquireSkillResult`s in `packets`: `(skill id, level, success, message)`
/// — the success byte is written inverted.
fn acquire_results(packets: &[Vec<u8>]) -> Vec<(i32, i32, bool, i16)> {
    packets
        .iter()
        .filter(|p| is_ex(p, server_packets::opcodes::EX_ACQUIRE_SKILL_RESULT))
        .map(|p| {
            (
                i32::from_le_bytes(p[3..7].try_into().unwrap()),
                i32::from_le_bytes(p[7..11].try_into().unwrap()),
                p[11] == 0,
                i32::from_le_bytes(p[12..16].try_into().unwrap()) as i16,
            )
        })
        .collect()
}

/// `AcquireSkillList`'s per-entry required-item block (Java writes
/// `getRequiredItems()` as `count` then `(int id, long count)` each) — it was a
/// hard-coded zero, so the client never showed the book beside the skill.
#[test]
fn acquire_skill_list_carries_the_required_book() {
    use crate::data::skill_tree::SkillLearn;

    const BOOK: i32 = 8618;

    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    let _rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    world.data.skill_trees.insert_for_test(
        0,
        SkillLearn {
            required_items: vec![vec![(BOOK, 2)]],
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

    let view = model::PlayerView::of_world(&world, 3001).expect("view");
    let skills = world.objects.get_component::<SkillBook>(&3001).unwrap();
    let pkt = crate::network::enter_world::acquire_skill_list(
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
    use crate::data::skill_tree::{DIVINE_INSPIRATION_SKILL_ID, SkillLearn};

    const BOOK: i32 = 8618;

    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    world.cfg.character.divine_inspiration_sp_book_needed = false;
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    world.objects.get_component_mut::<Player>(&3001).unwrap().sp = 500;
    world.data.skill_trees.insert_for_test(
        0,
        SkillLearn {
            required_items: vec![vec![(BOOK, 1)]],
            ..skill_learn(DIVINE_INSPIRATION_SKILL_ID, 1, "Divine Inspiration", 1, 100)
        },
    );
    // A second book-gated skill that is *not* Divine Inspiration — the waiver is
    // keyed to skill 1405, not to "has required items".
    world.data.skill_trees.insert_for_test(
        0,
        SkillLearn {
            required_items: vec![vec![(BOOK, 1)]],
            ..skill_learn(1003, 1, "Book Gated", 1, 100)
        },
    );
    load_skills(&mut world, &[DIVINE_INSPIRATION_SKILL_ID, 1003]);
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
        acquire_results(&drain(&mut rx)),
        vec![(
            1003,
            1,
            false,
            server_packets::sm_ids::NOT_ENOUGH_ITEMS_TO_LEARN_THE_SKILL
        )],
        "the waiver is keyed to skill 1405 alone"
    );
}

/// `RequestAcquireSkill` refuses a skill `SkillData` does not hold (Java's
/// null-skill check), so the fixtures load each one they learn.
fn load_skills(world: &mut World, ids: &[i32]) {
    for &id in ids {
        world.data.skill_data.insert_for_test(Skill {
            id,
            level: 1,
            ..Default::default()
        });
    }
}

/// A `ReplaceSkillBySkill` swap (Java `addReplacedSkill`) leaves the original
/// out of the book and the replacement in. Install one: tree skill 1003 is
/// learned at level 1 and replaced by 2003.
fn replaced_learner(world: &mut World) {
    use crate::model::components::skills::ReplacedSkills;
    world.objects.get_component_mut::<Player>(&3001).unwrap().sp = 500;
    for level in 1..=2 {
        world
            .data
            .skill_trees
            .insert_for_test(0, skill_learn(1003, level, "Swapped", 1, 100));
        for id in [1003, 2003] {
            world.data.skill_data.insert_for_test(Skill {
                id,
                level,
                ..Default::default()
            });
        }
    }
    world
        .objects
        .get_component_mut::<SkillBook>(&3001)
        .unwrap()
        .0
        .insert(2003, 1);
    let mut r = ReplacedSkills::default();
    r.replaced.insert(1003, 2003);
    r.original.insert(2003, 1003);
    world.objects.add_components(&3001, r);
}

/// `getAvailableSkills` measures a replaced skill by its replacement
/// (`getKnownSkill(getReplacementSkill(id))`), so the next level is offered,
/// and `AcquireSkillList` names it by the replacement id — not new, since the
/// replacement is known.
#[test]
fn a_replaced_skill_offers_its_next_level_under_the_replacement_id() {
    use crate::model::components::skills::ReplacedSkills;
    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    let _rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    replaced_learner(&mut world);

    let view = model::PlayerView::of_world(&world, 3001).expect("view");
    let pkt = crate::network::enter_world::acquire_skill_list(
        view.p,
        world.objects.get_component::<SkillBook>(&3001).unwrap(),
        world.objects.get_component::<ReplacedSkills>(&3001),
        &world.data,
        world.cfg.character.maximum_player_level,
    );

    assert_eq!(i16::from_le_bytes([pkt[1], pkt[2]]), 1, "one entry");
    assert_eq!(i32::from_le_bytes(pkt[3..7].try_into().unwrap()), 2003);
    assert_eq!(i32::from_le_bytes(pkt[7..11].try_into().unwrap()), 2);
    assert_eq!(pkt[21], 0, "the replacement is known, so it is not new");
}

/// `RequestAcquireSkill` on the replacement id learns the original's tree
/// entry and levels the replacement in the book; the original stays out.
#[test]
fn learning_a_replaced_skill_levels_the_replacement() {
    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    replaced_learner(&mut world);
    drain(&mut rx);

    handle_request_acquire_skill(
        &mut world,
        1,
        &acquire_skill_body(2003, 2, cp::combat::RequestAcquireSkill::CLASS),
    );

    let book = world.objects.get_component::<SkillBook>(&3001).unwrap();
    assert_eq!(book.0.get(&2003), Some(&2));
    assert!(
        !book.0.contains_key(&1003),
        "the original stays swapped out"
    );
    assert_eq!(
        world.objects.get_component::<Player>(&3001).unwrap().sp,
        400
    );
}

/// `RequestAcquireSkillInfo` (CLASS) answers `ExAcquireSkillInfo` for the
/// original's tree entry, written under the replacement id.
#[test]
fn class_skill_info_names_the_replacement() {
    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    replaced_learner(&mut world);
    drain(&mut rx);

    crate::game_loop::skills::handle_request_class_skill_info(&world, 1, 2003, 2);

    let pkts = drain(&mut rx);
    let pkt = pkts
        .iter()
        .find(|p| {
            p[0] == 0xFE
                && i16::from_le_bytes([p[1], p[2]])
                    == server_packets::opcodes::EX_ACQUIRE_SKILL_INFO
        })
        .expect("ExAcquireSkillInfo");
    // id, level, sp, h minLevel, h dualClassLevel, d items, d removes.
    assert_eq!(i32::from_le_bytes(pkt[3..7].try_into().unwrap()), 2003);
    assert_eq!(i32::from_le_bytes(pkt[7..11].try_into().unwrap()), 2);
    assert_eq!(i64::from_le_bytes(pkt[11..19].try_into().unwrap()), 100);
    assert_eq!(i16::from_le_bytes([pkt[19], pkt[20]]), 1);
    assert_eq!(pkt.len(), 31, "no items, no removes");

    // An id/level with no tree entry gets no answer.
    crate::game_loop::skills::handle_request_class_skill_info(&world, 1, 2003, 3);
    assert!(drain(&mut rx).is_empty());
}

/// `PlayableStat.addExp`: a level gain that brings a manual class-tree skill
/// within reach sends `ExNewSkillToLearnByLevelUp`; one that brings nothing
/// new (the entry is already known, or still above the level) sends none.
#[test]
fn a_level_up_with_a_new_skill_in_reach_says_so() {
    const P: i32 = 3001;
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, P, 0, 0);
    let class_id = world.objects.get_component::<Player>(&P).unwrap().class_id;
    world
        .data
        .skill_trees
        .insert_for_test(class_id, skill_learn(7001, 1, "Seventh", 7, 0));
    let hint = |rx: &mut UnboundedReceiver<bytes::Bytes>| {
        drain(rx)
            .iter()
            .filter(|p| p[0] == 0xFE && i16::from_le_bytes([p[1], p[2]]) == 0x100)
            .count()
    };
    let exp_to = |world: &mut World, level: i32| {
        let need = world.data.experience.exp_for_level(level)
            - world.objects.get_component::<Player>(&P).unwrap().exp;
        game_loop::death::add_exp_and_sp(world, P, need as f64, 0.0, false);
    };
    drain(&mut rx);

    exp_to(&mut world, 6);
    assert_eq!(hint(&mut rx), 0, "level 7 entry still out of reach");
    exp_to(&mut world, 7);
    assert_eq!(hint(&mut rx), 1, "now learnable");
    world
        .objects
        .get_component_mut::<SkillBook>(&P)
        .unwrap()
        .0
        .insert(7001, 1);
    exp_to(&mut world, 8);
    assert_eq!(hint(&mut rx), 0, "already known");
}

/// `PlayableStat.addLevel` checks the skills only for `!isGM()`: a GM that is
/// set to a lower level keeps every skill it has. Found by the parity recorder,
/// whose GM character came out of a 99 → 1 round trip with the same skills on
/// Java and with downgraded ones on the port.
#[test]
fn a_gm_keeps_its_skills_when_the_level_drops() {
    let mut data = GameData::for_test();
    data.player_templates =
        crate::data::PlayerTemplateData::from_vec(vec![human_fighter_template()]);
    data.skill_trees
        .insert_for_test(0, skill_learn(91, 1, "S1", 20, 100));
    data.skill_trees
        .insert_for_test(0, skill_learn(91, 2, "S2", 40, 200));
    data.admin = crate::data::AdminData::load_from(crate::data::DIST_GAME);
    let (link_tx, _l) = tokio::sync::mpsc::unbounded_channel();
    let (db_tx, _d) = tokio::sync::mpsc::unbounded_channel();
    let mut world = World::new(link_tx, 7, 3, 0, data, db_tx);
    world.cfg.character.decrease_skill_level = true;

    let mut chr = dummy_char(2001, "Gm");
    chr.level = 40;
    chr.skills = vec![(91, 2, 0)];
    let bundle = Player::from_char(&world.data, &chr);
    let (link_out, _r) = tokio::sync::mpsc::unbounded_channel();
    let s = get_test_session(1, link_out, bundle);
    let (_session, bundle) = s.into_ingame();
    bundle.spawn_into(&mut world);

    let level_of = |world: &World| {
        world
            .objects
            .get_component::<SkillBook>(&2001)
            .unwrap()
            .0
            .get(&91)
            .copied()
    };
    // A player at 30 is out of skill 91's second level.
    world
        .objects
        .get_component_mut::<Player>(&2001)
        .unwrap()
        .level = 30;
    death::check_player_skills(&mut world, 2001);
    assert_eq!(level_of(&world), Some(1), "a player is downgraded");

    // The same drop for a Master GM changes nothing.
    world
        .objects
        .get_component_mut::<SkillBook>(&2001)
        .unwrap()
        .0
        .insert(91, 2);
    {
        let p = world.objects.get_component_mut::<Player>(&2001).unwrap();
        p.access_level = 100;
    }
    death::check_player_skills(&mut world, 2001);
    assert_eq!(level_of(&world), Some(2), "a GM keeps level 2");
}
