//! Grand Opening! Come to Our Pub! (10297) — port of
//! `dist/game/data/scripts/quests/Q10297_GrandOpeningComeToOurPub/`: a walk
//! through the Mystic Tavern, from Settlen to each of its people, once, from
//! 99. F176 on the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const SETTLEN: i32 = 34180;
const LOLLIA: i32 = 34182;
const HANNA: i32 = 34183;
const MEI: i32 = 34186;
const BRODIEN: i32 = 34184;
const LUPIA: i32 = 34185;
const LAILLY: i32 = 34181;
const SCROLL_OF_ESCAPE_MYSTIC_TAVERN: i32 = 46564;
const MIN_LEVEL: i32 = 99;

pub struct Q10297GrandOpeningComeToOurPub;

impl QuestScript for Q10297GrandOpeningComeToOurPub {
    fn id(&self) -> i32 {
        10297
    }

    fn name(&self) -> &'static str {
        "Q10297_GrandOpeningComeToOurPub"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10297_GrandOpeningComeToOurPub"
    }

    fn start_npcs(&self) -> &[i32] {
        &[SETTLEN]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[SETTLEN, LOLLIA, HANNA, MEI, BRODIEN, LUPIA, LAILLY]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "34180-05.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34180-02.htm" | "34182-02.html" | "34182-03.html" | "34183-02.html"
            | "34183-03.html" | "34184-02.html" | "34184-03.html" | "34185-02.html"
            | "34185-03.html" | "34186-02.html" | "34186-03.html" => {}
            "34180-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34182-04.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
            }
            "34183-04.html" if ctx.is_cond(2) => {
                ctx.set_cond(3, true);
            }
            "34186-04.html" if ctx.is_cond(3) => {
                ctx.set_cond(4, true);
            }
            "34184-04.html" if ctx.is_cond(4) => {
                ctx.set_cond(5, true);
            }
            "34185-04.html" if ctx.is_cond(5) => {
                ctx.set_cond(6, true);
            }
            "34181-02.html" if ctx.is_cond(6) => {
                ctx.give_items(SCROLL_OF_ESCAPE_MYSTIC_TAVERN, 5);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() && ctx.npc_id == SETTLEN {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (SETTLEN, _) if ctx.is_created() => "34180-01.htm",
            (SETTLEN, 1) if ctx.is_started() => "34180-04.html",
            (LOLLIA, 1) if ctx.is_started() => "34182-01.html",
            (LOLLIA, 2) if ctx.is_started() => "34182-05.html",
            (HANNA, 2) if ctx.is_started() => "34183-01.html",
            (HANNA, 3) if ctx.is_started() => "34183-05.html",
            (MEI, 3) if ctx.is_started() => "34186-01.html",
            (MEI, 4) if ctx.is_started() => "34186-05.html",
            (BRODIEN, 4) if ctx.is_started() => "34184-01.html",
            (BRODIEN, 5) if ctx.is_started() => "34184-05.html",
            (LUPIA, 5) if ctx.is_started() => "34185-01.html",
            (LUPIA, 6) if ctx.is_started() => "34185-05.html",
            (LAILLY, 6) if ctx.is_started() => "34181-01.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
