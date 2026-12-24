//! Sayhas Scheme (831) — port of
//! `dist/game/data/scripts/quests/Q00831_SayhasScheme/`: Ten fragments of the
//! marks on the revolutionaries' altars for Yuyuria, daily, from 100. F176 on
//! the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const YUYURIA: i32 = 34100;
const YUYURIA_FINISH: i32 = 34155;
const ALTAR: i32 = 34103;
const DESTROYED_MARK_FRAGMENT: i32 = 46374;
const GLUDIN_HERO_REWARD: i32 = 46375;
const MIN_LEVEL: i32 = 100;

pub struct Q00831SayhasScheme;

impl QuestScript for Q00831SayhasScheme {
    fn id(&self) -> i32 {
        831
    }

    fn name(&self) -> &'static str {
        "Q00831_SayhasScheme"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00831_SayhasScheme"
    }

    fn start_npcs(&self) -> &[i32] {
        &[YUYURIA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[YUYURIA, YUYURIA_FINISH]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[ALTAR]
    }

    fn quest_items(&self) -> &[i32] {
        &[DESTROYED_MARK_FRAGMENT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "34100-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34100-02.htm" | "34100-03.htm" => {}
            "34100-04.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34155-02.html" if ctx.is_cond(2) => {
                ctx.reward_items(GLUDIN_HERO_REWARD, 1);
                ctx.add_exp_and_sp(2422697985, 5814450);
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
            if ctx.npc_id != YUYURIA || !ctx.is_now_available() {
                return Some("34100-06.html".to_string());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        // Java: the field NPC asks for the report at any step; its button
        // pays at cond 2 only.
        let page = match ctx.npc_id {
            YUYURIA if ctx.is_created() => "34100-01.htm",
            YUYURIA if ctx.is_started() => "34100-05.html",
            YUYURIA_FINISH if ctx.is_started() => "34155-01.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, false) {
            if !ctx.in_range_of_npc(player, range, true) {
                continue;
            }
            ctx.retarget(player);
            if ctx.is_cond(1) && ctx.give_item_randomly(DESTROYED_MARK_FRAGMENT, 1, 10, 1.0, true) {
                ctx.set_cond(2, true);
            }
        }
    }
}
