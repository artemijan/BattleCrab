//! The Voice Of Authority (10389) — port of
//! `dist/game/data/scripts/quests/Q10389_TheVoiceOfAuthority/`: thirty pagans
//! of the anteroom for Razden, once, from 97 after "Conspiracy Behind Door".
//! F176 on the start button. F237: the pay was there for the button alone.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY,
    Cond::{Finished, MinLevel},
    NO_QUEST, StartRule, TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use network::server_packets::quest_sounds;

const RADZEN: i32 = 33803;
const MONSTERS: [i32; 10] = [
    22139, 22140, 22141, 22142, 22144, 22145, 22147, 22148, 22154, 22155,
];
const MIN_LEVEL: i32 = 97;
const KILL_COUNT_VAR: &str = "KillCount";
const ELIMINATE_THE_PAGANS_IN_THE_ANTEROOM: (i32, bool) = (538951, true);

/// Who may take the quest.
const START: &[StartRule] = &[
    // `addCondMinLevel(MIN_LEVEL, getNoQuestMsg(null))`: the no-quest
    // page answers first, so the talk's own `no_level.html` never
    // shows.
    (Finished("Q10388_ConspiracyBehindDoor"), "no_quest.html"),
    (MinLevel(MIN_LEVEL), NO_QUEST),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "start.htm"),
    (ANY, At(1), "notcollected.html"),
    (ANY, At(2), "collected.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10389TheVoiceOfAuthority;

impl QuestScript for Q10389TheVoiceOfAuthority {
    fn id(&self) -> i32 {
        10389
    }

    fn name(&self) -> &'static str {
        "Q10389_TheVoiceOfAuthority"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10389_TheVoiceOfAuthority"
    }

    fn start_npcs(&self) -> &[i32] {
        &[RADZEN]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[RADZEN]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        match event {
            "accepted.html" => {
                ctx.accept_quest()?;
            }
            "endquest.html" if ctx.is_cond(2) => {
                ctx.give_adena(1_302_720, true);
                ctx.give_items(8067, 1);
                ctx.add_exp_and_sp(592_767_000, 142_264);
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
        if !ctx.has_qs() {
            return;
        }
        if !ctx.is_cond(1) {
            return;
        }
        let killed = ctx.get_int(KILL_COUNT_VAR) + 1;
        ctx.set_var(KILL_COUNT_VAR, killed.to_string());
        if killed >= 30 {
            ctx.set_cond(2, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log_begun(ctx, 1, ELIMINATE_THE_PAGANS_IN_THE_ANTEROOM, KILL_COUNT_VAR)
    }
}
