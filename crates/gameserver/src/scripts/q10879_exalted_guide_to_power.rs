//! Exalted Guide To Power (10879) — port of
//! `dist/game/data/scripts/quests/Q10879_ExaltedGuideToPower/`: Lionel
//! Hunter's fifth test, once, from 105 after the fourth: the certificates of
//! four who test in their turn (10880-10883). F176 on the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const LIONEL: i32 = 33907;
const MASTER_CYPHONA_CERTIFICATE: i32 = 47835;
const DINFORD_CERTIFICATE: i32 = 47836;
const SETTLEN_SERTIFICATE: i32 = 47837;
const ADMIRAL_KEUCEREUS_CERTIFICATE: i32 = 47838;
const LIONEL_MISSION_LIST_5: i32 = 47834;
const VITALITY_OF_THE_EXALTED: i32 = 47855;
const DIGNITY_OF_THE_EXALTED: i32 = 47853;
const MIN_LEVEL: i32 = 105;
const MIN_COMPLETE_LEVEL: i32 = 104;

const CERTIFICATES: [i32; 4] = [
    MASTER_CYPHONA_CERTIFICATE,
    DINFORD_CERTIFICATE,
    SETTLEN_SERTIFICATE,
    ADMIRAL_KEUCEREUS_CERTIFICATE,
];
/// Every test is passed, and the level is there.
fn passed(ctx: &QuestCtx) -> bool {
    ctx.player_level() >= MIN_COMPLETE_LEVEL
        && CERTIFICATES
            .iter()
            .all(|&item| ctx.quest_items_count(item) > 0)
}
pub struct Q10879ExaltedGuideToPower;

impl QuestScript for Q10879ExaltedGuideToPower {
    fn id(&self) -> i32 {
        10879
    }

    fn name(&self) -> &'static str {
        "Q10879_ExaltedGuideToPower"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10879_ExaltedGuideToPower"
    }

    fn start_npcs(&self) -> &[i32] {
        &[LIONEL]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[LIONEL]
    }

    fn quest_items(&self) -> &[i32] {
        &[
            LIONEL_MISSION_LIST_5,
            MASTER_CYPHONA_CERTIFICATE,
            DINFORD_CERTIFICATE,
            SETTLEN_SERTIFICATE,
            ADMIRAL_KEUCEREUS_CERTIFICATE,
        ]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed("Q10873_ExaltedReachingAnotherLevel"))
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
                    ctx.give_items(LIONEL_MISSION_LIST_5, 1);
                }
            }
            "33907-08.html" if ctx.is_started() && passed(ctx) => {
                ctx.give_items(VITALITY_OF_THE_EXALTED, 1);
                ctx.give_items(DIGNITY_OF_THE_EXALTED, 1);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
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
        Some(page.to_string())
    }
}
