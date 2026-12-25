//! Strengthen the Barrier (10708) — port of
//! `dist/game/data/scripts/quests/Q10708_StrengthenTheBarrier/`: after
//! 10399, Bacon's key at the Barrier Enforcer in the Sea of Spores wakes
//! three Laikels and two Sealbreakers.
//!
//! F178: the Enforcer's button (from its default page) wakes the monsters
//! at whichever NPC the player last talked to, Bacon included. The port
//! answers it only at the Enforcer. F176: Bacon's start button checks
//! nothing; the port checks his offer.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10708_StrengthenTheBarrier";

// NPCs
const BACON: i32 = 33846;
const BARRIER_ENFORCER: i32 = 33960;
const LAIKEL: i32 = 27519;
const SEALBREAKER: i32 = 27523;
// Items
const KEY: i32 = 39509;

const MIN_LEVEL: i32 = 52;
const MAX_LEVEL: i32 = 57;

pub struct Q10708StrengthenTheBarrier;

impl QuestScript for Q10708StrengthenTheBarrier {
    fn id(&self) -> i32 {
        10708
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10708_StrengthenTheBarrier"
    }
    fn start_npcs(&self) -> &[i32] {
        &[BACON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[BACON, BARRIER_ENFORCER]
    }
    fn quest_items(&self) -> &[i32] {
        &[KEY]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if let Some(html) = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33846-07.htm") {
            return Some(html);
        }
        (!ctx.other_quest_completed(
            crate::scripts::quests::q10399_the_alphabet_of_the_giants::QUEST_NAME,
        ))
        .then(|| "33846-07.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "activateKey" {
            if ctx.npc_id != BARRIER_ENFORCER {
                return None;
            }
            if !(ctx.has_qs() && ctx.is_cond(1)) {
                return Some("33960-01.html".to_string());
            }
            let at = ctx.npc_location(ctx.npc)?;
            for id in [LAIKEL, LAIKEL, LAIKEL, SEALBREAKER, SEALBREAKER] {
                if let Some(mob) = ctx.add_spawn(id, at, true, 120000, 0) {
                    ctx.npc_attack_player_desire(mob, ctx.player);
                }
            }
            ctx.take_items(KEY, -1);
            ctx.set_cond(2, true);
            return None;
        }
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33846-02.htm" => {}
            "33846-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    ctx.give_items(KEY, 1);
                }
            }
            "33846-06.html" if ctx.is_cond(2) => {
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(20881876, 152);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.npc_id != BACON {
            None
        } else if ctx.is_created() {
            Some("33846-01.htm")
        } else if ctx.is_started() {
            match ctx.cond() {
                1 => Some("33846-04.html"),
                2 => Some("33846-05.html"),
                _ => None,
            }
        } else {
            return Some(ctx.already_completed_html());
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }
}
