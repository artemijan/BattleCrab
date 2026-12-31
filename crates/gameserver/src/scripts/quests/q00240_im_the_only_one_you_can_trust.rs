//! I'm the Only One You Can Trust (240) — port of
//! `dist/game/data/scripts/quests/Q00240_ImTheOnlyOneYouCanTrust/`:
//! Kintaijin wants 25 Stakato Fangs from 81; every Stakato Nest kill gives
//! one to a party member on the quest. F176: the start button checked
//! nothing; the port checks state and level. Round 9: the pages are
//! answered only at Kintaijin.

use crate::game_loop::quests::tables::{Cond::MinLevel, StartRule};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00240_ImTheOnlyOneYouCanTrust";

const KINTAIJIN: i32 = 32640;
pub const MOBS: [i32; 17] = [
    22617, 22618, 22619, 22620, 22621, 22622, 22623, 22624, 22625, 22626, 22627, 22628, 22629,
    22630, 22631, 22632, 22633,
];
const STAKATO_FANG: i32 = 14879;
const FANG_COUNT: i64 = 25;
const MIN_LEVEL: i32 = 81;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "32640-0.htm")];

pub struct Q00240ImTheOnlyOneYouCanTrust;

impl QuestScript for Q00240ImTheOnlyOneYouCanTrust {
    fn id(&self) -> i32 {
        240
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00240_ImTheOnlyOneYouCanTrust"
    }
    fn start_npcs(&self) -> &[i32] {
        &[KINTAIJIN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[KINTAIJIN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MOBS
    }
    fn quest_items(&self) -> &[i32] {
        &[STAKATO_FANG]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        if ctx.npc_id != KINTAIJIN {
            return None;
        }
        if event.eq_ignore_ascii_case("32640-3.htm") && ctx.is_created() {
            if self.start_condition_html(ctx).is_some() {
                return None;
            }
            ctx.start_quest();
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            if let Some(page) = self.start_condition_html(ctx) {
                return Some(page);
            }
            "32640-1.htm"
        } else if ctx.is_completed() {
            "32640-11.html"
        } else if ctx.is_cond(1) {
            if ctx.quest_items_count(STAKATO_FANG) == 0 {
                "32640-8.html"
            } else {
                "32640-9.html"
            }
        } else if ctx.is_cond(2) && ctx.quest_items_count(STAKATO_FANG) >= FANG_COUNT {
            ctx.give_adena(147200, true);
            ctx.take_items(STAKATO_FANG, -1);
            ctx.add_exp_and_sp(589542, 36800);
            ctx.exit_quest(false, true);
            "32640-10.html"
        } else {
            return Some(ctx.no_quest_html());
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.retarget_random_party_member_on_cond(1) {
            return;
        }
        ctx.give_items(STAKATO_FANG, 1);
        if ctx.quest_items_count(STAKATO_FANG) >= FANG_COUNT {
            ctx.set_cond(2, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }
}
