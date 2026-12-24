//! Temple Champion - 1 (137) — port of
//! `dist/game/data/scripts/quests/Q00137_TempleChampionPart1/`: Sylvain, at
//! the Temple of Einhasad in Giran, wants thirty Fragments, then the
//! Executor's and Missionary's badges from 134 and 135.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00137_TempleChampionPart1";

const SYLVAIN: i32 = 30070;
const MOBS: [i32; 8] = [
    20055, // Monster Eye Watchman
    20147, // Hobgoblin
    20265, // Monster Eye Searcher
    20224, // Ol Mahum Ranger
    20205, // Dire Wolf
    20203, // Dion Grizzly
    20291, // Enku Orc Hero
    20292, // Enku Orc Shaman
];
// Items
const FRAGMENT: i32 = 10340;
const EXECUTOR: i32 = 10334;
const MISSIONARY: i32 = 10339;

const MIN_LEVEL: i32 = 35;
const MAX_LEVEL: i32 = 41;

pub struct Q00137TempleChampionPart1;

impl QuestScript for Q00137TempleChampionPart1 {
    fn id(&self) -> i32 {
        137
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00137_TempleChampionPart1"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SYLVAIN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SYLVAIN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MOBS
    }
    fn quest_items(&self) -> &[i32] {
        &[FRAGMENT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            return Some("30070-17.html".to_string());
        }
        if !ctx.other_quest_completed("Q00134_TempleMissionary")
            || !ctx.other_quest_completed("Q00135_TempleExecutor")
        {
            return Some("30070-18.html".to_string());
        }
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        match event {
            "30070-02.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            // Round 5: Java sets the step at any cond, which at cond 3 skips
            // the hand-in; the pages belong to cond 1.
            "30070-05.html" if ctx.is_cond(1) => ctx.set_var("talk", "1"),
            "30070-06.html" if ctx.is_cond(1) => ctx.set_var("talk", "2"),
            "30070-08.html" if ctx.is_cond(1) => {
                ctx.unset("talk");
                ctx.set_cond(2, true);
            }
            // Round 5: and only once the fragments are handed in.
            "30070-16.html"
                if ctx.is_cond(3)
                    && ctx.get_int("talk") == 1
                    && ctx.quest_items_count(EXECUTOR) > 0
                    && ctx.quest_items_count(MISSIONARY) > 0 =>
            {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.take_items(EXECUTOR, -1);
                ctx.take_items(MISSIONARY, -1);
                ctx.give_adena(69146, true);
                if ctx.player_level() < MAX_LEVEL {
                    ctx.add_exp_and_sp(219975, 20);
                }
                ctx.exit_quest(false, true);
            }
            _ => {}
        }
        Some(event.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_cond(2) || ctx.quest_items_count(FRAGMENT) >= 30 {
            return;
        }
        ctx.give_items(FRAGMENT, 1);
        if ctx.quest_items_count(FRAGMENT) >= 30 {
            ctx.set_cond(3, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_created() {
            return Some("30070-01.htm".to_string());
        }
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match ctx.cond() {
            1 => match ctx.get_int("talk") {
                1 => "30070-05.html",
                2 => "30070-06.html",
                _ => "30070-03.html",
            },
            2 => "30070-08.html",
            3 if ctx.get_int("talk") == 1 => "30070-10.html",
            3 if ctx.quest_items_count(FRAGMENT) >= 30 => {
                ctx.set_var("talk", "1");
                ctx.take_items(FRAGMENT, -1);
                "30070-09.html"
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
