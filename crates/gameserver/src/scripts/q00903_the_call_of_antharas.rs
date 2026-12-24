//! The Call Of Antharas (903) — port of
//! `dist/game/data/scripts/quests/Q00903_TheCallOfAntharas/`: A leather of the
//! Behemoth dragon and a fragment of the Tarask dragon's for Theodric, who
//! makes a call to Antharas of them, daily, from 85 with a portal stone. F176
//! on the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::network::server_packets::quest_sounds;

const THEODRIC: i32 = 30755;
const BEHEMOTH_DRAGON: i32 = 29069;
const TARASK_DRAGON: i32 = 29190;
const TARASK_DRAGONS_LEATHER_FRAGMENT: i32 = 21991;
const BEHEMOTH_DRAGON_LEATHER: i32 = 21992;
const SCROLL_ANTHARAS_CALL: i32 = 21897;
const PORTAL_STONE: i32 = 3865;
const MIN_LEVEL: i32 = 85;

pub struct Q00903TheCallOfAntharas;

impl QuestScript for Q00903TheCallOfAntharas {
    fn id(&self) -> i32 {
        903
    }

    fn name(&self) -> &'static str {
        "Q00903_TheCallOfAntharas"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00903_TheCallOfAntharas"
    }

    fn start_npcs(&self) -> &[i32] {
        &[THEODRIC]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[THEODRIC]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[BEHEMOTH_DRAGON, TARASK_DRAGON]
    }

    fn quest_items(&self) -> &[i32] {
        &[TARASK_DRAGONS_LEATHER_FRAGMENT, BEHEMOTH_DRAGON_LEATHER]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("30755-03.html".to_string())
        } else if !(ctx.quest_items_count(PORTAL_STONE) > 0) {
            Some("30755-04.html".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30755-05.htm" => {}
            "30755-06.html" => {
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
                return Some("30755-02.html".to_string());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "30755-01.htm",
            (_, 1) if ctx.is_started() => "30755-07.html",
            (_, _) if ctx.is_started() => {
                ctx.give_items(SCROLL_ANTHARAS_CALL, 1);
                ctx.play_sound(quest_sounds::ITEMGET);
                ctx.exit_quest_type(QuestType::Daily, true);
                "30755-08.html"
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
            if !ctx.is_cond(1) {
                continue;
            }
            let leather = if ctx.npc_id == BEHEMOTH_DRAGON {
                BEHEMOTH_DRAGON_LEATHER
            } else {
                TARASK_DRAGONS_LEATHER_FRAGMENT
            };
            ctx.give_items(leather, 1);
            // Java plays the item sound for every one, and the step's on top
            // at the last.
            ctx.play_sound(quest_sounds::ITEMGET);
            if (ctx.quest_items_count(BEHEMOTH_DRAGON_LEATHER) > 0)
                && (ctx.quest_items_count(TARASK_DRAGONS_LEATHER_FRAGMENT) > 0)
            {
                ctx.set_cond(2, true);
            }
        }
    }
}
