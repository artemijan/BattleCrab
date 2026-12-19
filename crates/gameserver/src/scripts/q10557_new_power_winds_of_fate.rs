//! New Power Winds Of Fate (10557) — port of
//! `dist/game/data/scripts/quests/Q10557_NewPowerWindsOfFate/`: an Ertheia of
//! the Balthus Knights awakened by Serenia in Faeron, once after "Charge at
//! Antharas". F176 on the start button. F237: Serenia changed anyone, into
//! either class. Waits for the instance: `FaeronVillage` (R17) is told to let
//! the player in.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const STIG: i32 = 34361;
const SERENIA: i32 = 34394;
const SAYHAS_BOX_EVISCERATOR: i32 = 40268;
const SAYHAS_BOX_SAYHAS_SEER: i32 = 40269;

/// The ask of Serenia's pages, "Seize Your Destiny"'s.
const AWAKENING_ASK: i32 = 10338;
/// The two Balthus classes of the Ertheia: the class, the page's letter, the button, the class it becomes, its box.
const CLASSES: [(i32, char, i32, i32, i32); 2] = [
    (190, 'a', 3000, 188, SAYHAS_BOX_EVISCERATOR),
    (191, 'b', 3001, 189, SAYHAS_BOX_SAYHAS_SEER),
];
fn mine(ctx: &QuestCtx) -> Option<(i32, char, i32, i32, i32)> {
    let class = ctx.player_class_id();
    CLASSES.into_iter().find(|(of, ..)| *of == class)
}
fn page(ctx: &QuestCtx, number: &str) -> Option<String> {
    mine(ctx).map(|(_, letter, ..)| format!("stig_q10557_{number}{letter}.htm"))
}
pub struct Q10557NewPowerWindsOfFate;

impl QuestScript for Q10557NewPowerWindsOfFate {
    fn id(&self) -> i32 {
        10557
    }

    fn name(&self) -> &'static str {
        "Q10557_NewPowerWindsOfFate"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10557_NewPowerWindsOfFate"
    }

    fn start_npcs(&self) -> &[i32] {
        &[STIG]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[STIG]
    }

    fn menu_select_npcs(&self) -> &[i32] {
        &[STIG, SERENIA]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() != 6 {
            Some(ctx.no_quest_html())
        } else if !ctx.other_quest_completed("Q10555_ChargeAtAntharas") {
            Some("stig_q10557_02.htm".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "quest_accept" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
                page(ctx, "04")
            }
            _ => None,
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "stig_q10557_01.htm",
            (_, _) if ctx.is_started() => {
                return page(ctx, "05");
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_menu_select(&self, ctx: &mut QuestCtx, ask: i32, reply: i32) {
        if !ctx.has_qs() {
            return;
        }
        if ask == self.id() && reply == 1 {
            ctx.show_html_file("stig_q10557_03.htm");
            return;
        }
        let Some((_, letter, button, class_id, gift)) = mine(ctx) else {
            return;
        };
        if !ctx.is_started() {
            return;
        }
        if ask == self.id() && reply == 280 {
            ctx.forward_script_event("FaeronVillage", "enterInstance");
            ctx.set_cond(if letter == 'a' { 2 } else { 3 }, false);
        } else if ask == AWAKENING_ASK && reply == button && ctx.cond() > 1 {
            ctx.exit_quest(false, true);
            super::q10556_forgotten_power_start_of_fate::change_balthus_class(ctx, class_id, gift);
        }
    }
}
