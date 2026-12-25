//! Crossing Fate (10797) — port of
//! `dist/game/data/scripts/quests/Q10797_CrossingFate/`: after 10796, the
//! Eye of Argos has an Ertheia kill a hundred beasts of the valley and then
//! Daimon the White-Eyed. F176: the start button checks nothing; the port
//! checks level, race and 10796.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10416_in_search_of_the_eye_of_argos::MONSTERS;
use crate::scripts::quests::q10796_the_eye_that_defied_the_gods::{
    MIN_LEVEL, ertheia_start_condition_html,
};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10797_CrossingFate";

// NPCs
const EYE_OF_ARGOS: i32 = 31683;
const DAIMON_THE_WHITE_EYED: i32 = 27499;
const KILL_COUNT: &str = "KillCount";
const DEFEAT_THE_BEASTS_OF_THE_VALLEY_4: i32 = 579711;
/// The valley's beasts and Daimon.
const KILL_NPCS: [i32; 9] = {
    let mut ids = [DAIMON_THE_WHITE_EYED; 9];
    let mut i = 0;
    while i < 8 {
        ids[i] = MONSTERS[i];
        i += 1;
    }
    ids
};

pub struct Q10797CrossingFate;

impl QuestScript for Q10797CrossingFate {
    fn id(&self) -> i32 {
        10797
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10797_CrossingFate"
    }
    fn start_npcs(&self) -> &[i32] {
        &[EYE_OF_ARGOS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[EYE_OF_ARGOS]
    }
    fn kill_npcs(&self) -> &[i32] {
        &KILL_NPCS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        ertheia_start_condition_html(ctx).or_else(|| {
            (!ctx.other_quest_completed(
                crate::scripts::quests::q10796_the_eye_that_defied_the_gods::QUEST_NAME,
            ))
            .then(|| "restriction.html".to_string())
        })
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31683-02.htm" | "31683-03.htm" => {}
            "31683-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "31683-07.html" if ctx.is_started() && ctx.is_cond(3) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.add_exp_and_sp(306167814, 653);
                ctx.give_story_quest_reward();
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        Some(if ctx.is_created() {
            "31683-01.htm".to_string()
        } else if ctx.is_started() && ctx.cond() < 3 {
            "31683-05.html".to_string()
        } else if ctx.is_started() {
            "31683-06.html".to_string()
        } else {
            ctx.already_completed_html()
        })
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() {
            return;
        }
        if ctx.npc_id == DAIMON_THE_WHITE_EYED {
            if ctx.is_cond(2) {
                ctx.set_cond(3, true);
            }
            return;
        }
        if !ctx.is_cond(1) {
            return;
        }
        let count = ctx.get_int(KILL_COUNT) + 1;
        ctx.set_var(KILL_COUNT, count.to_string());
        if count >= 100 {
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
        vec![(DEFEAT_THE_BEASTS_OF_THE_VALLEY_4, true, count)]
    }
}
