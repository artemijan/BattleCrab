//! The trainer-taught skill trees on the real data: Trandon's subclass
//! certification skills, the Monk of Chaos's revelations, the Healer
//! Trainer's transfer skills, the fishing list, and `RequestAcquireSkillInfo`.

use super::*;
use crate::game_loop::character::{certification, subclass};
use crate::game_loop::skills::acquire::handle_request_acquire_skill_info;
use data::model::components::player::{LastFolkNpc, Shortcuts};
use data::model::shortcut::{Shortcut, ShortcutType};

const PLAYER: i32 = 7601;
const SPOT: (i32, i32, i32) = (-114500, 255000, -1440);
const TRANDON: i32 = 33490;
const MONK_OF_CHAOS: i32 = 33880;

const HUMAN: i32 = 0;
const PHOENIX_KNIGHT: i32 = 90;
const SIGEL_PHOENIX_KNIGHT: i32 = 148;
const GLADIATOR: i32 = 2;

const ADENA: i32 = 57;
const SUB_CERTIFICATE: i32 = 10280;
const SUB_PATK: i32 = 1956;
const CHAOS_POMANDER: i32 = 37374;
const UNBIND: i32 = 1904;
const PREVISION: i32 = 1907;
const DISPARITION: i32 = 1912;

fn npc_world(level: i32, class: i32, npc_id: i32) -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, ..) = quest_test_world();
    world.data = dist::game_data_owned();
    let rx = ingame_player(&mut world, 1, PLAYER, SPOT.0, SPOT.1, SPOT.2);
    set_level_race_class(&mut world, PLAYER, level, HUMAN, class);
    let npc =
        game_loop::npc::spawn::spawn_npc_at(&mut world, npc_id, SPOT.0 + 50, SPOT.1, SPOT.2, 0)
            .unwrap();
    world.objects.add_components(&PLAYER, LastFolkNpc(npc));
    (world, rx, npc)
}

fn learn(world: &mut World, id: i32, level: i32, kind: i32) {
    handle_request_acquire_skill(world, 1, &acquire_skill_body(id, level, kind));
}

/// The level of the skill in the book.
fn book_level(world: &World, id: i32) -> Option<i32> {
    world.comp::<SkillBook>(PLAYER).0.get(&id).copied()
}

/// The `ExAcquirableSkillListByClass` type on `rx`, if one went out.
fn skill_list_type(rx: &mut UnboundedReceiver<bytes::Bytes>) -> Option<i16> {
    drain(rx)
        .into_iter()
        .find(|p| {
            p[0] == server_packets::opcodes::EX
                && i16::from_le_bytes([p[1], p[2]])
                    == server_packets::opcodes::EX_ACQUIRABLE_SKILL_LIST_BY_CLASS
        })
        .map(|p| i16::from_le_bytes([p[3], p[4]]))
}

