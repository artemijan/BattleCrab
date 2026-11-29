//! The Essence quest window engine: the `NewQuestData` start conditions,
//! `sendQuestList`, the `ExQuest*` sends from `QuestState`, and the
//! `clientpackets/quest` requests.

use super::*;
use crate::game_loop::quests::new_quest;
use crate::model::components::social::Quests;
use crate::model::quest::{cond_type, dialog_type, state};
use crate::model::skill::condition::SkillCondition;
use crate::model::skill::effects::SkillEffect;
use crate::network::server_packets::{opcodes, quest_sounds};

const PLAYER: i32 = 3001;
/// Sedrick's Best Pupil: Human fighters, no pre-quest, no start NPC.
const Q1: i32 = 10001;
/// Fighting Skill: after 10001, starts at teleport 485, pays 500 soulshots.
const Q2: i32 = 10002;
/// Strength of Spirit: after 10002, rewards level 5 and 2 SP.
const Q3: i32 = 10003;
const SOULSHOT: i32 = 91927;

/// The Q10002 shape every race tutorial quest shares, reduced to the engine
/// calls: ACCEPT starts, TELEPORT walks to the start location and offers the
/// accept dialog, PROGRESS fills the goal, COMPLETE pays and closes.
struct TestQuest {
    id: i32,
    name: &'static str,
}

impl quests::QuestScript for TestQuest {
    fn id(&self) -> i32 {
        self.id
    }
    fn name(&self) -> &'static str {
        self.name
    }
    fn html_dir(&self) -> &'static str {
        "quests/TestQuest"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn on_talk(&self, _ctx: &mut quests::QuestCtx) -> Option<String> {
        None
    }
    fn on_event(&self, ctx: &mut quests::QuestCtx, event: &str) -> Option<String> {
        match event {
            "ACCEPT" => {
                if ctx.can_start_quest() {
                    ctx.ensure_qs();
                    if !ctx.is_started() && !ctx.is_completed() {
                        ctx.start_quest();
                    }
                }
            }
            "TELEPORT" => {
                if !ctx.has_qs() && ctx.can_start_quest() {
                    ctx.ensure_qs();
                    let start = ctx.quest_data().unwrap().location.start_location_id;
                    let loc = ctx.teleport_list_location(start);
                    if ctx.teleport_to_quest_location(loc) {
                        ctx.set_cond_step(cond_type::ACT);
                        ctx.send_accept_dialog();
                    }
                }
            }
            "PROGRESS" => {
                let goal = ctx.quest_data().unwrap().goal.count;
                ctx.set_count(goal);
                ctx.set_cond_step(cond_type::DONE);
            }
            "COMPLETE" if ctx.is_cond(cond_type::DONE) && !ctx.is_completed() => {
                ctx.reward_player();
                ctx.exit_quest(false, true);
            }
            _ => {}
        }
        None
    }
}

fn registry(quests: &[(i32, &'static str)]) -> Arc<quests::QuestRegistry> {
    Arc::new(quests::QuestRegistry::new(
        quests
            .iter()
            .map(|&(id, name)| Arc::new(TestQuest { id, name }) as Arc<dyn quests::QuestScript>)
            .collect(),
    ))
}

fn all_three() -> Arc<quests::QuestRegistry> {
    registry(&[
        (Q1, "Q10001_SedricksBestPupil"),
        (Q2, "Q10002_FightingSkill"),
        (Q3, "Q10003_StrengthOfSpirit"),
    ])
}

fn world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db_rx, _link_rx) = quest_test_world();
    world.quests = all_three();
    world.data.new_quests =
        crate::data::new_quest_data::NewQuestData::load_from(crate::data::DIST_GAME, 100);
    let rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    set_level_class(&mut world, PLAYER, 1, 0);
    (world, rx)
}

fn quest_state(world: &World, name: &str) -> Option<crate::model::quest::QuestState> {
    world
        .objects
        .get_component::<Quests>(&PLAYER)
        .and_then(|q| q.0.get(name).cloned())
}

