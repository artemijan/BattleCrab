//! Strengthen the Barrier (10708) — port of
//! `dist/game/data/scripts/quests/Q10708_StrengthenTheBarrier/`: after
//! 10399, Bacon's key at the Barrier Enforcer in the Sea of Spores wakes
//! three Laikels and two Sealbreakers.
//!
//! F178: the Enforcer's button (from its default page) wakes the monsters
//! at whichever NPC the player last talked to, Bacon included. The port
//! answers it only at the Enforcer. F176: Bacon's start button checks
//! nothing; the port checks his offer.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED,
    Cond::{Finished, Levels},
    StartRule, TalkPage,
    When::{At, Completed, Created},
};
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

/// Who may take the quest.
const START: &[StartRule] = &[
    (Levels(MIN_LEVEL, MAX_LEVEL), "33846-07.htm"),
    (
        Finished(super::q10399_the_alphabet_of_the_giants::QUEST_NAME),
        "33846-07.htm",
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (BACON, Created, "33846-01.htm"),
    (BACON, At(1), "33846-04.html"),
    (BACON, At(2), "33846-05.html"),
    (BACON, Completed, ALREADY_COMPLETED),
];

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

    fn start_rules(&self) -> &[StartRule] {
        START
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
                if let Some(mob) = ctx.add_spawn(id, at, true, 120_000, 0) {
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
                if ctx.accept_quest()? {
                    ctx.give_items(KEY, 1);
                }
            }
            "33846-06.html" if ctx.is_cond(2) => {
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(20_881_876, 152);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }
}
