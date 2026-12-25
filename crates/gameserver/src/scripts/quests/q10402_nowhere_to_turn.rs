//! Nowhere to Turn (10402) — port of
//! `dist/game/data/scripts/quests/Q10402_NowhereToTurn/`: Eblune's hundred
//! Forsaken Plains kills.
//!
//! F176: Eblune's start button checks nothing; the port checks his offer.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10402_NowhereToTurn";

const EBLUNE: i32 = 33865;
pub(in crate::scripts) const FORSAKEN_PLAINS_MONSTERS: [i32; 8] = [
    20679, // Marsh Stalker
    20680, // Marsh Drake
    21017, // Fallen Orc
    21018, // Ancient Gargoyle
    21019, // Fallen Orc Archer
    21020, // Fallen Orc Shaman
    21021, // Sharp Talon Tiger
    21022, // Fallen Orc Captain
];

const MIN_LEVEL: i32 = 56;
const MAX_LEVEL: i32 = 61;
const ERTHEIA: i32 = 6;
const KILLED_COUNT: &str = "KILLED_COUNT";
const ELIMINATE_MONSTERS_IN_THE_FORSAKEN_PLAINS: i32 = 540211;

pub struct Q10402NowhereToTurn;

impl QuestScript for Q10402NowhereToTurn {
    fn id(&self) -> i32 {
        10402
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10402_NowhereToTurn"
    }
    fn start_npcs(&self) -> &[i32] {
        &[EBLUNE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[EBLUNE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &FORSAKEN_PLAINS_MONSTERS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some("33865-08.html".to_string());
        }
        ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33865-09.htm")
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33865-02.htm" | "33865-03.htm" => {}
            "33865-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33865-07.html" if ctx.is_cond(2) => {
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(9115741, 1315);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        Some(if ctx.is_created() {
            "33865-01.htm".to_string()
        } else if ctx.is_started() {
            if ctx.is_cond(1) {
                "33865-05.html"
            } else {
                "33865-06.html"
            }
            .to_string()
        } else {
            ctx.already_completed_html()
        })
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return;
        }
        let mut count = ctx.get_int(KILLED_COUNT);
        if count < 100 {
            count += 1;
            ctx.set_var(KILLED_COUNT, count.to_string());
            ctx.play_sound(quest_sounds::ITEMGET);
        }
        if count == 100 {
            ctx.set_cond(2, true);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return Vec::new();
        }
        vec![(
            ELIMINATE_MONSTERS_IN_THE_FORSAKEN_PLAINS,
            true,
            ctx.get_int(KILLED_COUNT),
        )]
    }
}
