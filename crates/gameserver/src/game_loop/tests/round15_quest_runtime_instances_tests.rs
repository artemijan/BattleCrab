//! Round 15, core-model batch 16: quest runtime, instances, variables —
//! `QuestState`'s `cond`/state/exit/memo writes, `TimerExecutor` holders over
//! a logout, `Instance.openCloseDoor` and the spawn groups' names, and
//! `LongTimeEvent`'s lenient dates.

use super::*;

use crate::data::door_data::{DoorOpenMethod, DoorTemplate};
use crate::data::instance_data::{
    EnterType, ExitType, InstanceTemplate, SpawnGroup, TemplateDoor, TemplateSpawn,
};
use crate::game_loop::events::long_time_event as lte;
use crate::game_loop::quests;
use crate::game_loop::space::instances;
use crate::model::components::space::InstanceId;
use crate::network::server_packets::opcodes;

const CID: u32 = 1;
const PLAYER: i32 = 15_001;
const QUEST: i32 = 10_999;
const SCRIPT: &str = "R15Probe";

/// A quest with an id and one NPC log line, and nothing else.
struct Probe;

impl quests::QuestScript for Probe {
    fn id(&self) -> i32 {
        QUEST
    }
    fn name(&self) -> &'static str {
        SCRIPT
    }
    fn html_dir(&self) -> &'static str {
        ""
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
    fn npc_log_list(&self, _ctx: &mut quests::QuestCtx) -> Vec<(i32, bool, i32)> {
        vec![(20_001, false, 3)]
    }
}

fn probe_world() -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    Arc<dyn quests::QuestScript>,
) {
    let (mut world, _db, _link) = quest_test_world();
    let script: Arc<dyn quests::QuestScript> = Arc::new(Probe);
    world.quests = Arc::new(quests::QuestRegistry::new(vec![script.clone()]));
    let rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    (world, rx, script)
}

