//! The Guardian Giant (10403) — port of
//! `dist/game/data/scripts/quests/Q10403_TheGuardianGiant/`: Novian's ninety
//! nucleus fragments from the Forsaken Plains plateau call up the Guardian
//! Giant Akum.
//!
//! F176: Novian's start button checks nothing; the port checks his offer.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10403_TheGuardianGiant";

const NOVIAN: i32 = 33866;
const AKUM: i32 = 27504;
pub(in crate::scripts) const PLATEAU_MONSTERS: [i32; 4] = [
    20650, // Kranrot
    20648, // Paliote
    20647, // Yintzu
    20649, // Hamrut
];
const KILLS: [i32; 5] = [20650, 20648, 20647, 20649, AKUM];
const FRAGMENT: i32 = 36713;

const MIN_LEVEL: i32 = 58;
const MAX_LEVEL: i32 = 61;
const ERTHEIA: i32 = 6;
const CEASE_YOUR_MASQUERADING: i32 = 540352;
const WHO_IS_IT_THAT_THREATENS_US: i32 = 540351;

pub struct Q10403TheGuardianGiant;

impl QuestScript for Q10403TheGuardianGiant {
    fn id(&self) -> i32 {
        10403
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10403_TheGuardianGiant"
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
        &[FRAGMENT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some("33866-08.html".to_string());
        }
        if let Some(html) = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33866-09.htm") {
            return Some(html);
        }
        (!ctx.other_quest_completed(crate::scripts::quests::q10402_nowhere_to_turn::QUEST_NAME))
            .then(|| "33866-09.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33866-02.htm" | "33866-03.htm" => {}
            "33866-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33866-07.html" if ctx.is_cond(3) => {
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(9579090, 1578);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            Some("33866-01.htm")
        } else if ctx.is_started() {
            match ctx.cond() {
                1 | 2 => Some("33866-05.html"),
                3 => Some("33866-06.html"),
                _ => None,
            }
        } else {
            return Some(ctx.already_completed_html());
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() {
            return;
        }
        if ctx.is_cond(2) && ctx.npc_id == AKUM {
            ctx.set_cond(3, true);
            ctx.take_items(FRAGMENT, -1);
            ctx.npc_say_of(ctx.npc, CEASE_YOUR_MASQUERADING);
        } else if ctx.is_cond(1) && ctx.give_item_randomly_without_npc(FRAGMENT, 1, 90, 1.0, true) {
            ctx.set_cond(2, true);
            if let Some(at) = ctx.npc_location(ctx.npc)
                && let Some(akum) = ctx.add_spawn(AKUM, at, false, 0, 0)
            {
                ctx.npc_say_of(akum, WHO_IS_IT_THAT_THREATENS_US);
                ctx.npc_attack_player_desire(akum, ctx.player);
            }
        }
    }
}