fn complete(world: &mut World, name: &str) {
    let quests = world.objects.get_component_mut::<Quests>(&PLAYER).unwrap();
    quests.0.entry(name.to_string()).or_default().state = state::COMPLETED;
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

/// `(id, count, state)` of every `ExQuestNotification`.
fn notifications(pkts: &[Vec<u8>]) -> Vec<(i32, i32, u8)> {
    pkts.iter()
        .filter(|p| is_ex(p, opcodes::EX_QUEST_NOTIFICATION))
        .map(|p| (ex_i32(p, 0), ex_i32(p, 4), p[11]))
        .collect()
}

/// The ids an `ExQuestAcceptableList` carries.
fn acceptable(pkt: &[u8]) -> Vec<i32> {
    (0..ex_i32(pkt, 0) as usize)
        .map(|i| ex_i32(pkt, 4 + 4 * i))
        .collect()
}

fn event(world: &mut World, quest_id: i32, name: &str) {
    let mut body = quest_id.to_le_bytes().to_vec();
    match name {
        "ACCEPT" => {
            body.push(1);
            new_quest::handle_quest_accept(world, 1, &body);
        }
        "TELEPORT" => new_quest::handle_quest_teleport(world, 1, &body),
        "COMPLETE" => new_quest::handle_quest_complete(world, 1, &body),
        _ => {
            let script = world.quests.by_id(quest_id).unwrap();
            quests::dispatch::process_quest_event(world, 1, PLAYER, 0, script.name(), name);
        }
    }
}

/// The class list gates every quest; a pre-quest gates only while it is
/// registered, and brings the level range with it.
#[test]
fn start_conditions_follow_new_quest_data() {
    let (mut world, _rx) = world();
    assert!(new_quest::can_start_quest(&world, PLAYER, Q1));
    assert!(
        !new_quest::can_start_quest(&world, PLAYER, Q2),
        "10001 not done"
    );

    complete(&mut world, "Q10001_SedricksBestPupil");
    assert!(new_quest::can_start_quest(&world, PLAYER, Q2));

    // A Human mystic is not on either list.
    set_level_class(&mut world, PLAYER, 1, 10);
    assert!(!new_quest::can_start_quest(&world, PLAYER, Q1));
    assert!(!new_quest::can_start_quest(&world, PLAYER, Q2));

    // Without 10001 registered, 10002 only checks the class.
    set_level_class(&mut world, PLAYER, 1, 0);
    world.quests = registry(&[(Q2, "Q10002_FightingSkill")]);
    world
        .objects
        .get_component_mut::<Quests>(&PLAYER)
        .unwrap()
        .0
        .clear();
    assert!(new_quest::can_start_quest(&world, PLAYER, Q2));
}

/// `sendQuestList`: the notification list, then the accept dialog for the
/// first quest in file order the player has no state for and can start.
#[test]
fn send_quest_list_offers_the_first_startable_quest() {
    let (mut world, mut rx) = world();
    drain(&mut rx);
    new_quest::send_quest_list(&world, PLAYER);
    let out = drain(&mut rx);
    assert!(is_ex(&out[0], opcodes::EX_QUEST_NOTIFICATION_ALL));
    assert_eq!(ex_i32(&out[0], 0), 0, "nothing active");
    assert_eq!(dialogs(&out), vec![(Q1, dialog_type::ACCEPT)]);

    complete(&mut world, "Q10001_SedricksBestPupil");
    new_quest::send_quest_list(&world, PLAYER);
    assert_eq!(dialogs(&drain(&mut rx)), vec![(Q2, dialog_type::ACCEPT)]);

    // A state of any kind takes the quest out of the running.
    world
        .objects
        .get_component_mut::<Quests>(&PLAYER)
        .unwrap()
        .0
        .insert("Q10002_FightingSkill".into(), Default::default());
    new_quest::send_quest_list(&world, PLAYER);
    assert!(dialogs(&drain(&mut rx)).is_empty());
}

/// ACCEPT: cond 1 sends the window refresh, then the accept sound and the
/// acceptable list, which no longer carries the quest. A declined dialog
/// does nothing.
#[test]
fn accept_starts_the_quest_with_the_essence_packets() {
    let (mut world, mut rx) = world();
    drain(&mut rx);
    let mut body = Q1.to_le_bytes().to_vec();
    body.push(0);
    new_quest::handle_quest_accept(&mut world, 1, &body);
    assert!(drain(&mut rx).is_empty());
    assert!(quest_state(&world, "Q10001_SedricksBestPupil").is_none());

    event(&mut world, Q1, "ACCEPT");
    let out = drain(&mut rx);
    let qs = quest_state(&world, "Q10001_SedricksBestPupil").unwrap();
    assert!(qs.is_started());
    assert_eq!((qs.cond(), qs.count()), (1, 0));
    assert!(
        out.iter().all(|p| p[0] != opcodes::QUEST_LIST),
        "no QuestList"
    );
    let ui = out
        .iter()
        .position(|p| is_ex(p, opcodes::EX_QUEST_UI))
        .unwrap();
    assert!(is_ex(&out[ui + 1], opcodes::EX_QUEST_NOTIFICATION));
    // Sent while still CREATED: count 0, state 0.
    assert_eq!(notifications(&out), vec![(Q1, 0, state::CREATED)]);
    assert_eq!(sound_names(&out), vec![quest_sounds::ACCEPT.to_string()]);
    let list = out.last().unwrap();
    assert!(is_ex(list, opcodes::EX_QUEST_ACCEPTABLE_LIST));
    assert!(acceptable(list).is_empty(), "10001 started, 10002 locked");
}

/// `setCount` refreshes the window with the item-get sound; reaching DONE
/// plays the middle sound.
#[test]
fn goal_progress_notifies_the_window() {
    let (mut world, mut rx) = world();
    event(&mut world, Q1, "ACCEPT");
    drain(&mut rx);
    event(&mut world, Q1, "PROGRESS");
    let out = drain(&mut rx);
    assert_eq!(
        notifications(&out),
        vec![(Q1, 1, state::STARTED), (Q1, 1, state::STARTED)]
    );
    assert_eq!(
        sound_names(&out),
        vec![
            quest_sounds::ITEMGET.to_string(),
            quest_sounds::MIDDLE.to_string()
        ]
    );
    assert!(
        quest_state(&world, "Q10001_SedricksBestPupil")
            .unwrap()
            .is_cond(cond_type::DONE)
    );
}

/// COMPLETE: the reward items, the climb to `rewardLevel` with a full heal,
/// the raw SP, then a completed notification with count 0.
#[test]
fn complete_rewards_and_closes_the_quest() {
    let (mut world, mut rx) = world();
    complete(&mut world, "Q10001_SedricksBestPupil");
    complete(&mut world, "Q10002_FightingSkill");
    event(&mut world, Q3, "ACCEPT");
    event(&mut world, Q3, "PROGRESS");
    drain(&mut rx);

    event(&mut world, Q3, "COMPLETE");
    let out = drain(&mut rx);
    assert!(
        quest_state(&world, "Q10003_StrengthOfSpirit")
            .unwrap()
            .is_completed()
    );
    assert_eq!(inventory::count_of(&world, PLAYER, SOULSHOT), 500);
    let p = world.objects.get_component::<Player>(&PLAYER).unwrap();
    assert_eq!(p.level, 5);
    assert_eq!(p.exp, world.data.experience.exp_for_level(5));
    assert_eq!(p.sp, 2);
    let v = world.objects.get_component::<Vitals>(&PLAYER).unwrap();
    assert_eq!(v.cur_hp, v.max_hp as f64, "full heal");
    assert_eq!(notifications(&out), vec![(Q3, 0, state::COMPLETED)]);
    assert_eq!(sound_names(&out).last().unwrap(), quest_sounds::FINISH);

    // Already completed: nothing more.
    event(&mut world, Q3, "COMPLETE");
    assert!(notifications(&drain(&mut rx)).is_empty());
}

/// The window's cancel drops an unfinished quest; the notification still
/// reads the old state object.
#[test]
fn cancel_forgets_an_unfinished_quest() {
    let (mut world, mut rx) = world();
    event(&mut world, Q1, "ACCEPT");
    event(&mut world, Q1, "PROGRESS");
    drain(&mut rx);

    new_quest::handle_quest_cancel(&mut world, 1, &Q1.to_le_bytes());
    let out = drain(&mut rx);
    assert!(quest_state(&world, "Q10001_SedricksBestPupil").is_none());
    assert_eq!(notifications(&out), vec![(Q1, 1, state::STARTED)]);
    assert!(is_ex(&out[out.len() - 2], opcodes::EX_QUEST_UI));
    assert!(is_ex(
        out.last().unwrap(),
        opcodes::EX_QUEST_NOTIFICATION_ALL
    ));

    complete(&mut world, "Q10001_SedricksBestPupil");
    new_quest::handle_quest_cancel(&mut world, 1, &Q1.to_le_bytes());
    assert!(drain(&mut rx).is_empty(), "a completed quest stays");
}

/// `RequestQuestAbort` answers `QuestList` for any existing state.
#[test]
fn quest_abort_answers_quest_list() {
    let (mut world, mut rx) = world();
    world
        .objects
        .get_component_mut::<Quests>(&PLAYER)
        .unwrap()
        .0
        .insert("Q10001_SedricksBestPupil".into(), Default::default());
    drain(&mut rx);
    quests::handle_request_quest_abort(&mut world, 1, &Q1.to_le_bytes());
    let out = drain(&mut rx);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0][0], opcodes::QUEST_LIST);
}

