//! An Orc in Love (10761) — port of
//! `dist/game/data/scripts/quests/Q10761_AnOrcInLove/`: Vorbos wants thirty
//! Turek Orcs dead.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10751_winds_of_fate_encounters::ERTHEIA;
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10761_AnOrcInLove";

// NPC
const VORBOS: i32 = 33966;
// Monsters
const MONSTERS: [i32; 9] = [
    20494, // Turek War Hound
    20495, // Turek Orc Prefect
    20496, // Turek Orc Archer
    20497, // Turek Orc Skirmisher
    20498, // Turek Orc Supplier
    20499, // Turek Orc Footman
    20500, // Turek Orc Sentinel
    20501, // Turek Orc Priest
    20546, // Turek Orc Elder
];

const MIN_LEVEL: i32 = 30;
const KILL_COUNT_VAR: &str = "KillCount";
const KILL_TUREK_ORCS: i32 = 576111;

pub struct Q10761AnOrcInLove;

impl QuestScript for Q10761AnOrcInLove {
    fn id(&self) -> i32 {
        10761
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10761_AnOrcInLove"
    }
    fn start_npcs(&self) -> &[i32] {
        &[VORBOS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[VORBOS]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() != ERTHEIA || ctx.player_level() < MIN_LEVEL {
            return Some("33966-00.htm".to_string());
        }
        None
    }

    /// As in Java, the reward page shows even when its cond is not met.
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33966-02.htm" | "33966-03.htm" | "33966-04.htm" => {}
            "33966-05.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33966-08.html" => {
                if ctx.is_cond(2) {
                    ctx.give_story_quest_reward();
                    ctx.add_exp_and_sp(706841, 85);
                    ctx.exit_quest(false, true);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_cond(1) {
            return;
        }
        ctx.play_sound(quest_sounds::ITEMGET);
        let kills = ctx.get_int(KILL_COUNT_VAR);
        if kills < 30 {
            ctx.set_var(KILL_COUNT_VAR, (kills + 1).to_string());
            if kills + 1 >= 30 {
                ctx.set_cond(2, true);
            }
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let html = if ctx.is_created() {
            "33966-01.htm".to_string()
        } else if ctx.is_started() {
            if ctx.is_cond(1) {
                "33966-06.html"
            } else {
                "33966-07.html"
            }
            .to_string()
        } else {
            ctx.already_completed_html()
        };
        Some(html)
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        let kills = ctx.get_int(KILL_COUNT_VAR);
        if ctx.is_cond(1) && kills > 0 {
            return vec![(KILL_TUREK_ORCS, true, kills)];
        }
        Vec::new()
    }
}
