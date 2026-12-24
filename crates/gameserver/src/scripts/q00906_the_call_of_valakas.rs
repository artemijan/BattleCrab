//! The Call Of Valakas (906) — port of
//! `dist/game/data/scripts/quests/Q00906_TheCallOfValakas/`: The fragment of
//! the alpha lavasaurus for Klein, who makes a call to Valakas of it, daily,
//! from 85 with a floating stone. F176 on the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::network::server_packets::quest_sounds;

const KLEIN: i32 = 31540;
const LAVASAURUS_ALPHA: i32 = 29029;
const LAVASAURUS_ALPHA_FRAGMENT: i32 = 21993;
const SCROLL_VALAKAS_CALL: i32 = 21895;
const VACUALITE_FLOATING_STONE: i32 = 7267;
const MIN_LEVEL: i32 = 85;

pub struct Q00906TheCallOfValakas;

impl QuestScript for Q00906TheCallOfValakas {
    fn id(&self) -> i32 {
        906
    }

    fn name(&self) -> &'static str {
        "Q00906_TheCallOfValakas"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00906_TheCallOfValakas"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KLEIN]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KLEIN]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[LAVASAURUS_ALPHA]
    }

    fn quest_items(&self) -> &[i32] {
        &[LAVASAURUS_ALPHA_FRAGMENT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("31540-03.html".to_string())
        } else if !(ctx.quest_items_count(VACUALITE_FLOATING_STONE) > 0) {
            Some("31540-04.html".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31540-05.htm" => {}
            "31540-06.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some("31540-02.html".to_string());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "31540-01.htm",
            (_, 1) if ctx.is_started() => "31540-07.html",
            (_, _) if ctx.is_started() => {
                ctx.give_items(SCROLL_VALAKAS_CALL, 1);
                ctx.play_sound(quest_sounds::ITEMGET);
                ctx.exit_quest_type(QuestType::Daily, true);
                "31540-08.html"
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, false) {
            if !ctx.check_if_in_range(player, range, false) {
                continue;
            }
            ctx.retarget(player);
            // Java checks only that a quest state exists, so a finished or
            // already-done player takes another fragment and a cond-2 write
            // (J, fixed: the fragment comes at cond 1, the step it is for).
            if ctx.is_cond(1) {
                ctx.give_items(LAVASAURUS_ALPHA_FRAGMENT, 1);
                ctx.play_sound(quest_sounds::ITEMGET);
                ctx.set_cond(2, true);
            }
        }
    }
}
