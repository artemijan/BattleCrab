//! Reports from Cruma Tower, Part 2 (10777) — port of
//! `dist/game/data/scripts/quests/Q10777_ReportsFromCrumaTowerPart2/`:
//! Belkadhi's report goes to Queen Navari by a magic owl, like 10772's.
//!
//! Round 8: the owl's send-off button, sent by hand at Belkadhi, finished
//! the step with no owl (and had Belkadhi cast the owl's teleport); the
//! port takes it only at the owl.

use super::q10772_reports_from_cruma_tower_part1::{TO_QUEEN_NAVARI_OF_FAERON, no_owl_near};
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10777_ReportsFromCrumaTowerPart2";

const BELKADHI: i32 = 30485;
const MAGIC_OWL: i32 = 33991;
const OWL_LOC: (i32, i32, i32, i32) = (17666, 108589, -9072, 0);
const TELEPORT: i32 = 2588;

const MIN_LEVEL: i32 = 46;
const ERTHEIA: i32 = 6;

pub struct Q10777ReportsFromCrumaTowerPart2;

impl QuestScript for Q10777ReportsFromCrumaTowerPart2 {
    fn id(&self) -> i32 {
        10777
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10777_ReportsFromCrumaTowerPart2"
    }
    fn start_npcs(&self) -> &[i32] {
        &[BELKADHI]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[BELKADHI, MAGIC_OWL]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let refused = ctx.player_race() != ERTHEIA
            || ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed(super::q10776_the_wrath_of_the_giants::QUEST_NAME);
        refused.then(|| "30485-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30485-02.htm" | "30485-03.htm" | "30485-04.htm" | "30485-05.htm" | "33991-02.html" => {
            }
            "30485-06.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "summon" => {
                if ctx.is_cond(1)
                    && no_owl_near(ctx)
                    && let Some(owl) = ctx.add_spawn(MAGIC_OWL, OWL_LOC, false, 0, 0)
                {
                    ctx.add_timer("DESPAWN_OWL", 20000, owl, 0);
                }
                return None;
            }
            "despawn" => {
                let owl = ctx.npc;
                if ctx.is_cond(1) && ctx.npc_id == MAGIC_OWL {
                    ctx.cancel_timer("DESPAWN_OWL", owl, 0);
                    ctx.set_cond(2, true);
                    ctx.npc_say_of(owl, TO_QUEEN_NAVARI_OF_FAERON);
                    ctx.npc_cast(owl, owl, TELEPORT, 1);
                    ctx.add_timer("DESPAWN_OWL", 4000, owl, 0);
                }
                return None;
            }
            "30485-09.html" => {
                if ctx.is_cond(2) {
                    ctx.give_story_quest_reward();
                    ctx.add_exp_and_sp(1257435, 36);
                    ctx.exit_quest(false, true);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.npc_id == BELKADHI {
            if ctx.is_created() {
                "30485-01.htm"
            } else if ctx.is_started() {
                if ctx.is_cond(1) {
                    "30485-07.html"
                } else {
                    "30485-08.html"
                }
            } else {
                return Some(ctx.already_completed_html());
            }
        } else if ctx.is_started() && ctx.is_cond(1) {
            "33991-01.html"
        } else {
            return Some(ctx.no_quest_html());
        };
        Some(page.to_string())
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if event == "DESPAWN_OWL"
            && ctx.npc != 0
            && crate::game_loop::npc::npc_id_of(ctx.world, ctx.npc) == Some(MAGIC_OWL)
        {
            ctx.delete_npc_of(ctx.npc);
        }
    }
}
