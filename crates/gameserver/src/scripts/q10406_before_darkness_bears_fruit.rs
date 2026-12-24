//! Before Darkness Bears Fruit (10406) — port of
//! `dist/game/data/scripts/quests/Q10406_BeforeDarknessBearsFruit/`: after
//! Kartia's Seed, Shuvann wants ten of Kartia's flowers cut down. F176: the
//! start button checks nothing; the port checks race, level and 10405.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10406_BeforeDarknessBearsFruit";

const SHUVANN: i32 = 33867;
const KARTIAS_FLOWER: i32 = 19470;
const MIN_LEVEL: i32 = 61;
const MAX_LEVEL: i32 = 65;
const ERTHEIA: i32 = 6;
const KILLED_COUNT: &str = "KILLED_COUNT";

pub struct Q10406BeforeDarknessBearsFruit;

impl QuestScript for Q10406BeforeDarknessBearsFruit {
    fn id(&self) -> i32 {
        10406
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10406_BeforeDarknessBearsFruit"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SHUVANN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SHUVANN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[KARTIAS_FLOWER]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some("33867-08.html".to_string());
        }
        if let Some(html) = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33867-09.htm") {
            return Some(html);
        }
        (!ctx.other_quest_completed(super::q10405_kartias_seed::QUEST_NAME))
            .then(|| "33867-09.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33867-02.htm" | "33867-03.htm" => {}
            "33867-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33867-07.html" if ctx.is_started() && ctx.is_cond(2) => {
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(13561681, 750);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        Some(if ctx.is_created() {
            "33867-01.htm".to_string()
        } else if ctx.is_started() {
            if ctx.is_cond(1) {
                "33867-05.html"
            } else {
                "33867-06.html"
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
        if count < 10 {
            count += 1;
            ctx.set_var(KILLED_COUNT, count.to_string());
            ctx.play_sound(quest_sounds::ITEMGET);
        }
        if count == 10 {
            ctx.set_cond(2, true);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return Vec::new();
        }
        vec![(KARTIAS_FLOWER, false, ctx.get_int(KILLED_COUNT))]
    }
}