/// A subclass certified at 65 earns the certificate; on the base class it
/// buys a certification skill, which is kept off every saved book and comes
/// back from `SubSkillList` after a class switch; Trandon's reset takes it.
#[test]
fn trandon_certifies_and_the_certification_skill_follows_the_list() {
    let (mut world, mut rx, trandon) = npc_world(85, PHOENIX_KNIGHT, TRANDON);
    subclass::add_subclass_at(&mut world, PLAYER, GLADIATOR, 1, false).unwrap();
    subclass::set_active_class(&mut world, PLAYER, 1);
    set_level(&mut world, PLAYER, 65);

    event(&mut world, trandon, "Trandon", "giveSubCertify 0");
    assert_eq!(item_count(&world, PLAYER, SUB_CERTIFICATE), 1);
    assert_eq!(
        game_loop::helpers::player_var(&world, PLAYER, "SubSkill-1-65"),
        Some("true")
    );
    event(&mut world, trandon, "Trandon", "giveSubCertify 0");
    assert_eq!(
        item_count(&world, PLAYER, SUB_CERTIFICATE),
        1,
        "once per level"
    );

    // On the subclass: no list, and a forged learn is refused.
    learn(&mut world, SUB_PATK, 1, 6);
    assert_eq!(book_level(&world, SUB_PATK), None);

    subclass::set_active_class(&mut world, PLAYER, 0);
    drain(&mut rx);
    event(&mut world, trandon, "Trandon", "learnSubSkill");
    assert_eq!(skill_list_type(&mut rx), Some(6), "the SUBCLASS list");
    learn(&mut world, SUB_PATK, 1, 6);
    assert_eq!(book_level(&world, SUB_PATK), Some(1));
    assert_eq!(
        item_count(&world, PLAYER, SUB_CERTIFICATE),
        0,
        "the certificate is spent"
    );
    assert_eq!(
        certification::skill_list(&world, PLAYER, certification::SUB_SKILL_LIST),
        vec![(SUB_PATK, 1)]
    );

    // Not a stored row: the save leaves it out.
    let save = build_save_data(&world, PLAYER).unwrap();
    assert!(save.skills.iter().all(|&(id, _, _)| id != SUB_PATK));

    // Through a switch and back it comes from the list again.
    subclass::set_active_class(&mut world, PLAYER, 1);
    assert_eq!(
        book_level(&world, SUB_PATK),
        Some(1),
        "granted on the subclass too"
    );
    subclass::set_active_class(&mut world, PLAYER, 0);
    assert_eq!(book_level(&world, SUB_PATK), Some(1));
    assert!(
        player(&world, PLAYER)
            .skills_by_index
            .values()
            .flatten()
            .all(|&(id, _, _)| id != SUB_PATK),
        "never banked"
    );

    // The reset: fee paid, list and skill gone, whatever its level in the book
    // (the list names level 1), and its shortcut with it.
    teach_with_shortcuts(&mut world, PLAYER, &[(SUB_PATK, 2)]);
    give_item(&mut world, PLAYER, 990_020, ADENA, 10_000_000);
    event(&mut world, trandon, "Trandon", "deleteSubSkill");
    assert_eq!(book_level(&world, SUB_PATK), None);
    assert!(player_shortcuts(&world, PLAYER).is_empty());
    assert_eq!(item_count(&world, PLAYER, ADENA), 0);
    assert!(certification::skill_list(&world, PLAYER, certification::SUB_SKILL_LIST).is_empty());
    assert_eq!(
        game_loop::helpers::player_var(&world, PLAYER, "SubSkill-1-65"),
        None
    );
}

/// Two revelations per class, each for a Chaos Pomander; the Monk of Chaos
/// cancels them for 100M and hands the pomanders back.
#[test]
fn revelations_learn_two_and_cancel_for_the_fee() {
    let (mut world, mut rx, monk) = npc_world(85, SIGEL_PHOENIX_KNIGHT, MONK_OF_CHAOS);
    give_item(&mut world, PLAYER, 990_030, CHAOS_POMANDER, 3);
    drain(&mut rx);
    event(&mut world, monk, "MonkOfChaos", "LearnRevelationSkills");
    assert_eq!(skill_list_type(&mut rx), Some(11), "the REVELATION list");

    learn(&mut world, UNBIND, 1, 11);
    learn(&mut world, PREVISION, 1, 11);
    learn(&mut world, DISPARITION, 1, 11);
    assert_eq!(book_level(&world, UNBIND), Some(1));
    assert_eq!(book_level(&world, PREVISION), Some(1));
    assert_eq!(book_level(&world, DISPARITION), None, "two at most");
    assert_eq!(item_count(&world, PLAYER, CHAOS_POMANDER), 1);
    assert_eq!(
        game_loop::helpers::player_var_int(&world, PLAYER, "RevelationSkill1", 0),
        UNBIND
    );

    // F93: the dual class's revelations need the dual class.
    learn(&mut world, 1996, 1, 12);
    assert_eq!(book_level(&world, 1996), None);

    // The cancel is `removeSkill`: the shortcuts go too.
    teach_with_shortcuts(&mut world, PLAYER, &[(UNBIND, 1), (PREVISION, 1)]);
    give_item(&mut world, PLAYER, 990_031, ADENA, 100_000_000);
    event(&mut world, monk, "MonkOfChaos", "CancelRevelationSkills");
    assert_eq!(book_level(&world, UNBIND), None);
    assert_eq!(book_level(&world, PREVISION), None);
    assert!(player_shortcuts(&world, PLAYER).is_empty());
    assert_eq!(
        item_count(&world, PLAYER, CHAOS_POMANDER),
        3,
        "one back per skill"
    );
    assert_eq!(
        game_loop::helpers::player_var(&world, PLAYER, "RevelationSkill1"),
        None
    );
}

