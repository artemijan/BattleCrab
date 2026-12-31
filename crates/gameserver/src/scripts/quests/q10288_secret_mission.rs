//! Secret Mission (10288) — port of
//! `dist/game/data/scripts/quests/Q10288_SecretMission/`: Dominic's letter,
//! shown to Aquilani at the gate of the Monastery of Silence and handed to
//! Greymore inside, from 82. Aquilani teleports whoever has finished it to
//! Greymore. F176: the start button checked nothing and gave another letter
//! on every press; the port checks level and state. Round 9: Aquilani's
//! and Greymore's buttons work only at them.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10288_SecretMission";

const DOMINIC: i32 = 31350;
const AQUILANI: i32 = 32780;
const GREYMORE: i32 = 32757;
const LETTER: i32 = 15529;
const TELEPORT: (i32, i32, i32) = (118_833, -80589, -2688);
const MIN_LEVEL: i32 = 82;

pub struct Q10288SecretMission;

impl QuestScript for Q10288SecretMission {
    fn id(&self) -> i32 {
        10288
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10288_SecretMission"
    }
    fn start_npcs(&self) -> &[i32] {
        &[AQUILANI, DOMINIC]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[DOMINIC, GREYMORE, AQUILANI]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[AQUILANI]
    }
    fn quest_items(&self) -> &[i32] {
        &[LETTER]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        let has_letter = ctx.quest_items_count(LETTER) > 0;
        match event {
            "31350-02.html" | "31350-04.htm" | "32780-02.html" | "32780-06.html"
            | "32757-02.html" => {}
            "31350-03.html" => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some("31350-02b.html".to_string());
                }
            }
            "31350-05.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if ctx.player_level() < MIN_LEVEL {
                        return None;
                    }
                    ctx.start_quest();
                    ctx.give_items(LETTER, 1);
                }
            }
            "32780-03.html" => {
                if ctx.npc_id != AQUILANI {
                    return None;
                }
                if ctx.is_cond(1) && has_letter {
                    ctx.set_cond(2, true);
                }
            }
            "32757-03.html" => {
                if ctx.npc_id != GREYMORE {
                    return None;
                }
                if ctx.is_cond(2) && has_letter {
                    ctx.give_adena(106_583, true);
                    ctx.add_exp_and_sp(417_788, 46320);
                    ctx.exit_quest(false, true);
                }
            }
            "teleport" => {
                if ctx.npc_id == AQUILANI && ctx.is_completed() {
                    ctx.teleport_to(TELEPORT.0, TELEPORT.1, TELEPORT.2);
                }
                return None;
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let page = if ctx.has_qs() && ctx.is_completed() {
            "32780-05.html"
        } else {
            "32780.html"
        };
        Some(page.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let started = ctx.is_started();
        let has_letter = ctx.quest_items_count(LETTER) > 0;
        let page = match ctx.npc_id {
            DOMINIC if ctx.is_created() => "31350-01.htm",
            DOMINIC if ctx.is_completed() => "31350-07.html",
            DOMINIC if ctx.is_cond(1) => "31350-06.html",
            AQUILANI if started && ctx.is_cond(1) && has_letter => "32780-01.html",
            AQUILANI if started && ctx.is_cond(2) => "32780-04.html",
            GREYMORE if started && ctx.is_cond(2) && has_letter => "32757-01.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
