//! Reconnaissance at Dragon Valley (10800) — port of
//! `dist/game/data/scripts/quests/Q10800_ReconnaissanceAtDragonValley/`:
//! after 10799, Namo wants 200 kills in southern Dragon Valley from Ertheia
//! of 76–85, for 30 of a stone of the player's choice. F176: the start
//! button checks nothing; the port checks race, level, 10799 and state.
//! F204: `giveReward_<id>` paid 30 of any item id a hand-made bypass named;
//! the port pays only the six stones Namo offers.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10800_ReconnaissanceAtDragonValley";

const NAMO: i32 = 33973;
const MONSTERS: [i32; 8] = [
    23430, // Prey Drake
    23431, // Beast Drake
    23432, // Dust Drake
    23433, // Vampiric Drake
    23441, // Bloody Grave Warrior
    23442, // Dark Grave Warrior
    23443, // Dark Grave Wizard
    23444, // Dark Grave Knight
];
/// The stones `33973-07.html` offers.
const STONES: [i32; 6] = [9546, 9547, 9548, 9549, 9550, 9551];
const ERTHEIA: i32 = 6;
const MIN_LEVEL: i32 = 76;
const MAX_LEVEL: i32 = 85;
const KILLS: i32 = 200;
const COUNT: &str = "KillCounts";
const SUBJUGATION: i32 = 580011;

pub struct Q10800ReconnaissanceAtDragonValley;

impl QuestScript for Q10800ReconnaissanceAtDragonValley {
    fn id(&self) -> i32 {
        10800
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10800_ReconnaissanceAtDragonValley"
    }
    fn start_npcs(&self) -> &[i32] {
        &[NAMO]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[NAMO]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() != ERTHEIA {
            return Some("noErtheia.html".to_string());
        }
        let level = ctx.player_level();
        if !(MIN_LEVEL..=MAX_LEVEL).contains(&level) {
            return Some("no_level.html".to_string());
        }
        (!ctx.other_quest_completed(super::q10799_strange_things_afoot_in_the_valley::QUEST_NAME))
            .then(|| "restriction.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33973-02.htm" | "33973-03.htm" | "33973-07.html" => {}
            "33973-04.htm" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
            }
            _ => {
                let stone = event
                    .strip_prefix("giveReward_")?
                    .parse::<i32>()
                    .ok()
                    .filter(|id| STONES.contains(id))?;
                if !ctx.is_started() || !ctx.is_cond(2) || ctx.player_level() < MIN_LEVEL {
                    return None;
                }
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                ctx.give_items(stone, 30);
                ctx.add_exp_and_sp(543080087, 30466);
                return Some("33973-08.html".to_string());
            }
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        } else if ctx.is_created() {
            "33973-01.htm"
        } else if ctx.is_cond(1) {
            "33973-05.html"
        } else {
            "33973-06.html"
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return;
        }
        let count = ctx.get_int(COUNT) + 1;
        ctx.set_var(COUNT, count.to_string());
        if count >= KILLS {
            ctx.set_cond(2, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return Vec::new();
        }
        let count = ctx.get_int(COUNT);
        if count > 0 {
            vec![(SUBJUGATION, true, count)]
        } else {
            Vec::new()
        }
    }
}
