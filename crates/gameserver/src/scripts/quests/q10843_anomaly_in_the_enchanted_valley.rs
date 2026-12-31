//! Anomaly In The Enchanted Valley (10843) — port of
//! `dist/game/data/scripts/quests/Q10843_AnomalyInTheEnchantedValley/`:
//! Cronos' worry about the Enchanted Valley, carried to Mimyu, once, from 100.
//! F176 on the start button. F237: the last button paid at any step.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY,
    Cond::MinLevel,
    StartRule, TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

const CRONOS: i32 = 30610;
const MIMYU: i32 = 30747;
const SOE: i32 = 46257;
const MIN_LEVEL: i32 = 100;
const TALK_TO_MIMYU: i32 = 584_305;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "30610-00.htm")];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (CRONOS, Created, "30610-01.htm"),
    (CRONOS, At(1), "30610-06.html"),
    (MIMYU, At(1), "30747-01.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10843AnomalyInTheEnchantedValley;

impl QuestScript for Q10843AnomalyInTheEnchantedValley {
    fn id(&self) -> i32 {
        10843
    }

    fn name(&self) -> &'static str {
        "Q10843_AnomalyInTheEnchantedValley"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10843_AnomalyInTheEnchantedValley"
    }

    fn start_npcs(&self) -> &[i32] {
        &[CRONOS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[CRONOS, MIMYU]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30610-02.htm" | "30610-03.htm" | "30610-04.htm" | "30747-02.html" => {}
            "30610-05.htm" => {
                if ctx.accept_quest()? {
                    ctx.give_items(SOE, 1);
                }
                ctx.send_screen_message_npc_string(TALK_TO_MIMYU, 2, 8000);
            }
            "30747-03.html" if ctx.is_cond(1) => {
                ctx.give_items(SOE, 3);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }
}