/// The quest packets in `out`, by name, in order.
fn quest_packets(out: &[Vec<u8>]) -> Vec<&'static str> {
    out.iter()
        .filter_map(|p| match p[0] {
            opcodes::QUEST_LIST => Some("QuestList"),
            opcodes::PLAY_SOUND => Some("PlaySound"),
            _ if is_ex(p, opcodes::EX_QUEST_NPC_LOG_LIST) => Some("NpcLog"),
            _ if is_ex(p, opcodes::EX_SHOW_QUEST_MARK) => Some("Mark"),
            _ => None,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// QuestState
// ---------------------------------------------------------------------------

/// `startQuest`: the `cond` write (QuestList, the mark at `getCond()` 0 and
/// the log list), then the state (QuestList), the accept sound and the log
/// list again, as Java sends them.
#[test]
fn start_quest_sends_what_java_sends() {
    let (mut world, mut rx, script) = probe_world();
    drain(&mut rx);
    let mut ctx = quests::QuestCtx::outside_event(&mut world, CID, PLAYER, script);
    ctx.start_quest();
    assert_eq!(
        quest_packets(&drain(&mut rx)),
        [
            "QuestList",
            "Mark",
            "NpcLog",
            "QuestList",
            "PlaySound",
            "NpcLog"
        ]
    );
}

/// `setCond` with the value it has: no QuestList and no mark, but Java's
/// `set` still sends the NPC log list (and the middle sound when asked); a
/// new value sends all three.
#[test]
fn set_cond_sends_the_log_list_even_unchanged() {
    let (mut world, mut rx, script) = probe_world();
    let mut ctx = quests::QuestCtx::outside_event(&mut world, CID, PLAYER, script);
    ctx.start_quest();
    drain(&mut rx);
    let mut ctx = quests::QuestCtx::outside_event(
        &mut world,
        CID,
        PLAYER,
        Arc::new(Probe) as Arc<dyn quests::QuestScript>,
    );
    ctx.set_cond(1, true);
    assert_eq!(quest_packets(&drain(&mut rx)), ["NpcLog", "PlaySound"]);
    let mut ctx = quests::QuestCtx::outside_event(
        &mut world,
        CID,
        PLAYER,
        Arc::new(Probe) as Arc<dyn quests::QuestScript>,
    );
    ctx.set_cond(2, false);
    assert_eq!(
        quest_packets(&drain(&mut rx)),
        ["QuestList", "Mark", "NpcLog"]
    );
}

/// `setState` to the state it is in returns at once: no QuestList.
#[test]
fn set_state_to_the_same_state_sends_nothing() {
    let (mut world, mut rx, script) = probe_world();
    let mut ctx = quests::QuestCtx::outside_event(&mut world, CID, PLAYER, script);
    ctx.start_quest();
    ctx.set_state(crate::model::quest::state::STARTED);
    drop(ctx);
    drain(&mut rx);
    let mut ctx = quests::QuestCtx::outside_event(
        &mut world,
        CID,
        PLAYER,
        Arc::new(Probe) as Arc<dyn quests::QuestScript>,
    );
    ctx.set_state(crate::model::quest::state::STARTED);
    assert!(quest_packets(&drain(&mut rx)).is_empty());
}

/// `exitQuest(repeatable, true)` on a quest not under way changes nothing
/// but still plays the finish sound.
#[test]
fn exit_quest_not_started_still_plays_the_finish_sound() {
    let (mut world, mut rx, script) = probe_world();
    drain(&mut rx);
    let mut ctx = quests::QuestCtx::outside_event(&mut world, CID, PLAYER, script);
    ctx.exit_quest(false, true);
    assert!(ctx.is_created(), "nothing to exit");
    assert_eq!(quest_packets(&drain(&mut rx)), ["PlaySound"]);
}

/// `getMemoState` / `getMemoStateEx` answer 0 until the quest is started;
/// `isMemoState` reads the variable as it is.
#[test]
fn memo_state_reads_zero_until_started() {
    let (mut world, _rx, script) = probe_world();
    let mut ctx = quests::QuestCtx::outside_event(&mut world, CID, PLAYER, script);
    ctx.set_memo_state(3);
    ctx.set_memo_state_ex(1, 7);
    assert_eq!(ctx.memo_state(), 0);
    assert_eq!(ctx.memo_state_ex(1), 0);
    assert!(ctx.is_memo_state(3), "isMemoState has no STARTED gate");
    ctx.start_quest();
    assert_eq!(ctx.memo_state(), 3);
    assert_eq!(ctx.memo_state_ex(1), 7);
}

// ---------------------------------------------------------------------------
// TimerExecutor
// ---------------------------------------------------------------------------

/// A holder bound to a player who logs out answers no `hasTimer` for their
/// next login: Java's holder is keyed by the old `Player` object.
#[test]
fn a_logout_leaves_no_timer_for_the_next_login() {
    let (mut world, _rx, script) = probe_world();
    quests::timers::add(&mut world, SCRIPT, "T", 60_000, 0, PLAYER, false);
    quests::timers::add(&mut world, SCRIPT, "U", 60_000, 0, 0, false);
    store_and_remove_player(&mut world, PLAYER);
    let _rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    let ctx = quests::QuestCtx::outside_event(&mut world, CID, PLAYER, script);
    assert!(!ctx.has_timer("T", 0, PLAYER));
    assert!(ctx.has_timer("U", 0, 0), "a holder of no player stays");
}

// ---------------------------------------------------------------------------
// Instance
// ---------------------------------------------------------------------------

const DOOR_ID: i32 = 24_190_015;
const GUARD: i32 = 30_001;

fn template(id: i32) -> InstanceTemplate {
    InstanceTemplate {
        id,
        name: Some("Round 15".into()),
        max_worlds: -1,
        duration_min: -1,
        empty_destroy_min: -1,
        enter_type: EnterType::Fixed,
        enter_locations: vec![(1000, 1000, 0, 0)],
        conditions: Vec::new(),
        reenter: Vec::new(),
        reenter_type: Default::default(),
        remove_buffs: false,
        is_pvp: false,
        params: Default::default(),
        exit: ExitType::Origin,
        doors: vec![TemplateDoor {
            id: DOOR_ID,
            open_by_default: Some(false),
        }],
        groups: vec![SpawnGroup {
            name: "Guards".into(),
            spawn_by_default: false,
            territories: Vec::new(),
            banned_territories: Vec::new(),
            npcs: vec![TemplateSpawn {
                npc_id: GUARD,
                x: 1100,
                y: 1000,
                z: 0,
                heading: 0,
                count: 1,
                respawn_secs: 0,
                respawn_random_secs: 0,
                in_territory: false,
                parameters: Default::default(),
                minions: Vec::new(),
                spawn_animation: false,
            }],
        }],
    }
}

fn instance_world() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, _tx, _db, _l) = test_world();
    world.data.door_data.insert_for_test(DoorTemplate {
        id: DOOR_ID,
        name: "r15_door".into(),
        node_x: [1000; 4],
        node_y: [1000; 4],
        node_z: 0,
        height: 150,
        collision_radius: 20,
        check_collision: true,
        x: 1000,
        y: 1000,
        z: 0,
        hp_max: 100,
        p_def: 0,
        m_def: 0,
        targetable: false,
        show_hp: false,
        open_by_default: false,
        open_method: DoorOpenMethod::None,
        open_time: 0,
        close_time: -1,
        random_time: 0,
        is_wall: false,
    });
    if world.data.npc_data.get(GUARD).is_none() {
        world
            .data
            .npc_data
            .insert_for_test(crate::data::npc_data::default_template(GUARD));
    }
    world.data.instance_templates.insert_for_test(template(915));
    let iid = instances::create_from_template(&mut world, 915).expect("instance");
    let rx = ingame_player(&mut world, CID, PLAYER, 1000, 1000, 0);
    world.objects.add_components(&PLAYER, InstanceId(iid));
    (world, rx, iid)
}

