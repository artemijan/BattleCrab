//! Exalted One Who Shatters The Limit (10823) — port of
//! `dist/game/data/scripts/quests/Q10823_ExaltedOneWhoShattersTheLimit/`:
//! Lionel Hunter's third test, once, from 100 after the second: a dual class
//! of level 100 and the certificates of four who test in their turn
//! (10824-10827). Who passes is one of the Exalted. F176 on the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const LIONEL: i32 = 33907;
const MERLOT_CERTIFICATE: i32 = 46056;
const KURTIZ_CERTIFICATE: i32 = 46057;
const MAMMON_CERTIFICATE: i32 = 45635;
const GUSTAV_CERTIFICATE: i32 = 45636;
const LIONEL_MISSION_LIST_3: i32 = 45637;
const EXALTED_CLOAK: i32 = 37763;
const OBTAIN_EXALTED_STATUS: i32 = 45638;
const EXALTED_TIARA: i32 = 45644;
const DIGNITY_OF_THE_EXALTED: i32 = 45924;
const MIN_LEVEL: i32 = 100;
const MIN_DUALCLASS_LEVEL: i32 = 100;

const CERTIFICATES: [i32; 4] = [
    MERLOT_CERTIFICATE,
    KURTIZ_CERTIFICATE,
    MAMMON_CERTIFICATE,
    GUSTAV_CERTIFICATE,
];
/// Every test is passed, and the level is there.
fn passed(ctx: &QuestCtx) -> bool {
    ctx.dual_class_level() >= MIN_DUALCLASS_LEVEL
        && CERTIFICATES
            .iter()
            .all(|&item| ctx.quest_items_count(item) > 0)
}
pub struct Q10823ExaltedOneWhoShattersTheLimit;

impl QuestScript for Q10823ExaltedOneWhoShattersTheLimit {
    fn id(&self) -> i32 {
        10823
    }

    fn name(&self) -> &'static str {
        "Q10823_ExaltedOneWhoShattersTheLimit"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10823_ExaltedOneWhoShattersTheLimit"
    }

    fn start_npcs(&self) -> &[i32] {
        &[LIONEL]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[LIONEL]
    }

    fn quest_items(&self) -> &[i32] {
        &[
            LIONEL_MISSION_LIST_3,
            MERLOT_CERTIFICATE,
            KURTIZ_CERTIFICATE,
            MAMMON_CERTIFICATE,
            GUSTAV_CERTIFICATE,
        ]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("33907-07.html".to_string())
        } else if !ctx.other_quest_completed("Q10817_ExaltedOneWhoOvercomesTheLimit") {
            Some("33907-02.html".to_string())
        } else {
            None
        }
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
                    ctx.give_items(LIONEL_MISSION_LIST_3, 1);
                }
            }
            "33907-09.html" if ctx.is_started() && passed(ctx) => {
                for item in [
                    EXALTED_CLOAK,
                    OBTAIN_EXALTED_STATUS,
                    EXALTED_TIARA,
                    DIGNITY_OF_THE_EXALTED,
                ] {
                    ctx.give_items(item, 1);
                }
                ctx.set_exalted();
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
            (_, _) if ctx.is_started() && passed(ctx) => "33907-08.html",
            (_, _) if ctx.is_started() => "33907-06.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
