//! The Way Of The Giants Pawn (830) — port of
//! `dist/game/data/scripts/quests/Q00830_TheWayOfTheGiantsPawn/`: Forty-five
//! of the revolutionaries' elite soldiers for Yeniche, daily, from 100. F176
//! on the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const YENICHE: i32 = 34099;
const YENICHE_FINISH: i32 = 34154;
const UNIT_ELITE_SOLDIER: [i32; 32] = [
    23616, 23617, 23618, 23619, 23620, 23621, 23622, 23623, 23624, 23625, 23626, 23627, 23628,
    23629, 23630, 23631, 23632, 23633, 23634, 23635, 23636, 23637, 23638, 23639, 23640, 23641,
    23642, 23643, 23644, 23645, 23646, 23647,
];
const GLUDIN_HERO_REWARD: i32 = 46375;
const MIN_LEVEL: i32 = 100;
const DEFEAT_THE_ELITE_SOLDIERS_OF_THE_REVOLUTIONARIES: i32 = 83011;

pub struct Q00830TheWayOfTheGiantsPawn;

impl QuestScript for Q00830TheWayOfTheGiantsPawn {
    fn id(&self) -> i32 {
        830
    }

    fn name(&self) -> &'static str {
        "Q00830_TheWayOfTheGiantsPawn"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00830_TheWayOfTheGiantsPawn"
    }

    fn start_npcs(&self) -> &[i32] {
        &[YENICHE]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[YENICHE, YENICHE_FINISH]
    }

    fn kill_npcs(&self) -> &[i32] {
        &UNIT_ELITE_SOLDIER
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "34099-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34099-02.htm" | "34099-03.htm" => {}
            "34099-04.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34154-02.html" if ctx.is_cond(2) => {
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
            if ctx.npc_id != YENICHE || !ctx.is_now_available() {
                return Some("34099-06.html".to_string());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        // Java: the field NPC asks for the report at any step; its button
        // pays at cond 2 only.
        let page = match ctx.npc_id {
            YENICHE if ctx.is_created() => "34099-01.htm",
            YENICHE if ctx.is_started() => "34099-05.html",
            YENICHE_FINISH if ctx.is_started() => "34154-01.html",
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
            if !ctx.is_cond(1) {
                continue;
            }
            let killed = ctx.memo_state() + 1;
            ctx.set_memo_state(killed);
            if killed >= 45 {
                ctx.set_cond(2, true);
            }
            ctx.send_npc_log_list();
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(1) {
            return Vec::new();
        }
        vec![(
            DEFEAT_THE_ELITE_SOLDIERS_OF_THE_REVOLUTIONARIES,
            true,
            ctx.memo_state(),
        )]
    }
}
