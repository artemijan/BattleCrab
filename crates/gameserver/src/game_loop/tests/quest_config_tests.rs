//! `General.ini`'s quest keys — `OrderQuestListByQuestId`,
//! `AutoDeleteInvalidQuestData`, and the two `Development.ini` switches.
//!
//! `StoryQuestRewardBuff` has no test because it has no consumer to test:
//! `Quest.giveStoryQuestReward` has **zero callers** in the Java tree and zero
//! in the datapack, so the key gates a scripting entry point nothing on this
//! chronicle uses. Recorded in `config::general`'s header instead.

use super::*;
use crate::game_loop::quests::QuestCtx;
use crate::game_loop::watchdog::Heartbeat;
use data::config::geoengine::PathConfig;
use data::config::security::SecurityConfig;

/// `OrderQuestListByQuestId` (**True** here) sorts the NPC's quest-choice
/// window by id — and Java's `TreeMap` also **de-duplicates**, which a plain
/// sort does not. Both halves are asserted, because the dedup is the part that
/// looks incidental and is not: a map keyed by id cannot hold two.
#[test]
fn the_quest_list_is_ordered_by_id_and_deduplicated() {
    let registry = crate::scripts::build_registry();
    // Real scripts, taken out of registry order and deliberately shuffled, with
    // one repeated so the dedup has something to do.
    let mut names: Vec<&'static str> = registry.names();
    names.sort_by_key(|n| std::cmp::Reverse(registry.quest_id(n).unwrap_or(0)));
    let mut picked: Vec<_> = names
        .iter()
        .filter_map(|n| registry.by_name(n))
        .filter(|q| q.id() > 0)
        .take(4)
        .collect();
    assert!(picked.len() >= 3, "need a few real quests to order");
    let dup = picked[0].clone();
    picked.push(dup);
    let before: Vec<i32> = picked.iter().map(|q| q.id()).collect();
    assert!(
        before.windows(2).any(|w| w[0] < w[1]) || before.first() != before.iter().min(),
        "sanity: the input is not already sorted"
    );

    let mut on = picked.clone();
    crate::game_loop::quests::dispatch::order_quest_list(&mut on, true);
    let ids: Vec<i32> = on.iter().map(|q| q.id()).collect();
    let mut expected: Vec<i32> = before.clone();
    expected.sort_unstable();
    expected.dedup();
    assert_eq!(ids, expected, "sorted by id, and the repeat collapsed");

    // Off: untouched, repeat and all — Java leaves `questList` as it found it.
    let mut off = picked.clone();
    crate::game_loop::quests::dispatch::order_quest_list(&mut off, false);
    assert_eq!(
        off.iter().map(|q| q.id()).collect::<Vec<_>>(),
        before,
        "with the key off the list keeps registry order"
    );
}

/// A script that registers a talk npc answers there: with its rows or its own
/// `on_talk`. One with neither fails the assertion in the default `on_talk`.
#[test]
fn every_script_with_a_talk_npc_has_something_to_say() {
    use crate::game_loop::testutils::story::{PLAYER, npc_here, ti_world};
    let (mut world, _rx) = ti_world(85);
    let registry = crate::scripts::build_registry();
    let scripts = registry
        .names()
        .into_iter()
        .filter_map(|name| registry.by_name(name));
    for script in scripts {
        if let Some(&npc_id) = script.talk_npcs().first() {
            let npc = npc_here(&mut world, npc_id);
            crate::game_loop::quests::dispatch::talk_shows_no_quest(
                &mut world, 1, PLAYER, npc, &script,
            );
            crate::game_loop::npc::death::delete_me(&mut world, npc);
        }
    }
}

/// The quest window lists a finished quest exactly when talking to the NPC would
/// bring more than the no-quest page: before a daily quest's reset and after it.
/// In (J) the dailies whose page depends on their new state were left out after
/// the reset.
#[test]
fn a_finished_quest_is_listed_when_its_npc_has_an_answer() {
    use crate::game_loop::testutils::story::{PLAYER, npc_here, ti_world};
    use data::model::quest::{QuestState, RESTART_VAR, state};
    let registry = crate::scripts::build_registry();
    let mut wrong = Vec::new();
    for restart in [1, i64::MAX] {
        for name in registry.names() {
            let script = registry.by_name(name).expect("a name of its own");
            let Some(&npc_id) = script.talk_npcs().first() else {
                continue;
            };
            if script.id() <= 0 {
                continue;
            }
            let (mut world, _rx) = ti_world(85);
            let npc = npc_here(&mut world, npc_id);
            let vars = [(RESTART_VAR.to_string(), restart.to_string())];
            let finished = QuestState {
                state: state::COMPLETED,
                vars: vars.into_iter().collect(),
            };
            world
                .comp_mut::<data::model::components::social::Quests>(PLAYER)
                .0
                .insert(name.to_string(), finished);
            let left_out = crate::game_loop::quests::dispatch::talk_shows_no_quest(
                &mut world, 1, PLAYER, npc, &script,
            );
            let mut ctx = QuestCtx::outside_event(&mut world, 1, PLAYER, script.clone());
            (ctx.npc, ctx.npc_id) = (npc, npc_id);
            let no_quest = ctx.no_quest_html();
            let answer = script.on_talk(&mut ctx);
            if left_out != (answer == Some(no_quest)) {
                wrong.push((name, restart, left_out));
            }
        }
    }
    assert!(wrong.is_empty(), "{} quests: {wrong:?}", wrong.len());
}

