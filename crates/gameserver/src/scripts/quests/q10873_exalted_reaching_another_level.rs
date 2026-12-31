//! Exalted Reaching Another Level (10873) — port of
//! `dist/game/data/scripts/quests/Q10873_ExaltedReachingAnotherLevel/`: Lionel
//! Hunter's fourth test, once, from 103 after the third: level 104 and the
//! certificates of four who test in their turn (10874-10877). F176 on the
//! start button. F237: every button of its pages named 10823, so the quest
//! could not be taken.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY,
    Cond::{Finished, MinLevel},
    StartRule, TalkPage,
    When::{Completed, Created, Meets, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::borrowed_pages::own_links;
use crate::scripts::quest_kinds::exalted;

const LIONEL: i32 = 33907;
const SPORCHA_CERTIFICATE: i32 = 47830;
const KRENAHT_CERTIFICATE: i32 = 47831;
const SANTIAGO_SERTIFICATE: i32 = 47832;
const ARCTURUS_CERTIFICATE: i32 = 47833;
const LIONEL_MISSION_LIST_4: i32 = 47829;
const VITALITY_OF_THE_EXALTED: i32 = 47854;
const DIGNITY_OF_THE_EXALTED: i32 = 47852;
const MIN_LEVEL: i32 = 103;
const MIN_COMPLETE_LEVEL: i32 = 104;

const CERTIFICATES: [i32; 4] = [
    SPORCHA_CERTIFICATE,
    KRENAHT_CERTIFICATE,
    SANTIAGO_SERTIFICATE,
    ARCTURUS_CERTIFICATE,
];
/// Every test is passed, and the level is there.
fn passed(ctx: &QuestCtx) -> bool {
    exalted::passed(ctx, MIN_COMPLETE_LEVEL, &CERTIFICATES)
}

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "33907-00.htm"),
    (
        Finished("Q10823_ExaltedOneWhoShattersTheLimit"),
        "33907-00.htm",
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "33907-01.htm"),
    (ANY, Meets(passed), "33907-07.html"),
    (ANY, Started, "33907-06.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

/// The quest its pages name, and the one they should.
const LINKS: [&str; 2] = [
    "Q10823_ExaltedOneWhoShattersTheLimit",
    "Q10873_ExaltedReachingAnotherLevel",
];

pub struct Q10873ExaltedReachingAnotherLevel;

impl QuestScript for Q10873ExaltedReachingAnotherLevel {
    fn id(&self) -> i32 {
        10873
    }

    fn name(&self) -> &'static str {
        "Q10873_ExaltedReachingAnotherLevel"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10873_ExaltedReachingAnotherLevel"
    }

    fn start_npcs(&self) -> &[i32] {
        &[LIONEL]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[LIONEL]
    }

    fn quest_items(&self) -> &[i32] {
        &[
            LIONEL_MISSION_LIST_4,
            SPORCHA_CERTIFICATE,
            KRENAHT_CERTIFICATE,
            SANTIAGO_SERTIFICATE,
            ARCTURUS_CERTIFICATE,
        ]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33907-03.htm" | "33907-04.htm" => {}
            "33907-05.html" => {
                if ctx.accept_quest()? {
                    ctx.give_items(LIONEL_MISSION_LIST_4, 1);
                }
            }
            "33907-08.html" if ctx.is_started() && passed(ctx) => {
                ctx.give_items(VITALITY_OF_THE_EXALTED, 1);
                ctx.give_items(DIGNITY_OF_THE_EXALTED, 1);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        own_links(ctx, Some(event.to_string()), LINKS)
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let answer = ctx.talk(TALK);
        own_links(ctx, answer, LINKS)
    }
}
