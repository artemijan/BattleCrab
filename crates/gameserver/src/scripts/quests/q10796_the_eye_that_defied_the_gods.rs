//! The Eye That Defied the Gods (10796) — port of
//! `dist/game/data/scripts/quests/Q10796_TheEyeThatDefiedTheGods/`: after
//! 10795, the Hermit has an Ertheia kill two hundred beasts of the valley at
//! the Wall of Argos, then seek out the Eye of Argos. F176: the start button
//! checks nothing; the port checks level and race.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED,
    Cond::{Levels, Race},
    StartRule, TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use crate::scripts::quests::q10416_in_search_of_the_eye_of_argos::MONSTERS;
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10796_TheEyeThatDefiedTheGods";

// NPCs
const HERMIT: i32 = 31616;
const EYE_OF_ARGOS: i32 = 31683;
pub(in crate::scripts) const MIN_LEVEL: i32 = 70;
pub(in crate::scripts) const MAX_LEVEL: i32 = 75;
pub(in crate::scripts) const ERTHEIA: i32 = 6;
const KILL_COUNT: &str = "KillCount";
const DEFEAT_THE_BEASTS_OF_THE_VALLEY_3: (i32, bool) = (579_611, true);

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (HERMIT, Created, "31616-01.htm"),
    (HERMIT, At(1), "31616-05.html"),
    (HERMIT, Completed, ALREADY_COMPLETED),
    (EYE_OF_ARGOS, At(2), "31683-01.html"),
    (EYE_OF_ARGOS, Completed, ALREADY_COMPLETED),
];

/// Who may take the quest.
const START: &[StartRule] = &[
    (Levels(MIN_LEVEL, MAX_LEVEL), "no_level.html"),
    (Race(ERTHEIA), "noErtheia.html"),
];

pub struct Q10796TheEyeThatDefiedTheGods;

impl QuestScript for Q10796TheEyeThatDefiedTheGods {
    fn id(&self) -> i32 {
        10796
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10796_TheEyeThatDefiedTheGods"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HERMIT]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HERMIT, EYE_OF_ARGOS]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31616-02.htm" | "31616-03.htm" => {}
            "31616-04.htm" => {
                ctx.accept_quest()?;
            }
            "31683-02.html"
                if ctx.is_started() && ctx.is_cond(2) && ctx.get_int(KILL_COUNT) >= 200 =>
            {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.add_exp_and_sp(178_732_196, 261);
                ctx.give_story_quest_reward();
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
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return;
        }
        let count = ctx.get_int(KILL_COUNT) + 1;
        ctx.set_var(KILL_COUNT, count.to_string());
        if count >= 200 {
            ctx.set_cond(0, false);
            ctx.set_cond(2, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log_begun(ctx, 1, DEFEAT_THE_BEASTS_OF_THE_VALLEY_3, KILL_COUNT)
    }
}
