//! Reports from Cruma Tower, Part 1 (10772) — port of
//! `dist/game/data/scripts/quests/Q10772_ReportsFromCrumaTowerPart1/`:
//! Janssen's report goes to Queen Navari by a magic owl summoned in Cruma
//! Tower.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10772_ReportsFromCrumaTowerPart1";

const JANSSEN: i32 = 30484;
pub(in crate::scripts) const MAGIC_OWL: i32 = 33991;
const OWL_LOC: (i32, i32, i32, i32) = (17698, 115064, -11736, 0);
const OWL_TELEPORT: i32 = 2588;

const MIN_LEVEL: i32 = 45;
const ERTHEIA: i32 = 6;
pub(in crate::scripts) const TO_QUEEN_NAVARI_OF_FAERON: i32 = 1802541;

pub struct Q10772ReportsFromCrumaTowerPart1;

/// No magic owl within 700 of the player.
pub(in crate::scripts) fn no_owl_near(ctx: &QuestCtx) -> bool {
    !ctx.visible_npcs(ctx.player, Some(700))
        .into_iter()
        .any(|n| crate::game_loop::npc::npc_id_of(ctx.world, n) == Some(MAGIC_OWL))
}

/// The `DESPAWN_OWL` timer, here and in Part 2: the magic owl it was set on
/// goes.
pub(in crate::scripts) fn despawn_owl(ctx: &mut QuestCtx, event: &str) {
    if event == "DESPAWN_OWL"
        && ctx.npc != 0
        && crate::game_loop::npc::npc_id_of(ctx.world, ctx.npc) == Some(MAGIC_OWL)
    {
        ctx.delete_npc_of(ctx.npc);
    }
}

impl QuestScript for Q10772ReportsFromCrumaTowerPart1 {
    fn id(&self) -> i32 {
        10772
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10772_ReportsFromCrumaTowerPart1"
    }
    fn start_npcs(&self) -> &[i32] {
        &[JANSSEN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[JANSSEN, MAGIC_OWL]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let refused = ctx.player_race() != ERTHEIA
            || ctx.player_level() < MIN_LEVEL
            || !ctx
                .other_quest_completed(crate::scripts::quests::q10771_volatile_power::QUEST_NAME);
        refused.then(|| "30484-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30484-02.htm" | "30484-03.htm" | "30484-04.htm" | "30484-05.htm" | "33991-02.html" => {
            }
            "30484-06.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "spawn_owl" => {
                if ctx.is_cond(1) && no_owl_near(ctx) {
                    ctx.add_spawn(MAGIC_OWL, OWL_LOC, true, 20000, 0);
                }
                return None;
            }
            "despawn_owl" => {
                let owl = ctx.npc;
                // Only at the owl (round 8, as 10777): sent by hand at
                // Janssen it finished the step with no owl.
                if ctx.is_cond(1) && ctx.npc_id == MAGIC_OWL {
                    ctx.add_timer("DESPAWN_OWL", 4000, owl, 0);
                    ctx.npc_say_of(owl, TO_QUEEN_NAVARI_OF_FAERON);
                    ctx.npc_cast(owl, owl, OWL_TELEPORT, 1);
                    ctx.set_cond(2, true);
                }
                return None;
            }
            "30484-09.html" => {
                if ctx.is_cond(2) {
                    ctx.give_story_quest_reward();
                    ctx.add_exp_and_sp(838290, 30);
                    ctx.exit_quest(false, true);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.npc_id == JANSSEN {
            if ctx.is_created() {
                "30484-01.htm"
            } else if ctx.is_started() {
                if ctx.is_cond(1) {
                    "30484-07.html"
                } else {
                    "30484-08.html"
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
        despawn_owl(ctx, event)
    }
}