/// An unawakened player is turned away by the monk and by the packet.
#[test]
fn revelations_need_an_awakened_85() {
    let (mut world, mut rx, monk) = npc_world(85, PHOENIX_KNIGHT, MONK_OF_CHAOS);
    give_item(&mut world, PLAYER, 990_032, CHAOS_POMANDER, 1);
    event(&mut world, monk, "MonkOfChaos", "LearnRevelationSkills");
    assert_eq!(
        served_html(&mut rx).as_deref(),
        Some(
            dist_page(
                "data/scripts/ai/areas/TalkingIsland/MonkOfChaos/no-learn.html",
                monk
            )
            .as_str()
        )
    );
    learn(&mut world, UNBIND, 1, 11);
    assert_eq!(book_level(&world, UNBIND), None);
    assert_eq!(item_count(&world, PLAYER, CHAOS_POMANDER), 1);
}

/// `RequestAcquireSkillInfo`: a class skill answers `ExAcquireSkillInfo`, a
/// trainer tree `AcquireSkillInfo` with its items. Away from any trainer only
/// the class skill is still answered.
#[test]
fn acquire_skill_info_answers_per_type() {
    let (mut world, mut rx, _trandon) = npc_world(85, PHOENIX_KNIGHT, TRANDON);
    // Any skill of the class tree, and what its packet opens with.
    let (class_skill, class_level, class_info) = world
        .data
        .skill_trees
        .complete_entries(PHOENIX_KNIGHT)
        .into_iter()
        .find(|s| {
            world
                .data
                .skill_data
                .get(s.skill_id, s.skill_level)
                .is_some()
        })
        .map(|s| {
            let mut head = vec![server_packets::opcodes::EX];
            head.extend(server_packets::opcodes::EX_ACQUIRE_SKILL_INFO.to_le_bytes());
            head.extend(s.skill_id.to_le_bytes());
            head.extend(s.skill_level.to_le_bytes());
            head.extend(s.level_up_sp.to_le_bytes());
            (s.skill_id, s.skill_level, head)
        })
        .expect("the class learns something");
    drain(&mut rx);
    handle_request_acquire_skill_info(&world, 1, class_skill, class_level, 0);
    let out = drain(&mut rx);
    assert_eq!(out.len(), 1);
    assert!(out[0].starts_with(&class_info), "ExAcquireSkillInfo");

    handle_request_acquire_skill_info(&world, 1, SUB_PATK, 1, 6);
    let out = drain(&mut rx);
    let info = out
        .iter()
        .find(|p| p[0] == server_packets::opcodes::ACQUIRE_SKILL_INFO)
        .expect("AcquireSkillInfo");
    // id, level, sp (8), type, one requirement: (99, certificate, 1, 50).
    assert_eq!(i32::from_le_bytes(info[1..5].try_into().unwrap()), SUB_PATK);
    assert_eq!(i32::from_le_bytes(info[17..21].try_into().unwrap()), 6);
    assert_eq!(i32::from_le_bytes(info[21..25].try_into().unwrap()), 1);
    assert_eq!(
        i32::from_le_bytes(info[29..33].try_into().unwrap()),
        SUB_CERTIFICATE
    );

    // Away from any trainer, only CLASS answers.
    world.objects.remove_component::<LastFolkNpc>(&PLAYER);
    handle_request_acquire_skill_info(&world, 1, SUB_PATK, 1, 6);
    assert!(drain(&mut rx).is_empty());
    handle_request_acquire_skill_info(&world, 1, class_skill, class_level, 0);
    let out = drain(&mut rx);
    assert_eq!(out.len(), 1);
    assert!(out[0].starts_with(&class_info), "CLASS needs no trainer");
}