fn door_updates(out: &[Vec<u8>]) -> usize {
    out.iter()
        .filter(|p| p[0] == opcodes::DOOR_STATUS_UPDATE)
        .count()
}

/// `openCloseDoor` closes only an open door and opens only a closed one: a
/// door already so sends no status.
#[test]
fn open_close_door_leaves_a_door_already_so() {
    let (mut world, mut rx, iid) = instance_world();
    drain(&mut rx);
    instances::open_close_door(&mut world, iid, DOOR_ID, false);
    assert_eq!(door_updates(&drain(&mut rx)), 0, "already closed");
    instances::open_close_door(&mut world, iid, DOOR_ID, true);
    assert_eq!(door_updates(&drain(&mut rx)), 1, "opened");
    instances::open_close_door(&mut world, iid, DOOR_ID, true);
    assert_eq!(door_updates(&drain(&mut rx)), 0, "already open");
}

/// `getGroupsByName` ignores case: `spawnGroup("guards")` and
/// `despawnGroup("GUARDS")` find the `Guards` group.
#[test]
fn spawn_group_names_ignore_case() {
    let (mut world, _rx, iid) = instance_world();
    let spawned = instances::spawn_group(&mut world, iid, "guards");
    assert_eq!(spawned.len(), 1);
    let guard = spawned[0];
    assert_eq!(crate::game_loop::npc::npc_id_of(&world, guard), Some(GUARD));
    instances::despawn_group(&mut world, iid, "GUARDS");
    assert!(!world.objects.contains_id(&guard));
}

// ---------------------------------------------------------------------------
// LongTimeEvent
// ---------------------------------------------------------------------------

fn day(y: i64, m: i64, d: i64) -> i64 {
    commons::util::days_from_civil(y, m, d) * 86_400_000
}

/// `SimpleDateFormat` is lenient: the 30th of February is the 2nd of March,
/// the 32nd of March the 1st of April, day 0 of month 13 of 2029 the last of
/// December 2029.
#[test]
fn event_dates_roll_over_like_simple_date_format() {
    let now = day(2029, 1, 1);
    let ev = lte::parse_config(
        "R15Event",
        r#"<event name="R15" active="30 02 2030-32 03 2030"></event>"#,
        now,
        &|_| true,
        &|_| true,
    );
    assert_eq!(ev.start, Some(day(2030, 3, 2)));
    assert_eq!(ev.end, Some(day(2030, 4, 1)));
    let ev = lte::parse_config(
        "R15Event",
        r#"<event name="R15" active="00 13 2029-10 01 2030"></event>"#,
        now,
        &|_| true,
        &|_| true,
    );
    assert_eq!(ev.start, Some(day(2029, 12, 31)));
}
