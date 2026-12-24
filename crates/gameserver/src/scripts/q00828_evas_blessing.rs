//! Evas Blessing (828) — port of
//! `dist/game/data/scripts/quests/Q00828_EvasBlessing/`: Twenty captives of
//! Gludin freed for Adonius, daily, from 100. F176 on the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const ADONIUS: i32 = 34097;
const ADONIUS_FINISH: i32 = 34152;
const CAPTIVES: [i32; 32] = [
    34104, 34105, 34106, 34107, 34108, 34109, 34110, 34111, 34112, 34113, 34114, 34115, 34116,
    34117, 34118, 34119, 34120, 34121, 34122, 34123, 34124, 34125, 34126, 34127, 34128, 34129,
    34130, 34131, 34132, 34133, 34134, 34135,
];
const GLUDIN_HERO_REWARD: i32 = 46375;
const MIN_LEVEL: i32 = 100;
const RESCUING_CAPTIVES: i32 = 82811;
const WHAT_WHO_ARE_YOU: i32 = 1802979;
const WE_MUST_ALERT_THE_COMMANDER_ABOUT_THESE_INTRUDERS: i32 = 1802980;
const ALERT_EVERYONE: i32 = 1802981;

const CAPTIVES_TEXT: [i32; 3] = [
    WHAT_WHO_ARE_YOU,
    WE_MUST_ALERT_THE_COMMANDER_ABOUT_THESE_INTRUDERS,
    ALERT_EVERYONE,
];
pub struct Q00828EvasBlessing;

impl QuestScript for Q00828EvasBlessing {
    fn id(&self) -> i32 {
        828
    }

    fn name(&self) -> &'static str {
        "Q00828_EvasBlessing"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00828_EvasBlessing"
    }

    fn start_npcs(&self) -> &[i32] {
        &[ADONIUS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[ADONIUS, ADONIUS_FINISH]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &CAPTIVES
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "34097-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34097-02.htm" | "34097-03.htm" => {}
            "34097-04.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34152-02.html" if ctx.is_cond(2) => {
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
            if ctx.npc_id != ADONIUS || !ctx.is_now_available() {
                return Some("34097-06.html".to_string());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        // Java: the field NPC asks for the report at any step; its button
        // pays at cond 2 only.
        let page = match ctx.npc_id {
            ADONIUS if ctx.is_created() => "34097-01.htm",
            ADONIUS if ctx.is_started() => "34097-05.html",
            ADONIUS_FINISH if ctx.is_started() => "34152-01.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(1) {
            return Vec::new();
        }
        vec![(RESCUING_CAPTIVES, true, ctx.memo_state())]
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if !ctx.has_qs() || !ctx.is_cond(1) {
            return None;
        }
        let rescuer = ctx.player;
        for player in ctx.players_for_each(true, false) {
            ctx.retarget(player);
            if !ctx.is_cond(1) {
                continue;
            }
            let freed = ctx.memo_state() + 1;
            ctx.set_memo_state(freed);
            if freed >= 20 {
                ctx.set_cond(2, true);
            }
            ctx.send_npc_log_list();
        }
        ctx.retarget(rescuer);
        let line = CAPTIVES_TEXT[ctx.roll(3) as usize];
        ctx.npc_say(line);
        ctx.delete_npc();
        Some(format!("captive-0{}.html", 1 + ctx.roll(3)))
    }
}
