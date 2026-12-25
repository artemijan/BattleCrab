//! Winds of Change (237) — port of
//! `dist/game/data/scripts/quests/Q00237_WindsOfChange/`: Flauen's letter
//! to Iason Heine, errands to Roman and Morelyn, then Iason's choice:
//! Doskozer's letter to Helvetica (on to 238) or Athenia's letter to
//! Athenia (on to 239). F176: the start button checked nothing and gave
//! another letter on every press; the port checks level and state. F205:
//! Helvetica's and Athenia's reward buttons paid at any step, and again
//! after the quest was done; the port pays only the player carrying that
//! NPC's letter (cond 5 or 6). Round 9: every page is the NPC's own
//! (its name starts with that NPC's id) and is answered only there; Java
//! moved the quest and paid at whichever NPC the player stood by.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q00237_WindsOfChange";

const FLAUEN: i32 = 30899;
const IASON: i32 = 30969;
const ROMAN: i32 = 30897;
const MORELYN: i32 = 30925;
const HELVETICA: i32 = 32641;
const ATHENIA: i32 = 32643;
const FLAUENS_LETTER: i32 = 14862;
const DOSKOZER_LETTER: i32 = 14863;
const ATHENIA_LETTER: i32 = 14864;
pub const VICINITY_OF_FOS: i32 = 14865;
pub const SUPPORT_CERTIFICATE: i32 = 14866;
const MIN_LEVEL: i32 = 82;

pub struct Q00237WindsOfChange;

impl QuestScript for Q00237WindsOfChange {
    fn id(&self) -> i32 {
        237
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00237_WindsOfChange"
    }
    fn start_npcs(&self) -> &[i32] {
        &[FLAUEN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[FLAUEN, IASON, ROMAN, MORELYN, HELVETICA, ATHENIA]
    }
    fn quest_items(&self) -> &[i32] {
        &[FLAUENS_LETTER, DOSKOZER_LETTER, ATHENIA_LETTER]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "30899-00.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() || !event.starts_with(&ctx.npc_id.to_string()) {
            return None;
        }
        // The cond a step needs, and the cond it moves to.
        let step = |ctx: &mut QuestCtx, from: i32, to: i32| {
            if !ctx.is_cond(from) {
                return false;
            }
            ctx.set_cond(to, true);
            true
        };
        let shown = match event {
            "30899-02.htm" | "30899-03.htm" | "30899-04.htm" | "30899-05.htm" | "30969-03.html"
            | "30969-03a.html" | "30969-03b.html" | "30969-04.html" | "30969-08.html"
            | "30969-08a.html" | "30969-08b.html" | "30969-08c.html" | "30897-02.html"
            | "30925-02.html" => true,
            "30899-06.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    ctx.give_items(FLAUENS_LETTER, 1);
                }
                true
            }
            "30969-02.html" => {
                ctx.take_items(FLAUENS_LETTER, -1);
                true
            }
            "30969-05.html" => step(ctx, 1, 2),
            "30897-03.html" => step(ctx, 2, 3),
            "30925-03.html" => step(ctx, 3, 4),
            "30969-09.html" | "30969-10.html" => {
                if !ctx.is_cond(4) {
                    return None;
                }
                if event == "30969-09.html" {
                    ctx.give_items(DOSKOZER_LETTER, 1);
                    ctx.set_cond(5, true);
                } else {
                    ctx.give_items(ATHENIA_LETTER, 1);
                    ctx.set_cond(6, true);
                }
                true
            }
            "32641-02.html" | "32643-02.html" => {
                let (cond, item) = if event == "32641-02.html" {
                    (5, VICINITY_OF_FOS)
                } else {
                    (6, SUPPORT_CERTIFICATE)
                };
                if !ctx.is_started() || !ctx.is_cond(cond) {
                    return None;
                }
                ctx.give_adena(213876, true);
                ctx.give_items(item, 1);
                ctx.add_exp_and_sp(892773, 60012);
                ctx.exit_quest(false, true);
                true
            }
            _ => false,
        };
        shown.then(|| event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let cond = ctx.cond();
        let page = match ctx.npc_id {
            FLAUEN => {
                if ctx.is_completed() {
                    "30899-09.html"
                } else if ctx.is_created() {
                    if let Some(page) = self.start_condition_html(ctx) {
                        return Some(page);
                    }
                    "30899-01.htm"
                } else {
                    match cond {
                        1 | 4 => "30899-07.html",
                        2 => "30899-10.html",
                        3 => "30899-11.html",
                        5 | 6 => "30899-08.html",
                        _ => return Some(ctx.no_quest_html()),
                    }
                }
            }
            IASON if !ctx.is_completed() => match cond {
                1 => "30969-01.html",
                2 => "30969-06.html",
                4 => "30969-07.html",
                5 | 6 => "30969-11.html",
                _ => return Some(ctx.no_quest_html()),
            },
            ROMAN => match cond {
                2 => "30897-01.html",
                3 | 4 => "30897-04.html",
                _ => return Some(ctx.no_quest_html()),
            },
            MORELYN => match cond {
                3 => "30925-01.html",
                4 => "30925-04.html",
                _ => return Some(ctx.no_quest_html()),
            },
            HELVETICA => {
                if ctx.is_completed() {
                    let on = ctx.quest_items_count(VICINITY_OF_FOS) > 0
                        || ctx.other_quest_completed(
                            crate::scripts::quests::q00238_success_failure_of_business::QUEST_NAME,
                        );
                    if on { "32641-03.html" } else { "32641-05.html" }
                } else if cond == 5 {
                    "32641-01.html"
                } else if cond == 6 {
                    "32641-04.html"
                } else {
                    return Some(ctx.no_quest_html());
                }
            }
            ATHENIA => {
                if ctx.is_completed() {
                    let on = ctx.quest_items_count(SUPPORT_CERTIFICATE) > 0
                        || ctx.other_quest_completed(
                            crate::scripts::quests::q00239_wont_you_join_us::QUEST_NAME,
                        );
                    if on { "32643-03.html" } else { "32643-05.html" }
                } else if cond == 5 {
                    "32643-04.html"
                } else if cond == 6 {
                    "32643-01.html"
                } else {
                    return Some(ctx.no_quest_html());
                }
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