/// A fisherman's `FishSkillList` sends the FISHING tree.
#[test]
fn fisherman_lists_the_fishing_skills() {
    let (mut world, mut rx, fisher) = npc_world(20, PHOENIX_KNIGHT, 31562);
    drain(&mut rx);
    bypass(&mut world, 1, &format!("npc_{fisher}_FishSkillList"));
    assert_eq!(skill_list_type(&mut rx), Some(10));
}

const AGGRESSION_AURA: i32 = 18;
const SUPERIOR_AGGRESSION_AURA: i32 = 10027;
const SHIELD_CHARGE: i32 = 10008;

/// An awakened Sigel Phoenix Knight with SP to spend, next to Trandon.
fn sigel_world(level: i32) -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, rx, npc) = npc_world(level, SIGEL_PHOENIX_KNIGHT, TRANDON);
    world.player_mut(PLAYER).sp = 1_000_000;
    (world, rx, npc)
}

fn teach(world: &mut World, id: i32, level: i32) {
    world.comp_mut::<SkillBook>(PLAYER).0.insert(id, level);
}

/// `skills` in the player's book, each with a shortcut on the panel.
pub(super) fn teach_with_shortcuts(world: &mut World, player: i32, skills: &[(i32, i32)]) {
    let mut panel = Shortcuts::default();
    for (slot, &(id, level)) in skills.iter().enumerate() {
        world.comp_mut::<SkillBook>(player).0.insert(id, level);
        let sc = Shortcut {
            slot: slot as i32,
            page: 0,
            kind: ShortcutType::Skill,
            id,
            level,
            sub_level: 0,
            character_type: 1,
            shared_reuse_group: -1,
        };
        panel.0.insert(sc.client_slot(), sc);
    }
    world.objects.add_components(&player, panel);
}

/// The Healer Trainer's cleanse takes a transfer skill off as `removeSkill`
/// does: its shortcut goes too, its book refunded once.
#[test]
fn healer_cleanse_removes_the_transfer_skill_and_its_shortcut() {
    const CARDINAL: i32 = 97;
    const BLESSED_BLOOD: i32 = 1531;
    const CARDINAL_BOOK: i32 = 15307;
    let (mut world, _rx, trainer) = npc_world(85, CARDINAL, 30022);
    teach_with_shortcuts(&mut world, PLAYER, &[(BLESSED_BLOOD, 7)]);
    give_item(&mut world, PLAYER, 990_100, ADENA, 10_000_000);

    event(&mut world, trainer, "HealerTrainer", "SkillTransferCleanse");

    assert_eq!(book_level(&world, BLESSED_BLOOD), None);
    assert!(player_shortcuts(&world, PLAYER).is_empty());
    assert_eq!(item_count(&world, PLAYER, CARDINAL_BOOK), 1, "refunded");
    assert_eq!(item_count(&world, PLAYER, ADENA), 0, "the fee");
}

/// A learn with `<removeSkill>` takes the old skill out as `removeSkill`
/// does, its shortcut with it, and the `SkillList` that follows closes with
/// the learned id.
#[test]
fn a_learn_removes_the_replaced_skill_and_its_shortcut() {
    let (mut world, mut rx, _npc) = sigel_world(85);
    teach_with_shortcuts(&mut world, PLAYER, &[(AGGRESSION_AURA, 1)]);
    drain(&mut rx);

    learn(&mut world, SUPERIOR_AGGRESSION_AURA, 1, 0);

    assert_eq!(book_level(&world, SUPERIOR_AGGRESSION_AURA), Some(1));
    assert_eq!(book_level(&world, AGGRESSION_AURA), None);
    assert!(
        player_shortcuts(&world, PLAYER).is_empty(),
        "the old skill's shortcut is deleted"
    );
    let out = drain(&mut rx);
    let list = out.iter().find(|p| p[0] == 0x5F).expect("SkillList");
    assert_eq!(
        list[list.len() - 4..],
        SUPERIOR_AGGRESSION_AURA.to_le_bytes(),
        "lastLearnedSkillId"
    );
}

