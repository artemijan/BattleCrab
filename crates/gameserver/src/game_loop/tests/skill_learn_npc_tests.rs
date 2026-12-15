//! The trainer-taught skill trees on the real data: Trandon's subclass
//! certification skills, the Monk of Chaos's revelations, the fishing list,
//! and `RequestAcquireSkillInfo`.

use super::*;
use crate::game_loop::character::{certification, subclass};
use crate::game_loop::skills::acquire::handle_request_acquire_skill_info;
use crate::model::components::player::LastFolkNpc;

const PLAYER: i32 = 7601;
const SPOT: (i32, i32, i32) = (-114500, 255000, -1440);
const TRANDON: i32 = 33490;
const MONK_OF_CHAOS: i32 = 33880;

const HUMAN: i32 = 0;
const PHOENIX_KNIGHT: i32 = 90;
const SIGEL_PHOENIX_KNIGHT: i32 = 148;
const GLADIATOR: i32 = 2;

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
        game_loop::npc::spawn_npc_at(&mut world, npc_id, SPOT.0 + 50, SPOT.1, SPOT.2, 0).unwrap();
    world.objects.add_components(&PLAYER, LastFolkNpc(npc));
    (world, rx, npc)
}

fn event(world: &mut World, npc: i32, script: &str, event: &str) {
    handle_request_bypass_to_server(
        world,
        1,
        &bypass_body(&format!("npc_{npc}_Script {script} {event}")),
    );
}

fn learn(world: &mut World, id: i32, level: i32, kind: i32) {
    handle_request_acquire_skill(world, 1, &acquire_skill_body(id, level, kind));
}

fn knows(world: &World, id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<SkillBook>(&PLAYER)
        .unwrap()
        .0
        .get(&id)
        .copied()
}

fn player(world: &World) -> &Player {
    world.objects.get_component::<Player>(&PLAYER).unwrap()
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
    assert_eq!(knows(&world, SUB_PATK), None);

    subclass::set_active_class(&mut world, PLAYER, 0);
    drain(&mut rx);
    event(&mut world, trandon, "Trandon", "learnSubSkill");
    assert_eq!(skill_list_type(&mut rx), Some(6), "the SUBCLASS list");
    learn(&mut world, SUB_PATK, 1, 6);
    assert_eq!(knows(&world, SUB_PATK), Some(1));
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
        knows(&world, SUB_PATK),
        Some(1),
        "granted on the subclass too"
    );
    subclass::set_active_class(&mut world, PLAYER, 0);
    assert_eq!(knows(&world, SUB_PATK), Some(1));
    assert!(
        player(&world)
            .skills_by_index
            .values()
            .flatten()
            .all(|&(id, _, _)| id != SUB_PATK),
        "never banked"
    );

    // The reset: certificate gone, fee paid, skill and list gone.
    give_item(&mut world, PLAYER, 990_020, 57, 10_000_000);
    event(&mut world, trandon, "Trandon", "deleteSubSkill");
    assert_eq!(knows(&world, SUB_PATK), None);
    assert_eq!(item_count(&world, PLAYER, 57), 0);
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
    assert_eq!(knows(&world, UNBIND), Some(1));
    assert_eq!(knows(&world, PREVISION), Some(1));
    assert_eq!(knows(&world, DISPARITION), None, "two at most");
    assert_eq!(item_count(&world, PLAYER, CHAOS_POMANDER), 1);
    assert_eq!(
        game_loop::helpers::player_var_int(&world, PLAYER, "RevelationSkill1", 0),
        UNBIND
    );

    // F93: the dual class's revelations need the dual class.
    learn(&mut world, 1996, 1, 12);
    assert_eq!(knows(&world, 1996), None);

    give_item(&mut world, PLAYER, 990_031, 57, 100_000_000);
    event(&mut world, monk, "MonkOfChaos", "CancelRevelationSkills");
    assert_eq!(knows(&world, UNBIND), None);
    assert_eq!(knows(&world, PREVISION), None);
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
    assert_eq!(knows(&world, UNBIND), None);
    assert_eq!(item_count(&world, PLAYER, CHAOS_POMANDER), 1);
}

/// `RequestAcquireSkillInfo`: a class skill answers `ExAcquireSkillInfo`, a
/// trainer tree `AcquireSkillInfo` with its items.
#[test]
fn acquire_skill_info_answers_per_type() {
    let (mut world, mut rx, _trandon) = npc_world(85, PHOENIX_KNIGHT, TRANDON);
    drain(&mut rx);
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
}

/// A fisherman's `FishSkillList` sends the FISHING tree.
#[test]
fn fisherman_lists_the_fishing_skills() {
    let (mut world, mut rx, fisher) = npc_world(20, PHOENIX_KNIGHT, 31562);
    drain(&mut rx);
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body(&format!("npc_{fisher}_FishSkillList")),
    );
    assert_eq!(skill_list_type(&mut rx), Some(10));
}
