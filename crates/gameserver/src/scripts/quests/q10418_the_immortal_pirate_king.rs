//! The Immortal Pirate King (10418) — port of
//! `dist/game/data/scripts/quests/Q10418_TheImmortalPirateKing/`: Jeronin
//! wants Zaken dead, from players of 83–90; everyone of the party on the
//! quest and in range is credited. F176: the start button checked nothing;
//! the port checks level and state. F206: the reward button paid at any
//! step, and again after the quest was done; the port pays once Zaken is
//! dead. Round 9: and only at Jeronin.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10418_TheImmortalPirateKing";

const JERONIN: i32 = 30121;
const ZAKEN: i32 = 29181;
const MIN_LEVEL: i32 = 83;
const MAX_LEVEL: i32 = 90;

pub struct Q10418TheImmortalPirateKing;

impl QuestScript for Q10418TheImmortalPirateKing {
    fn id(&self) -> i32 {
        10418
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10418_TheImmortalPirateKing"
    }
    fn start_npcs(&self) -> &[i32] {
        &[JERONIN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[JERONIN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[ZAKEN]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let level = ctx.player_level();
        (!(MIN_LEVEL..=MAX_LEVEL).contains(&level)).then(|| "30121-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30121-02.htm" | "30121-03.htm" => {}
            "30121-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "30121-07.html" => {
                if !ctx.is_started() || !ctx.is_cond(2) || ctx.npc_id != JERONIN {
                    return None;
                }
                ctx.give_adena(359064, true);
                ctx.add_exp_and_sp(34720560, 41664);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            "30121-01.htm"
        } else if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        } else if ctx.is_cond(1) {
            "30121-05.html"
        } else {
            "30121-06.html"
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, false) {
            ctx.retarget(player);
            if ctx.has_qs()
                && ctx.is_started()
                && ctx.is_cond(1)
                && ctx.in_range_of_npc(player, range, true)
            {
                ctx.set_cond(2, true);
            }
        }
    }
}