/// TELEPORT casts Teleport toward the start location; the accept dialog
/// follows 2 s later, and the window's buttons are ignored mid-cast.
#[test]
fn teleport_casts_toward_the_start_location() {
    let (mut world, mut rx) = world();
    let mut skill = passive_clan_test_skill(60018);
    skill.operate_type = OperateType::Active;
    skill.magic_type = 4;
    skill.hit_time = 4000;
    skill.conditions = vec![SkillCondition::CanEscape];
    skill.effects = vec![SkillEffect::TeleportToTeleportLocation];
    world.data.skill_data.insert_for_test(skill);
    world
        .objects
        .get_component_mut::<Vitals>(&PLAYER)
        .unwrap()
        .cur_hp = 100.0;
    complete(&mut world, "Q10001_SedricksBestPupil");
    event(&mut world, Q3, "ACCEPT");
    drain(&mut rx);
    complete(&mut world, "Q10002_FightingSkill");
    world
        .objects
        .get_component_mut::<Quests>(&PLAYER)
        .unwrap()
        .0
        .remove("Q10002_FightingSkill");

    event(&mut world, Q2, "TELEPORT");
    let tp = world
        .objects
        .get_component::<crate::model::components::player::TeleportState>(&PLAYER)
        .copied()
        .unwrap();
    let start = world.data.teleport_list.get(485).unwrap();
    assert!(start.locations.contains(&tp.location.unwrap()));
    assert!(crate::game_loop::space::teleport_list::is_casting_teleport_skill(&world, PLAYER));
    // CREATED: the ACT step does not stick.
    let qs = quest_state(&world, "Q10002_FightingSkill").unwrap();
    assert_eq!((qs.state, qs.cond()), (state::CREATED, 0));

    advance_ticks(&mut world, 19);
    assert!(dialogs(&drain(&mut rx)).is_empty());
    advance_ticks(&mut world, 1);
    assert_eq!(dialogs(&drain(&mut rx)), vec![(Q2, dialog_type::ACCEPT)]);
}

