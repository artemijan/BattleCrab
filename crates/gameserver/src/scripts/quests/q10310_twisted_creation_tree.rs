//! Twisted Creation Tree (10310) — port of
//! `dist/game/data/scripts/quests/Q10310_TwistedCreationTree/`: Selina sends
//! the player to Horpina, who wants ten each of five of the Garden of
//! Genesis' creatures dead. F216.

use crate::game_loop::quests::tables::{
    ANY,
    Cond::{Finished, MinLevel},
    StartRule, TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use crate::scripts::quests::q10302_unsettling_shadow_and_rumors::{
    QUEST_NAME as SHADOW_AND_RUMORS, chosen_stone,
};

pub const QUEST_NAME: &str = "Q10310_TwistedCreationTree";

const SELINA: i32 = 33032;
const HORPINA: i32 = 33031;
/// Garden Sentry, Scout, Commander, Outdoor Gardener and Destroyer.
const CREATURES: [i32; 5] = [22947, 22948, 22949, 22950, 22951];
const KILLS_NEEDED: i32 = 10;
const MIN_LEVEL: i32 = 90;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "33032-00.htm"),
    (Finished(SHADOW_AND_RUMORS), "33032-00.htm"),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (SELINA, Created, "33032-01.htm"),
    (SELINA, At(1), "33032-05.html"),
    (SELINA, Started, "33032-06.html"),
    (HORPINA, At(1), "33031-01.html"),
    (HORPINA, At(2), "33031-04.html"),
    (HORPINA, At(3), "33031-05.html"),
    (ANY, Completed, "complete.html"),
];

pub struct Q10310TwistedCreationTree;

impl QuestScript for Q10310TwistedCreationTree {
    fn id(&self) -> i32 {
        10310
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10310_TwistedCreationTree"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SELINA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SELINA, HORPINA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &CREATURES
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33032-02.htm" | "33032-03.htm" | "33032-07.html" | "33031-02.html"
            | "33031-06.html" => {}
            "33032-04.htm" => {
                ctx.accept_quest()?;
            }
            "33031-03.html" if ctx.is_cond(1) => ctx.set_cond(2, true),
            _ => {
                let stone = chosen_stone(event)?;
                if !ctx.is_cond(3) {
                    return None;
                }
                ctx.give_adena(3_424_540, false);
                ctx.give_items(stone, 11);
                ctx.add_exp_and_sp(50_178_765, 12_042);
                ctx.exit_quest(false, true);
                return Some("33031-07.html".to_string());
            }
        }
        Some(event.to_string())
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::advance_by_one_of(ctx, 2, (&CREATURES, KILLS_NEEDED), true);
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log_each(ctx, 2, &CREATURES)
    }
}