/// `getSkill(id, level, existingSubLevel)`: the next level of an enchanted
/// skill is learned only where that level has the same enchant.
#[test]
fn an_enchanted_skill_needs_its_enchant_at_the_next_level() {
    use data::model::components::skills::SkillEnchants;

    let (mut world, _rx, _npc) = sigel_world(86);
    teach(&mut world, SHIELD_CHARGE, 1);
    world.objects.add_components(
        &PLAYER,
        SkillEnchants(rustc_hash::FxHashMap::from_iter([(SHIELD_CHARGE, 1001)])),
    );
    learn(&mut world, SHIELD_CHARGE, 2, 0);
    assert_eq!(
        book_level(&world, SHIELD_CHARGE),
        Some(1),
        "level 2 has no +1 variant"
    );

    world
        .objects
        .add_components(&PLAYER, SkillEnchants::default());
    learn(&mut world, SHIELD_CHARGE, 2, 0);
    assert_eq!(book_level(&world, SHIELD_CHARGE), Some(2));
}

/// `Folk.showSkillList` leaves out a skill a `ReplaceSkillBySkill` swapped
/// out (`hasReplacedSkill`).
#[test]
fn the_trainer_list_skips_a_replaced_skill() {
    use data::model::components::skills::ReplacedSkills;

    let (mut world, mut rx, npc) = sigel_world(85);
    let offered = |world: &World, rx: &mut UnboundedReceiver<bytes::Bytes>| -> Vec<i32> {
        game_loop::skills::acquire::show_skill_list(world, PLAYER, npc);
        let list = drain(rx)
            .into_iter()
            .find(|p| {
                p[0] == server_packets::opcodes::EX
                    && i16::from_le_bytes([p[1], p[2]])
                        == server_packets::opcodes::EX_ACQUIRABLE_SKILL_LIST_BY_CLASS
            })
            .expect("the CLASS list");
        // Header: opcode, ex opcode, type, count; then 18 bytes a row.
        list[7..]
            .chunks(18)
            .map(|row| i32::from_le_bytes([row[0], row[1], row[2], row[3]]))
            .collect()
    };
    drain(&mut rx);
    assert!(offered(&world, &mut rx).contains(&SUPERIOR_AGGRESSION_AURA));

    let mut replaced = ReplacedSkills::default();
    replaced.replaced.insert(SUPERIOR_AGGRESSION_AURA, 1);
    world.objects.add_components(&PLAYER, replaced);
    let ids = offered(&world, &mut rx);
    assert!(!ids.is_empty());
    assert!(!ids.contains(&SUPERIOR_AGGRESSION_AURA));
}

/// `rewardSkills` hands out the race tree from its `getLevel` (85), awakened
/// or not.
#[test]
fn reward_skills_grants_the_race_tree_from_85() {
    const AIM: i32 = 1901;
    const MENTAL_FORTRESS: i32 = 1902;

    let (mut world, _rx, _npc) = npc_world(84, PHOENIX_KNIGHT, TRANDON);
    crate::game_loop::death::reward_skills(&mut world, PLAYER);
    assert_eq!(book_level(&world, AIM), None, "not before 85");

    world.player_mut(PLAYER).level = 85;
    crate::game_loop::death::reward_skills(&mut world, PLAYER);
    assert_eq!(book_level(&world, AIM), Some(1));
    assert_eq!(book_level(&world, MENTAL_FORTRESS), Some(1));
}
