//! Not a Traitor (10395) — port of
//! `dist/game/data/scripts/quests/Q10395_NotATraitor/`: Leo wants fifty Oel
//! Mahums (three kills in four count), and Kelios pays.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10395_NotATraitor";

const LEO: i32 = 33863;
const KELIOS: i32 = 33862;
const MONSTERS: [i32; 4] = [
    20161, // Oel Mahum
    20575, // Oel Mahum Warrior
    20576, // Oel Mahum Shaman
    21261, // Ol Mahum Transcender
];

const MIN_LEVEL: i32 = 46;
const MAX_LEVEL: i32 = 52;
const ERTHEIA: i32 = 6;
const ELIMINATE_THE_OEL_MAHUM_MONSTERS: i32 = 539511;

pub struct Q10395NotATraitor;

impl QuestScript for Q10395NotATraitor {
    fn id(&self) -> i32 {
        10395
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10395_NotATraitor"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LEO]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LEO, KELIOS]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some("33863-06.html".to_string());
        }
        if let Some(html) = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33863-05.htm") {
            return Some(html);
        }
        (!ctx.other_quest_completed(crate::scripts::quests::q10394_mutual_benefit::QUEST_NAME))
            .then(|| "33863-05.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33863-02.htm" | "33863-03.htm" => Some(event.to_string()),
            "33863-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                Some(event.to_string())
            }
            "33862-03.html" if ctx.is_cond(2) => {
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(8419210, 907);
                }
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs() && ctx.is_started() && ctx.is_cond(1) && ctx.roll(100) < 75 {
            let killed = ctx.get_int("killedMonsters") + 1;
            ctx.set_var("killedMonsters", killed.to_string());
            ctx.play_sound(quest_sounds::ITEMGET);
            if killed == 50 {
                ctx.set_cond(2, true);
            }
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let leo = ctx.npc_id == LEO;
        let page = if ctx.is_created() {
            leo.then_some("33863-01.htm")
        } else if ctx.is_started() {
            match ctx.cond() {
                1 => Some(if leo { "33863-04.htm" } else { "33862-01.html" }),
                2 => Some(if leo { "33863-04.htm" } else { "33862-02.html" }),
                _ => None,
            }
        } else if leo {
            return Some(ctx.already_completed_html());
        } else {
            None
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_started() || !ctx.is_cond(1) {
            return Vec::new();
        }
        vec![(
            ELIMINATE_THE_OEL_MAHUM_MONSTERS,
            true,
            ctx.get_int("killedMonsters"),
        )]
    }
}
