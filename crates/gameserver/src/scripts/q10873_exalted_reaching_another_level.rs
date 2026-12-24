//! Exalted Reaching Another Level (10873) — port of
//! `dist/game/data/scripts/quests/Q10873_ExaltedReachingAnotherLevel/`: Lionel
//! Hunter's fourth test, once, from 103 after the third: level 104 and the
//! certificates of four who test in their turn (10874-10877). F176 on the
//! start button. F237: every button of its pages named 10823, so the quest
//! could not be taken.

use crate::game_loop::quests::{QuestCtx, QuestScript};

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
    ctx.player_level() >= MIN_COMPLETE_LEVEL
        && CERTIFICATES
            .iter()
            .all(|&item| ctx.quest_items_count(item) > 0)
}
/// The page with its buttons turned to this quest: they name another's.
fn own_links(ctx: &QuestCtx, page: &str) -> String {
    ctx.get_htm(page).replace(
        "Q10823_ExaltedOneWhoShattersTheLimit",
        "Q10873_ExaltedReachingAnotherLevel",
    )
}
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

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed("Q10823_ExaltedOneWhoShattersTheLimit"))
        .then(|| "33907-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33907-03.htm" | "33907-04.htm" => {}
            "33907-05.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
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
        Some(own_links(ctx, event))
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "33907-01.htm",
            (_, _) if ctx.is_started() && passed(ctx) => "33907-07.html",
            (_, _) if ctx.is_started() => "33907-06.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(own_links(ctx, page))
    }
}
