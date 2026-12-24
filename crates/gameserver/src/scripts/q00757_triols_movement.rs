//! Triol's Movement (757) — port of
//! `dist/game/data/scripts/quests/Q00757_TriolsMovement/`: A hundred pagan
//! totems of the Pagan Temple for Radzen, and up to three hundred souls for
//! more, daily, from 97. F176 on the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const RADZEN: i32 = 33803;
const MOBS: [i32; 12] = [
    22139, 22140, 22141, 22144, 22146, 22147, 22152, 22153, 22154, 22155, 23278, 23283,
];
const PAGAN_TOTEM: i32 = 36230;
const PAGAN_SOUL: i32 = 36231;
const DIVINE_BOX: i32 = 36232;
const ADENA: i32 = 57;
const MIN_LEVEL: i32 = 97;

pub struct Q00757TriolsMovement;

impl QuestScript for Q00757TriolsMovement {
    fn id(&self) -> i32 {
        757
    }

    fn name(&self) -> &'static str {
        "Q00757_TriolsMovement"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00757_TriolsMovement"
    }

    fn start_npcs(&self) -> &[i32] {
        &[RADZEN]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[RADZEN]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MOBS
    }

    fn quest_items(&self) -> &[i32] {
        &[PAGAN_TOTEM, PAGAN_SOUL]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "no_level.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "start1.htm" | "start2.htm" | "continue.html" | "endquest1.html" => {}
            "accepted.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "endquest.html" if ctx.quest_items_count(PAGAN_TOTEM) >= 100 => {
                let share = 1 + (ctx.quest_items_count(PAGAN_SOUL) / 100).min(3);
                ctx.add_exp_and_sp(3_015_185_490 * share, 7_236_360 * share);
                ctx.give_items(DIVINE_BOX, share);
                ctx.give_items(ADENA, 745_929 * share);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some("restart.htm".to_string());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "start.htm",
            (_, 1) if ctx.is_started() => "notcollected.html",
            (_, 2) if ctx.is_started() => "collected.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if !ctx.is_started() {
            return;
        }
        ctx.give_item_randomly(PAGAN_TOTEM, 1, 100, 0.5, true);
        ctx.give_item_randomly(PAGAN_SOUL, 1, 300, 0.3, true);
        if ctx.is_cond(1) && ctx.quest_items_count(PAGAN_TOTEM) >= 100 {
            ctx.set_cond(2, true);
        }
    }
}