/// A `character_quests` row naming a quest this server does not have is dropped
/// from the **live state** whatever the key says — Java's `q == null` branch
/// `continue`s either way, and `AutoDeleteInvalidQuestData` only decides
/// whether the row is also deleted.
///
/// Before this, the port loaded the row into the component and wrote it
/// straight back on the next flush, so a quest renamed between builds left a
/// `QuestState` no code could reach and no restart could clear.
///
/// A *known* quest's state survives — the filter is by registry membership, not
/// a blanket wipe. Pinned because the failure mode of getting this wrong is
/// deleting every player's quest progress at once.
#[test]
fn only_an_unknown_quest_state_is_dropped_from_the_live_component() {
    for delete_rows in [false, true] {
        let (mut world, _tx, mut db_rx, _link) = test_world();
        world.cfg.general.auto_delete_invalid_quest_data = delete_rows;
        let names = world.quests.names();
        let known = *names.first().expect("the registry has scripts");

        let mut chr = dummy_char(4201, "Quester");
        for quest in ["NoSuchQuest", known] {
            let state = data::model::quest::QuestState::default();
            chr.quests.insert(quest.to_string(), state);
        }
        let mut bundle = data::model::Player::from_char(&world.data, &chr);
        assert!(
            bundle.quests.0.contains_key("NoSuchQuest"),
            "the loader hands it over untouched"
        );

        crate::game_loop::client::lobby::select::drop_invalid_quest_states(
            &world,
            &mut bundle,
            4201,
        );
        assert!(
            !bundle.quests.0.contains_key("NoSuchQuest"),
            "delete_rows = {delete_rows}: the live state is dropped regardless"
        );
        assert!(
            bundle.quests.0.contains_key(known),
            "delete_rows = {delete_rows}: {known} is registered and must survive"
        );

        // …and only the True branch queues the row deletion.
        let queued = drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::DeleteQuestRows { .. }));
        assert_eq!(
            queued, delete_rows,
            "AutoDeleteInvalidQuestData = {delete_rows}: row deletion"
        );
    }
}

/// An NPC no real script knows.
const BOOT_NPC: i32 = 900_261;

std::thread_local! {
    /// How often [`SpawnCounter`] was told of a spawn, on this thread.
    static SPAWNS_HEARD: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
}

/// A script that only counts the spawns of [`BOOT_NPC`].
struct SpawnCounter;

impl crate::game_loop::quests::QuestScript for SpawnCounter {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "SpawnCounter"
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
    fn spawn_npcs(&self) -> &[i32] {
        &[BOOT_NPC]
    }
    fn on_talk(&self, _ctx: &mut crate::game_loop::quests::QuestCtx) -> Option<String> {
        None
    }
    fn on_spawn(&self, _ctx: &mut crate::game_loop::quests::QuestCtx) {
        SPAWNS_HEARD.with(|n| n.set(n.get() + 1));
    }
}

fn install_spawn_counter(world: &mut World) {
    world.quests = Arc::new(crate::game_loop::quests::QuestRegistry::new(vec![
        Arc::new(SpawnCounter),
    ]));
}

/// Boot the real game loop on a world of one static NPC, stop it before its
/// first tick, and tell how many spawns the installed script heard of.
fn spawns_heard_at_boot(no_quests: bool) -> i32 {
    let mut data = GameData::for_test();
    let mut template = data::npc_data::default_template(BOOT_NPC);
    template.type_name = "Monster".into();
    data.npc_data.insert_for_test(template);
    // The day half of the shared fixture, as an ordinary always-there group.
    let mut spawn = day_night_test_template(BOOT_NPC, BOOT_NPC);
    spawn.ai = None;
    spawn.groups.truncate(1);
    spawn.groups[0].name = None;
    spawn.groups[0].spawn_by_default = true;
    data.spawn_data.spawns.push(spawn);

    let mut cfg = data::config::CombatConfig::default();
    cfg.general.no_quests = no_quests;

    let (_events_tx, events_rx) = std::sync::mpsc::channel();
    let (link_tx, _link_rx) = tokio::sync::mpsc::unbounded_channel();
    let (login_ready_tx, _login_ready_rx) = tokio::sync::oneshot::channel();
    let (db_tx, _db_rx) = tokio::sync::mpsc::unbounded_channel();
    let (path_tx, _path_rx) = std::sync::mpsc::channel();
    let shutdown = crate::game_loop::Shutdown::new();
    shutdown.request();

    SPAWNS_HEARD.with(|n| n.set(0));
    crate::game_loop::run(
        shutdown,
        crate::game_loop::GameThreadChannels {
            events_rx,
            link_tx,
            login_ready_tx,
            db_tx,
            data,
            geo: Arc::new(geo::GeoEngine::empty()),
            path_tx,
            path_finding: 0,
            path_cfg: PathConfig::default(),
            geoedit_path: String::new(),
            max_characters_per_account: 7,
            delete_days: 3,
            starting_adena: 0,
            cfg,
            security: SecurityConfig::default(),
            install_scripts: install_spawn_counter,
            heartbeat: Heartbeat::default(),
        },
    );
    SPAWNS_HEARD.with(std::cell::Cell::get)
}

/// `NoQuests` empties the registry at boot. Despite the name it is **not**
/// quests-only: Java returns from `executeScriptList()` before loading
/// anything, so AI and event scripts go with them. The script here is an AI
/// one (id -1) that listens to the boot spawns.
#[test]
fn no_quests_registers_nothing() {
    assert_eq!(spawns_heard_at_boot(false), 1, "the script is at work");
    assert_eq!(spawns_heard_at_boot(true), 0, "no script is left");
}
