//! Traces of an Ambush (10783) — port of
//! `dist/game/data/scripts/quests/Q10783_TracesOfAnAmbush/`, the Ertheia
//! counterpart of 10402: Forsaken Plains kills call up embryo predators,
//! whose fifty missive scraps go to Novian.
//!
//! F179: Novian's reward button checks no step, so it pays right after the
//! start. The port pays at the second step. F176: his start button checks
//! nothing; the port checks his offer.

use super::q10402_nowhere_to_turn::FORSAKEN_PLAINS_MONSTERS;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10783_TracesOfAnAmbush";

const NOVIAN: i32 = 33866;
const EMBRYO_PREDATOR: i32 = 27539;
const KILLS: [i32; 11] = [
    FORSAKEN_PLAINS_MONSTERS[0],
    FORSAKEN_PLAINS_MONSTERS[1],
    FORSAKEN_PLAINS_MONSTERS[2],
    FORSAKEN_PLAINS_MONSTERS[3],
    FORSAKEN_PLAINS_MONSTERS[4],
    FORSAKEN_PLAINS_MONSTERS[5],
    FORSAKEN_PLAINS_MONSTERS[6],
    FORSAKEN_PLAINS_MONSTERS[7],
    21258, // Fallen Orc Shaman
    21259, // Fallen Orc Shaman
    EMBRYO_PREDATOR,
];
const MISSIVE_SCRAPS: i32 = 39722;
const MESSAGES: [i32; 3] = [
    578351, // I will give you death!
    578352, // Back for more, huh?
    578353, // You little punk! Take that!
];

const MIN_LEVEL: i32 = 56;
const MAX_LEVEL: i32 = 61;
const ERTHEIA: i32 = 6;
const SPAWN_RATE: i32 = 70;
const DROP_RATE: i32 = 80;

pub struct Q10783TracesOfAnAmbush;

impl QuestScript for Q10783TracesOfAnAmbush {
    fn id(&self) -> i32 {
        10783
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10783_TracesOfAnAmbush"
    }
    fn start_npcs(&self) -> &[i32] {
        &[NOVIAN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[NOVIAN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &KILLS
    }
    fn quest_items(&self) -> &[i32] {
        &[MISSIVE_SCRAPS]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() != ERTHEIA {
            return Some("33866-00.html".to_string());
        }
        ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33866-01.htm")
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33866-03.htm" | "33866-04.htm" => {}
            "33866-05.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33866-08.html" if ctx.is_cond(2) => {
                ctx.give_story_quest_reward();
                ctx.add_exp_and_sp(12146608, 1315);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        Some(if ctx.is_created() {
            "33866-02.htm".to_string()
        } else if ctx.is_started() {
            if ctx.is_cond(1) {
                "33866-06.html"
            } else {
                "33866-07.html"
            }
            .to_string()
        } else {
            ctx.already_completed_html()
        })
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_cond(1) {
            return;
        }
        if ctx.npc_id == EMBRYO_PREDATOR {
            if ctx.roll(100) < DROP_RATE {
                ctx.give_items(MISSIVE_SCRAPS, 1);
                if ctx.quest_items_count(MISSIVE_SCRAPS) >= 50 {
                    ctx.set_cond(2, true);
                } else {
                    ctx.play_sound(quest_sounds::ITEMGET);
                }
            }
        } else if ctx.roll(100) < SPAWN_RATE
            && let Some(at) = ctx.npc_location(ctx.npc)
            && let Some(mob) = ctx.add_spawn(EMBRYO_PREDATOR, at, false, 120000, 0)
        {
            ctx.npc_attack_player_desire(mob, ctx.player);
            let say = MESSAGES[ctx.roll(MESSAGES.len() as i32) as usize];
            ctx.npc_say_of(mob, say);
        }
    }
}
