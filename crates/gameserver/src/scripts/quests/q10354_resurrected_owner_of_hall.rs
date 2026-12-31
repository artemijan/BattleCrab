//! Resurrected Owner of Hall (10354) — port of
//! `dist/game/data/scripts/quests/Q10354_ResurrectedOwnerOfHall/`: the extreme
//! Octavis for Lydia, and his soul in a bottle. F176 on the start button.
//! F228: only the killer's party was counted, and 10704's second run paid
//! everything again.

use crate::game_loop::quests::tables::{
    ANY,
    Cond::{Finished, MinLevel},
    StartRule, TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use crate::scripts::quests::q10351_owner_of_hall;

pub const QUEST_NAME: &str = "Q10354_ResurrectedOwnerOfHall";

const LYDIA: i32 = 32892;
const OCTAVIS: i32 = 29212;
const BOTTLE_OF_OCTAVIS_SOUL: i32 = 34884;
const MIN_LEVEL: i32 = 95;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "32892-00.htm"),
    (Finished(q10351_owner_of_hall::QUEST_NAME), "32892-00a.htm"),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "32892-01.htm"),
    (ANY, At(2), "32892-06.html"),
    (ANY, Started, "32892-05.html"),
    (ANY, Completed, "Complete.html"),
];

pub struct Q10354ResurrectedOwnerOfHall;

impl QuestScript for Q10354ResurrectedOwnerOfHall {
    fn id(&self) -> i32 {
        10354
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10354_ResurrectedOwnerOfHall"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LYDIA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LYDIA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[OCTAVIS]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32892-02.htm" | "32892-03.htm" => {}
            "32892-04.htm" => {
                ctx.accept_quest()?;
            }
            "32892-07.html" if ctx.is_cond(2) => {
                // 10704 gives the quest again for the bottle alone.
                if ctx.memo_state() < 1 {
                    ctx.give_adena(23_655_000, false);
                    ctx.add_exp_and_sp(897_850_000, 215_484);
                }
                ctx.give_items(BOTTLE_OF_OCTAVIS_SOUL, 1);
                ctx.exit_quest(false, true);
                return Some(ctx.get_htm(event).replace("%name%", &ctx.player_name()));
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::advance_party_near_npc(ctx, true);
    }
}
