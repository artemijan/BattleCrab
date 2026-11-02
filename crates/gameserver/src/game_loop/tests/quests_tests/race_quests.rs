//! The Essence race lines (Q10001–Q10164) on the real registry and data.

use super::*;
use crate::game_loop::quests::{dispatch, new_quest};
use crate::model::components::social::Quests;
use crate::model::quest::{cond_type, dialog_type, state};
use crate::network::server_packets::{opcodes, quest_sounds};

const PLAYER: i32 = 3001;
/// Grand Master Roien: the Human fighter line's NPC.
const ROIEN: i32 = 30008;
const ROIEN_OID: i32 = 0x7100_0001;
const MOB_OID: i32 = 0x7100_0002;

fn world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db_rx, _link_rx) = quest_test_world();
    world.data.new_quests =
        crate::data::new_quest_data::NewQuestData::load_from(crate::data::DIST_GAME, 100);
    world.data.categories = crate::data::CategoryData::load_from(crate::data::DIST_GAME);
    let mut registry = crate::scripts::build_registry();
    registry.add_new_quest_hooks(&world.data.new_quests);
    world.quests = Arc::new(registry);
    for item_id in [91912, 91927, 98464, 105436] {
        world
            .data
            .item_data
            .insert_for_test(crate::data::item_data::template::ItemTemplate {
                item_id,
                kind: crate::data::item_data::kinds::ItemKind::Etc,
                is_stackable: true,
                ..crate::data::item_data::template::ItemTemplate::for_test()
            });
    }
    let rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    set_level_class(&mut world, PLAYER, 1, 0);
    add_test_npc(&mut world, ROIEN_OID, ROIEN, "Folk", 5, 100, 0, 0);
    (world, rx)
}

fn qs(world: &World, name: &str) -> Option<crate::model::quest::QuestState> {
    world
        .objects
        .get_component::<Quests>(&PLAYER)
        .and_then(|q| q.0.get(name).cloned())
}

fn set_state(world: &mut World, name: &str, s: u8, cond: i32) {
    let quests = world.objects.get_component_mut::<Quests>(&PLAYER).unwrap();
    let qs = quests.0.entry(name.to_string()).or_default();
    qs.state = s;
    qs.vars.insert("cond".into(), cond.to_string());
}

fn ex_i32(pkt: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(pkt[3 + at..7 + at].try_into().unwrap())
}

fn dialogs(pkts: &[Vec<u8>]) -> Vec<(i32, i32)> {
    pkts.iter()
        .filter(|p| is_ex(p, opcodes::EX_QUEST_DIALOG))
        .map(|p| (ex_i32(p, 0), ex_i32(p, 4)))
        .collect()
}

fn event(world: &mut World, quest_id: i32, name: &str) {
    let script = world.quests.by_id(quest_id).unwrap();
    dispatch::process_quest_event(world, 1, PLAYER, 0, script.name(), name);
}

fn first_talk(world: &mut World) {
    assert!(dispatch::notify_first_talk(
        world, 1, PLAYER, ROIEN_OID, ROIEN
    ));
}

fn kill(world: &mut World, npc_id: i32) {
    dispatch::notify_kill(world, PLAYER, MOB_OID, npc_id, false);
}

#[test]
fn every_race_line_quest_is_registered() {
    let (world, _rx) = world();
    for id in 10001..=10164 {
        assert!(world.quests.by_id(id).is_some(), "{id}");
    }
    let roien = world.quests.first_talk_quests(ROIEN);
    assert!(roien.iter().any(|s| s.id() == 10001));
    assert!(roien.iter().any(|s| s.id() == 10010));
}

/// Q10001: the login voice, the talk goal at Roien, then the next quest's
/// accept dialog.
#[test]
fn sedricks_best_pupil_is_a_talk_goal() {
    let (mut world, mut rx) = world();
    drain(&mut rx);
    dispatch::notify_login(&mut world, 1, PLAYER);
    assert!(sound_names(&drain(&mut rx)).contains(&"tutorial_voice_001a_A".to_string()));

    event(&mut world, 10001, "ACCEPT");
    drain(&mut rx);
    first_talk(&mut world);
    let out = drain(&mut rx);
    assert_eq!(dialogs(&out), vec![(10001, dialog_type::END)]);
    let q = qs(&world, "Q10001_SedricksBestPupil").unwrap();
    assert_eq!((q.cond(), q.count()), (cond_type::DONE, 1));

    event(&mut world, 10001, "COMPLETE");
    let out = drain(&mut rx);
    assert!(
        qs(&world, "Q10001_SedricksBestPupil")
            .unwrap()
            .is_completed()
    );
    assert_eq!(dialogs(&out), vec![(10002, dialog_type::ACCEPT)]);

    // Completed: no voice at the next login.
    dispatch::notify_login(&mut world, 1, PLAYER);
    assert!(
        !sound_names(&drain(&mut rx))
            .iter()
            .any(|s| s.starts_with("tutorial_voice"))
    );
}

/// Q10002: one Gremlin finishes it; the reward and the next offer follow
/// the exit.
#[test]
fn fighting_skill_is_an_instant_kill_goal() {
    let (mut world, mut rx) = world();
    set_state(&mut world, "Q10001_SedricksBestPupil", state::COMPLETED, 0);
    event(&mut world, 10002, "ACCEPT");
    drain(&mut rx);

    kill(&mut world, 20001);
    let q = qs(&world, "Q10002_FightingSkill").unwrap();
    assert_eq!((q.cond(), q.count()), (cond_type::DONE, 1));
    drain(&mut rx);

    first_talk(&mut world);
    assert_eq!(dialogs(&drain(&mut rx)), vec![(10002, dialog_type::END)]);

    event(&mut world, 10002, "COMPLETE");
    let out = drain(&mut rx);
    assert_eq!(inventory::count_of(&world, PLAYER, 91927), 500);
    assert_eq!(dialogs(&out), vec![(10003, dialog_type::ACCEPT)]);
}

