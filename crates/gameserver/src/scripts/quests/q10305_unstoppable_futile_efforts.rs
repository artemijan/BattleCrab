//! Unstoppable Futile Efforts (10305) — port of
//! `dist/game/data/scripts/quests/Q10305_UnstoppableFutileEfforts/`: Noeti
//! Mimilead wants five of the Fairy Settlement's cocoons broken, the small or
//! the large ([`LargeCocoon`] counts them here). F216.
//!
//! [`LargeCocoon`]: crate::scripts::ai::areas::fairy_settlement::large_cocoon

use crate::game_loop::quests::tables::{
    ANY,
    Cond::{Finished, MinLevel},
    StartRule, TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10302_unsettling_shadow_and_rumors::{
    QUEST_NAME as SHADOW_AND_RUMORS, chosen_stone,
};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10305_UnstoppableFutileEfforts";

const NOETI_MIMILEAD: i32 = 32895;
const COCOON: i32 = 32919;
const LARGE_COCOON: i32 = 32920;
const COCOONS_NEEDED: i32 = 5;
const MIN_LEVEL: i32 = 88;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "32895-06.htm"),
    (Finished(SHADOW_AND_RUMORS), "32895-06.htm"),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "32895-01.htm"),
    (ANY, At(1), "32895-07.html"),
    (ANY, Started, "32895-08.html"),
    (ANY, Completed, "32895-10.html"),
];

pub struct Q10305UnstoppableFutileEfforts;

/// One more cocoon broken by the player. Java takes it as an event, which a
/// client could send too.
pub(in crate::scripts) fn cocoon_broken(ctx: &mut QuestCtx) {
    if !ctx.is_cond(1) {
        return;
    }
    let broken = ctx.memo_state_ex(LARGE_COCOON) + 1;
    if broken < COCOONS_NEEDED {
        ctx.set_memo_state_ex(LARGE_COCOON, broken);
        ctx.play_sound(quest_sounds::ITEMGET);
        ctx.send_npc_log_list();
    } else {
        ctx.set_cond(2, true);
    }
}

impl QuestScript for Q10305UnstoppableFutileEfforts {
    fn id(&self) -> i32 {
        10305
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10305_UnstoppableFutileEfforts"
    }
    fn start_npcs(&self) -> &[i32] {
        &[NOETI_MIMILEAD]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[NOETI_MIMILEAD]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32895-02.htm" | "32895-03.htm" | "32895-04.htm" => {}
            "32895-05.html" => {
                ctx.accept_quest()?;
            }
            _ => {
                let stone = chosen_stone(event)?;
                if !ctx.is_cond(2) {
                    return None;
                }
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.give_adena(1_007_735, false);
                ctx.give_items(stone, 15);
                ctx.add_exp_and_sp(34_971_975, 8_393);
                ctx.exit_quest(false, true);
                return Some("32895-09.html".to_string());
            }
        }
        Some(event.to_string())
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(1) {
            return Vec::new();
        }
        vec![(COCOON, false, ctx.memo_state_ex(LARGE_COCOON))]
    }
}
