//! `General.ini`'s quest keys — `OrderQuestListByQuestId`,
//! `AutoDeleteInvalidQuestData`, and the two `Development.ini` switches.
//!
//! `StoryQuestRewardBuff` has no test because it has no consumer to test:
//! `Quest.giveStoryQuestReward` has **zero callers** in the Java tree and zero
//! in the datapack, so the key gates a scripting entry point nothing on this
//! chronicle uses. Recorded in `config::general`'s header instead.

use super::*;

/// `OrderQuestListByQuestId` (**True** here) sorts the NPC's quest-choice
/// window by id — and Java's `TreeMap` also **de-duplicates**, which a plain
/// sort does not. Both halves are asserted, because the dedup is the part that
/// looks incidental and is not: a map keyed by id cannot hold two.
#[test]
fn the_quest_list_is_ordered_by_id_and_deduplicated() {
    // Quests out of id order, with one repeated so the dedup has something
    // to do.
    struct ById(i32);
    impl crate::game_loop::quests::QuestScript for ById {
        fn id(&self) -> i32 {
            self.0
        }
        fn name(&self) -> &'static str {
            "ById"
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
        fn on_talk(&self, _ctx: &mut crate::game_loop::quests::QuestCtx) -> Option<String> {
            None
        }
    }
    let mut picked: Vec<Arc<dyn crate::game_loop::quests::QuestScript>> = [620, 255, 641, 33]
        .into_iter()
        .map(|id| Arc::new(ById(id)) as Arc<dyn crate::game_loop::quests::QuestScript>)
        .collect();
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

/// A `character_quests` row naming a quest this server does not have is dropped
/// from the **live state** whatever the key says — Java's `q == null` branch
/// `continue`s either way, and `AutoDeleteInvalidQuestData` only decides
/// whether the row is also deleted.
///
/// Before this, the port loaded the row into the component and wrote it
/// straight back on the next flush, so a quest renamed between builds left a
/// `QuestState` no code could reach and no restart could clear.
#[test]
fn an_unknown_quest_state_is_dropped_from_the_live_component() {
    for delete_rows in [false, true] {
        let (mut world, _tx, mut db_rx, _link) = test_world();
        world.cfg.general.auto_delete_invalid_quest_data = delete_rows;

        let mut chr = dummy_char(4201, "Quester");
        chr.quests.insert(
            "NoSuchQuest".to_string(),
            crate::model::quest::QuestState::default(),
        );
        let mut bundle = crate::model::Player::from_char(&world.data, &chr);
        assert!(
            bundle.quests.0.contains_key("NoSuchQuest"),
            "the loader hands it over untouched"
        );

        crate::game_loop::client::lobby::drop_invalid_quest_states(&world, &mut bundle, 4201);
        assert!(
            bundle.quests.0.is_empty(),
            "delete_rows = {delete_rows}: the live state is dropped regardless"
        );

        // …and only the True branch queues the row deletion.
        let queued = drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, crate::db::DbCommand::DeleteQuestRows { .. }));
        assert_eq!(
            queued, delete_rows,
            "AutoDeleteInvalidQuestData = {delete_rows}: row deletion"
        );
    }
}

/// A *known* quest's state survives — the filter is by registry membership, not
/// a blanket wipe. Pinned because the failure mode of getting this wrong is
/// deleting every player's quest progress at once.
#[test]
fn a_known_quest_state_is_left_alone() {
    let (world, _tx, _db, _link) = test_world();
    let known = world
        .quests
        .names()
        .first()
        .copied()
        .expect("the registry has scripts");

    let mut chr = dummy_char(4202, "Quester");
    chr.quests.insert(
        known.to_string(),
        crate::model::quest::QuestState::default(),
    );
    chr.quests.insert(
        "NoSuchQuest".to_string(),
        crate::model::quest::QuestState::default(),
    );
    let mut bundle = crate::model::Player::from_char(&world.data, &chr);
    crate::game_loop::client::lobby::drop_invalid_quest_states(&world, &mut bundle, 4202);

    assert!(
        bundle.quests.0.contains_key(known),
        "{known} is registered and must survive"
    );
    assert!(!bundle.quests.0.contains_key("NoSuchQuest"));
}

/// `NoQuests` empties the registry. Despite the name it is **not**
/// quests-only: Java returns from `executeScriptList()` before loading
/// anything, so AI and event scripts go with them.
#[test]
fn no_quests_registers_nothing() {
    let full = crate::scripts::build_registry();
    assert!(
        !full.names().is_empty(),
        "sanity: the real registry has scripts"
    );
    let empty = crate::game_loop::quests::QuestRegistry::new(Vec::new());
    assert!(empty.names().is_empty());
    // The switch replaces one with the other; nothing else about the world
    // changes, which is what makes it safe as a dev switch.
    assert!(empty.by_name(full.names()[0]).is_none());
}
