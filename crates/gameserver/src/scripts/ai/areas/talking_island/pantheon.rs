//! Pantheon AI — port of `dist/game/data/scripts/ai/areas/TalkingIsland/Pantheon/`.
//! Talking Island's first guide: he points a player who has not begun
//! [`crate::scripts::quests::q10320_lets_go_to_the_central_square`] at the tutorial quests,
//! sends players of level 20 and up to the Museum, and every ten seconds
//! asks whether it is better to end destiny or start it.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const PANTHEON: i32 = 32972;
const MUSEUM: (i32, i32, i32) = (-114_711, 243_911, -7968);
const MIN_LEVEL: i32 = 20;
const TOP_CENTER: i32 = 2;

// NpcStringIds
const IS_IT_BETTER_TO_END_DESTINY_OR_START_DESTINY: i32 = 1_811_291;
const BEGIN_TUTORIAL_QUESTS: i32 = 1_600_026;

pub struct Pantheon;

impl QuestScript for Pantheon {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Pantheon"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/TalkingIsland/Pantheon"
    }
    fn start_npcs(&self) -> &[i32] {
        &[PANTHEON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[PANTHEON]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[PANTHEON]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[PANTHEON]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "32972-1.html" => Some(event.to_string()),
            "teleport_museum" => {
                if ctx.player_level() < MIN_LEVEL {
                    Some("32972-noteleport.html".to_string())
                } else {
                    ctx.teleport_to(MUSEUM.0, MUSEUM.1, MUSEUM.2);
                    None
                }
            }
            _ => None,
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if event == "TEXT_SPAM" && ctx.npc != 0 {
            ctx.npc_say(IS_IT_BETTER_TO_END_DESTINY_OR_START_DESTINY);
        }
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if !ctx.has_other_quest_state(
            crate::scripts::quests::q10320_lets_go_to_the_central_square::QUEST_NAME,
        ) {
            ctx.send_screen_message_npc_string(BEGIN_TUTORIAL_QUESTS, TOP_CENTER, 4500);
        }
        Some(format!("{}.html", ctx.npc_id))
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        ctx.add_repeating_timer("TEXT_SPAM", 10000, npc, 0);
    }
}