/// Q10004: three kills, one Herb Root each, then DONE. The goal item is
/// taken at the exit.
#[test]
fn learning_auto_hunt_counts_goal_items() {
    let (mut world, mut rx) = world();
    for name in [
        "Q10001_SedricksBestPupil",
        "Q10002_FightingSkill",
        "Q10003_StrengthOfSpirit",
    ] {
        set_state(&mut world, name, state::COMPLETED, 0);
    }
    world.cfg.character.teleport_while_player_in_combat = true;
    event(&mut world, 10004, "ACCEPT");
    drain(&mut rx);
    for n in 1..=3 {
        kill(&mut world, 20120);
        assert_eq!(inventory::count_of(&world, PLAYER, 98464), n);
        assert_eq!(
            qs(&world, "Q10004_LearningAutoHunt").unwrap().count(),
            n as i32
        );
    }
    assert!(
        qs(&world, "Q10004_LearningAutoHunt")
            .unwrap()
            .is_cond(cond_type::DONE)
    );
    // Past the goal: no fourth root.
    kill(&mut world, 20120);
    assert_eq!(inventory::count_of(&world, PLAYER, 98464), 3);

    drain(&mut rx);
    event(&mut world, 10004, "COMPLETE");
    assert_eq!(inventory::count_of(&world, PLAYER, 98464), 0);
    assert_eq!(inventory::count_of(&world, PLAYER, 91912), 100);
    // Q10004 offers Q10005 inside the DONE branch.
    assert_eq!(dialogs(&drain(&mut rx)), vec![(10005, dialog_type::ACCEPT)]);
}

/// Q10007 offers the next quest on every COMPLETE, done or not.
#[test]
fn time_to_think_about_weapons_offers_the_next_quest_always() {
    let (mut world, mut rx) = world();
    set_state(
        &mut world,
        "Q10007_TimeToThinkAboutWeapons",
        state::STARTED,
        cond_type::STARTED,
    );
    drain(&mut rx);
    event(&mut world, 10007, "COMPLETE");
    assert_eq!(dialogs(&drain(&mut rx)), vec![(10008, dialog_type::ACCEPT)]);
    assert!(
        qs(&world, "Q10007_TimeToThinkAboutWeapons")
            .unwrap()
            .is_started()
    );
}

/// Q10010: a level change offers it; accepting any quest finishes it; the
/// login check needs the second class group.
#[test]
fn time_to_change_class_listens_to_global_events() {
    let (mut world, mut rx) = world();
    for id in 10001..=10009 {
        let name = world.quests.by_id(id).unwrap().name();
        set_state(&mut world, name, state::COMPLETED, 0);
    }
    drain(&mut rx);
    dispatch::notify_level_changed(&mut world, PLAYER, 1, 2);
    assert_eq!(dialogs(&drain(&mut rx)), vec![(10010, dialog_type::ACCEPT)]);

    // Its own accept fires `ON_PLAYER_QUEST_ACCEPT`, which finishes it.
    event(&mut world, 10010, "ACCEPT");
    let q = qs(&world, "Q10010_TimeToChangeClass").unwrap();
    assert!(q.is_started());
    assert!(q.is_cond(cond_type::DONE));

    // The profession change test is `classId > FIGHTER`: count to the goal.
    set_level_class(&mut world, PLAYER, 20, 1);
    dispatch::notify_profession_change(&mut world, PLAYER);
    assert_eq!(qs(&world, "Q10010_TimeToChangeClass").unwrap().count(), 1);
}

/// Q10023 offers whichever of 10024 / 10025 the class can start.
#[test]
fn under_the_mother_tree_offers_the_startable_branch() {
    let (mut world, mut rx) = world();
    set_level_class(&mut world, PLAYER, 1, 25); // Elven Mystic
    set_state(
        &mut world,
        "Q10023_UnderTheMotherTree",
        state::STARTED,
        cond_type::DONE,
    );
    drain(&mut rx);
    event(&mut world, 10023, "COMPLETE");
    let out = drain(&mut rx);
    let offered: Vec<i32> = dialogs(&out).into_iter().map(|(id, _)| id).collect();
    let expect = if new_quest::can_start_quest(&world, PLAYER, 10024) {
        10024
    } else {
        10025
    };
    assert_eq!(offered, vec![expect]);
}

/// Q10162 starts itself when the Broken Sword's Spirit arrives.
#[test]
fn new_edge_starts_on_its_item() {
    let (mut world, mut rx) = world();
    set_level_class(&mut world, PLAYER, 20, 260);
    set_state(
        &mut world,
        "Q10161_SamuraisDetermination",
        state::COMPLETED,
        0,
    );
    drain(&mut rx);
    inventory::add_inventory_item_tracked(&mut world, PLAYER, 105436, 1);
    let out = drain(&mut rx);
    assert_eq!(dialogs(&out), vec![(10162, dialog_type::START)]);
    assert!(
        qs(&world, "Q10162_NewEdgeInSamuraiMastery")
            .unwrap()
            .is_started()
    );
    assert!(sound_names(&out).contains(&quest_sounds::ACCEPT.to_string()));
}
