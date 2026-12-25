//! In Search of the Grail (10770) — port of
//! `dist/game/data/scripts/quests/Q10770_InSearchOfTheGrail/`: Lorain sends
//! an Ertheia after twenty Mysterious Fragments in Cruma Marshlands, for
//! Janssen in Dion.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10770_InSearchOfTheGrail";

// NPCs
const LORAIN: i32 = 30673;
const JANSSEN: i32 = 30484;
const MONSTERS: [i32; 5] = [
    20213, // Porta
    20214, // Excuro
    20216, // Ricenseo
    20217, // Krator
    21036, // Shindebarn
];
const MYSTERIOUS_FRAGMENT: i32 = 39711;

const MIN_LEVEL: i32 = 40;
const DROP_RATE: f64 = 0.4;
const ERTHEIA: i32 = 6;

pub struct Q10770InSearchOfTheGrail;

impl QuestScript for Q10770InSearchOfTheGrail {
    fn id(&self) -> i32 {
        10770
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10770_InSearchOfTheGrail"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LORAIN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LORAIN, JANSSEN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[MYSTERIOUS_FRAGMENT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_race() != ERTHEIA || ctx.player_level() < MIN_LEVEL)
            .then(|| "30673-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30673-02.htm" | "30673-03.htm" | "30673-04.htm" => {}
            "30673-05.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "30484-02.html" => {
                if ctx.is_cond(2) {
                    ctx.take_items(MYSTERIOUS_FRAGMENT, -1);
                    ctx.set_cond(3, true);
                }
            }
            "30484-04.html" => {
                if ctx.is_cond(3) {
                    ctx.give_story_quest_reward();
                    ctx.add_exp_and_sp(4175045, 562);
                    ctx.exit_quest(false, true);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs()
            && ctx.is_cond(1)
            && ctx.give_item_randomly_without_npc(MYSTERIOUS_FRAGMENT, 1, 20, DROP_RATE, true)
        {
            ctx.set_cond(2, true);
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.npc_id == LORAIN {
            if ctx.is_created() {
                Some("30673-01.htm")
            } else if ctx.is_started() {
                match ctx.cond() {
                    1 => Some("30673-06.html"),
                    2 => Some("30673-07.html"),
                    _ => None,
                }
            } else {
                return Some(ctx.already_completed_html());
            }
        } else if ctx.is_started() {
            match ctx.cond() {
                2 => Some("30484-01.html"),
                3 => Some("30484-03.html"),
                _ => None,
            }
        } else {
            None
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }
}
