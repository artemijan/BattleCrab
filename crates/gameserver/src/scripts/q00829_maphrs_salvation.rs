//! Maphrs Salvation (829) — port of
//! `dist/game/data/scripts/quests/Q00829_MaphrsSalvation/`: A crate of the
//! goods sent to Gludin, found for Blacksmith Kluto, daily, from 100. F176 on
//! the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const BLACKSMITH_KLUTO: i32 = 34098;
const BLACKSMITH_KLUTO_FINISH: i32 = 34153;
const TRANSPORT_GOODS_NPC: i32 = 34102;
const TRASPORT_GOODS_ITEM: i32 = 46373;
const GLUDIN_HERO_REWARD: i32 = 46375;
const MIN_LEVEL: i32 = 100;

pub struct Q00829MaphrsSalvation;

impl QuestScript for Q00829MaphrsSalvation {
    fn id(&self) -> i32 {
        829
    }

    fn name(&self) -> &'static str {
        "Q00829_MaphrsSalvation"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00829_MaphrsSalvation"
    }

    fn start_npcs(&self) -> &[i32] {
        &[BLACKSMITH_KLUTO]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[BLACKSMITH_KLUTO, BLACKSMITH_KLUTO_FINISH]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[TRANSPORT_GOODS_NPC]
    }

    fn quest_items(&self) -> &[i32] {
        &[TRASPORT_GOODS_ITEM]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "34098-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34098-02.htm" | "34098-03.htm" => {}
            "34098-04.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34153-02.html" if ctx.is_cond(2) => {
                ctx.reward_items(GLUDIN_HERO_REWARD, 1);
                ctx.add_exp_and_sp(2175228000, 5220534);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            // Java: the finished-for-today page at either NPC, the new day's
            // offer only at the start NPC.
            if ctx.npc_id != BLACKSMITH_KLUTO || !ctx.is_now_available() {
                return Some("34098-06.html".to_string());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        // Java: the field NPC asks for the report at any step; its button
        // pays at cond 2 only.
        let page = match ctx.npc_id {
            BLACKSMITH_KLUTO if ctx.is_created() => "34098-01.htm",
            BLACKSMITH_KLUTO if ctx.is_started() => "34098-05.html",
            BLACKSMITH_KLUTO_FINISH if ctx.is_started() => "34153-01.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if !ctx.has_qs() || !ctx.is_cond(1) {
            return None;
        }
        let finder = ctx.player;
        for player in ctx.players_for_each(true, false) {
            ctx.retarget(player);
            if ctx.is_cond(1) {
                ctx.give_items(TRASPORT_GOODS_ITEM, 1);
                ctx.set_cond(2, true);
            }
        }
        ctx.retarget(finder);
        ctx.delete_npc();
        Some("34102-01.html".to_string())
    }
}
