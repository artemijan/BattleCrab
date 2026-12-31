//! The Corrupted Leader: His Truth (10307) — port of
//! `dist/game/data/scripts/quests/Q10307_TheCorruptedLeaderHisTruth/`:
//! Kimerian once more, and what he said is told to Naomi Kasheron and then to
//! Noeti Mimilead. F216.

use crate::game_loop::quests::tables::{
    Cond::{Finished, MinLevel},
    StartRule, TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript, process_script_event};
use crate::scripts::quest_kinds::kills;
use crate::scripts::quests::q10306_the_corrupted_leader::QUEST_NAME as CORRUPTED_LEADER;

pub const QUEST_NAME: &str = "Q10307_TheCorruptedLeaderHisTruth";

const NOETI_MIMILEAD: i32 = 32895;
const NAOMI_KASHERON: i32 = 32896;
/// Kimerian, and the one who lies dying.
const KIMERIAN: [i32; 2] = [25745, 25747];
const ENCHANT_ARMOR_R: i32 = 17527;
const MIN_LEVEL: i32 = 90;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "32896-03.html"),
    (Finished(CORRUPTED_LEADER), "32896-03.html"),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (NAOMI_KASHERON, Created, "32896-01.htm"),
    (NAOMI_KASHERON, At(1), "32896-05.htm"),
    (NAOMI_KASHERON, At(2), "32896-06.html"),
    (NAOMI_KASHERON, At(3), "32896-08.html"),
    (NAOMI_KASHERON, Completed, "32896-02.html"),
    (NOETI_MIMILEAD, At(3), "32895-01.html"),
];

pub struct Q10307TheCorruptedLeaderHisTruth;

impl QuestScript for Q10307TheCorruptedLeaderHisTruth {
    fn id(&self) -> i32 {
        10307
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10307_TheCorruptedLeaderHisTruth"
    }
    fn start_npcs(&self) -> &[i32] {
        &[NAOMI_KASHERON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[NAOMI_KASHERON, NOETI_MIMILEAD]
    }
    fn kill_npcs(&self) -> &[i32] {
        &KIMERIAN
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32895-02.html" | "32895-03.html" => {}
            "32896-04.htm" => {
                ctx.accept_quest()?;
            }
            // Java has no such event, and the button did nothing.
            "enter_instance" if ctx.is_cond(1) => {
                let (client_id, player) = (ctx.client_id, ctx.player);
                process_script_event(
                    ctx.world,
                    client_id,
                    player,
                    "KimerianCommon",
                    "enterInstance",
                );
                return None;
            }
            // The page's button leads to the page itself.
            "32896-07.html" if ctx.is_cond(2) => {
                return Some(ctx.get_htm(event).replace("32896-07.html", "32896-08.html"));
            }
            "32896-08.html" if ctx.is_cond(2) => ctx.set_cond(3, true),
            "32895-04.html" if ctx.is_cond(3) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.add_exp_and_sp(11_779_522, 2_827);
                ctx.give_items(ENCHANT_ARMOR_R, 5);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::advance(ctx, 1);
    }
}