/// The complete button is dropped while the Teleport skill is being cast.
#[test]
fn complete_waits_for_the_teleport_cast() {
    let (mut world, mut rx) = world();
    event(&mut world, Q1, "ACCEPT");
    event(&mut world, Q1, "PROGRESS");
    let busy = crate::model::components::player::TeleportState {
        location: None,
        casting_skill_until_ms: commons::util::now_millis() + 60_000,
    };
    world.objects.add_components(&PLAYER, busy);
    drain(&mut rx);
    event(&mut world, Q1, "COMPLETE");
    assert!(
        quest_state(&world, "Q10001_SedricksBestPupil")
            .unwrap()
            .is_started()
    );

    world.objects.add_components(
        &PLAYER,
        crate::model::components::player::TeleportState::default(),
    );
    event(&mut world, Q1, "COMPLETE");
    assert!(
        quest_state(&world, "Q10001_SedricksBestPupil")
            .unwrap()
            .is_completed()
    );
}

/// A gained level sends the quest list while the tutorial is on.
#[test]
fn a_level_gained_sends_the_quest_list() {
    let (mut world, mut rx) = world();
    drain(&mut rx);
    crate::game_loop::death::add_exp(&mut world, PLAYER, 1500);
    let out = drain(&mut rx);
    assert!(
        out.iter()
            .any(|p| is_ex(p, opcodes::EX_QUEST_NOTIFICATION_ALL))
    );
    assert_eq!(dialogs(&out), vec![(Q1, dialog_type::ACCEPT)]);

    world.cfg.character.disable_tutorial = true;
    crate::game_loop::death::add_exp(&mut world, PLAYER, 1000);
    let out = drain(&mut rx);
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&PLAYER)
            .unwrap()
            .level,
        3
    );
    assert!(
        !out.iter()
            .any(|p| is_ex(p, opcodes::EX_QUEST_NOTIFICATION_ALL))
    );
}

/// A type 1 quest's start and end NPCs get its first talk.
#[test]
fn new_quest_data_registers_first_talk_npcs() {
    let mut registry = quests::QuestRegistry::new(vec![Arc::new(TestQuest {
        id: Q1,
        name: "Q10001_SedricksBestPupil",
    }) as Arc<dyn quests::QuestScript>]);
    registry.add_new_quest_hooks(&crate::data::new_quest_data::NewQuestData::load_from(
        crate::data::DIST_GAME,
        100,
    ));
    // 10001 has an end NPC only.
    assert_eq!(registry.first_talk_quests(30008).len(), 1);
    assert_eq!(
        registry.scripts_for_npc(30008),
        vec!["Q10001_SedricksBestPupil"]
    );
}
