//! The Eye That Defied the Gods (10796) — port of
//! `dist/game/data/scripts/quests/Q10796_TheEyeThatDefiedTheGods/`: after
//! 10795, the Hermit has an Ertheia kill two hundred beasts of the valley at
//! the Wall of Argos, then seek out the Eye of Argos. F176: the start button
//! checks nothing; the port checks level and race.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10416_in_search_of_the_eye_of_argos::MONSTERS;
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10796_TheEyeThatDefiedTheGods";

// NPCs
const HERMIT: i32 = 31616;
const EYE_OF_ARGOS: i32 = 31683;
pub(in crate::scripts) const MIN_LEVEL: i32 = 70;
const MAX_LEVEL: i32 = 75;
const ERTHEIA: i32 = 6;
const KILL_COUNT: &str = "KillCount";
const DEFEAT_THE_BEASTS_OF_THE_VALLEY_3: i32 = 579611;

/// Level and race — the start conditions 10796 and 10797 share.
pub(in crate::scripts) fn ertheia_start_condition_html(ctx: &mut QuestCtx) -> Option<String> {
    if let Some(html) = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "no_level.html") {
        return Some(html);
    }
    (ctx.player_race() != ERTHEIA).then(|| "noErtheia.html".to_string())
}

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

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        ertheia_start_condition_html(ctx)
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31616-02.htm" | "31616-03.htm" => {}
            "31616-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "31683-02.html"
                if ctx.is_started() && ctx.is_cond(2) && ctx.get_int(KILL_COUNT) >= 200 =>
            {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.add_exp_and_sp(178732196, 261);
                ctx.give_story_quest_reward();
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let mut html = ctx.no_quest_html();
        if ctx.is_completed() {
            html = ctx.already_completed_html();
        } else if ctx.npc_id == HERMIT {
            if ctx.is_created() {
                html = "31616-01.htm".to_string();
            } else if ctx.is_cond(1) {
                html = "31616-05.html".to_string();
            }
        } else if ctx.is_started() && ctx.is_cond(2) {
            html = "31683-01.html".to_string();
        }
        Some(html)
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
        let count = ctx.get_int(KILL_COUNT);
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) || count == 0 {
            return Vec::new();
        }
        vec![(DEFEAT_THE_BEASTS_OF_THE_VALLEY_3, true, count)]
    }
}
