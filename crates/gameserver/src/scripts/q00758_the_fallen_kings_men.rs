//! The Fallen King's Men (758) — port of
//! `dist/game/data/scripts/quests/Q00758_TheFallenKingsMen/`: A hundred of
//! Travis' marks from the Field of Silence for the intendant, and up to three
//! hundred souls for more, daily, from 97. F176 on the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::network::server_packets::quest_sounds;

const INTENDANT: i32 = 33407;
const TRAVIS_MARK: i32 = 36392;
const REPATRIAT_SOUL: i32 = 36393;
const ESCORT_BOX: i32 = 36394;
const MOBS: [i32; 12] = [
    19455, 23296, 23294, 23292, 23291, 23290, 23300, 23299, 23298, 23297, 23295, 23293,
];
const MIN_LEVEL: i32 = 97;

pub struct Q00758TheFallenKingsMen;

impl QuestScript for Q00758TheFallenKingsMen {
    fn id(&self) -> i32 {
        758
    }

    fn name(&self) -> &'static str {
        "Q00758_TheFallenKingsMen"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00758_TheFallenKingsMen"
    }

    fn start_npcs(&self) -> &[i32] {
        &[INTENDANT]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[INTENDANT]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MOBS
    }

    fn quest_items(&self) -> &[i32] {
        &[TRAVIS_MARK, REPATRIAT_SOUL]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "33407-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33407-02.htm" | "33407-07.html" => {}
            "33407-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33407-06.html" if ctx.quest_items_count(TRAVIS_MARK) >= 100 => {
                let share = 1 + (ctx.quest_items_count(REPATRIAT_SOUL) / 100).min(3);
                ctx.add_exp_and_sp(3_015_185_490 * share, 7_236_360 * share);
                ctx.give_items(ESCORT_BOX, share);
                ctx.give_adena(1_017_856 * share, false);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some("33407-08.htm".to_string());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "33407-01.htm",
            (_, 1) if ctx.is_started() => "33407-04.html",
            (_, 2) if ctx.is_started() => "33407-05.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if !ctx.is_started() {
            return;
        }
        if ctx.is_cond(1) {
            if ctx.quest_items_count(TRAVIS_MARK) < 100 && ctx.roll(100) < 25 {
                ctx.give_items(TRAVIS_MARK, 1);
                ctx.play_sound(quest_sounds::ITEMGET);
            }
            if ctx.quest_items_count(TRAVIS_MARK) >= 100 {
                ctx.set_cond(2, true);
            }
        }
        if ctx.quest_items_count(REPATRIAT_SOUL) < 300 && ctx.roll(100) < 50 {
            ctx.give_items(REPATRIAT_SOUL, 1);
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }
}
