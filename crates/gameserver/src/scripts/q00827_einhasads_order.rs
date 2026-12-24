//! Einhasads Order (827) — port of
//! `dist/game/data/scripts/quests/Q00827_EinhasadsOrder/`: Thirty pieces of
//! the revolutionaries' marks for Sir Klaus Vasper, who pays in the field,
//! daily, from 100. F176 on the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const SIR_KLAUS_VASPER: i32 = 34096;
const SIR_KLAUS_VASPER_FINISH: i32 = 34151;
const UNIT_ELITE_SOLDIER: [i32; 32] = [
    23616, 23617, 23618, 23619, 23620, 23621, 23622, 23623, 23624, 23625, 23626, 23627, 23628,
    23629, 23630, 23631, 23632, 23633, 23634, 23635, 23636, 23637, 23638, 23639, 23640, 23641,
    23642, 23643, 23644, 23645, 23646, 23647,
];
const REVOLUTIONARIES_MARK_PIECE: i32 = 46372;
const GLUDIN_HERO_REWARD: i32 = 46375;
const MIN_LEVEL: i32 = 100;

pub struct Q00827EinhasadsOrder;

impl QuestScript for Q00827EinhasadsOrder {
    fn id(&self) -> i32 {
        827
    }

    fn name(&self) -> &'static str {
        "Q00827_EinhasadsOrder"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00827_EinhasadsOrder"
    }

    fn start_npcs(&self) -> &[i32] {
        &[SIR_KLAUS_VASPER]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[SIR_KLAUS_VASPER, SIR_KLAUS_VASPER_FINISH]
    }

    fn kill_npcs(&self) -> &[i32] {
        &UNIT_ELITE_SOLDIER
    }

    fn quest_items(&self) -> &[i32] {
        &[REVOLUTIONARIES_MARK_PIECE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "34096-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34096-02.htm" | "34096-03.htm" => {}
            "34096-04.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34151-02.html" if ctx.is_cond(2) => {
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
            if ctx.npc_id != SIR_KLAUS_VASPER || !ctx.is_now_available() {
                return Some("34096-06.html".to_string());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        // Java: the field NPC asks for the report at any step; its button
        // pays at cond 2 only.
        let page = match ctx.npc_id {
            SIR_KLAUS_VASPER if ctx.is_created() => "34096-01.htm",
            SIR_KLAUS_VASPER if ctx.is_started() => "34096-05.html",
            SIR_KLAUS_VASPER_FINISH if ctx.is_started() => "34151-01.html",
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
            if ctx.is_cond(1)
                && ctx.give_item_randomly(REVOLUTIONARIES_MARK_PIECE, 1, 30, 1.0, true)
            {
                ctx.set_cond(2, true);
            }
        }
    }
}
