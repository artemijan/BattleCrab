//! Reclaim Our Era (902) — port of
//! `dist/game/data/scripts/quests/Q00902_ReclaimOurEra/`: Mathias' daily
//! from 80. The player picks a mark to bring back: the bones of the Varka
//! or Ketra hero, the claw of a Cannibalistic Stakato Chief, or Anais'
//! scroll; party members in range share the kill. F202: whichever of the
//! bosses fell counted for any route, or before one was chosen, so the
//! dearest pay was had from the cheapest pick; the port counts only the
//! bosses of the route chosen.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

pub const QUEST_NAME: &str = "Q00902_ReclaimOurEra";

const MATHIAS: i32 = 31340;
const SHATTERED_BONES: i32 = 21997;
const STAKATO_CLAW: i32 = 21998;
const ANAIS_SCROLL: i32 = 21999;
const PROOF_OF_CHALLENGE: i32 = 21750;
/// Each boss, its drop, and the cond of the route it belongs to.
const BOSSES: [(i32, i32, i32); 7] = [
    (25309, SHATTERED_BONES, 2), // Varka's Hero Shadith
    (25299, SHATTERED_BONES, 2), // Ketra's Hero Hekaton
    (25667, STAKATO_CLAW, 3),    // Cannibalistic Stakato Chief
    (25668, STAKATO_CLAW, 3),
    (25669, STAKATO_CLAW, 3),
    (25670, STAKATO_CLAW, 3),
    (25701, ANAIS_SCROLL, 4), // Anais - Master of Splendor
];
const KILL_NPCS: [i32; 7] = [25309, 25299, 25667, 25668, 25669, 25670, 25701];
/// Each mark: the proofs and adena it pays.
const PAY: [(i32, i64, i64); 3] = [
    (SHATTERED_BONES, 1, 134038),
    (STAKATO_CLAW, 3, 210119),
    (ANAIS_SCROLL, 3, 348155),
];
const MIN_LEVEL: i32 = 80;

pub struct Q00902ReclaimOurEra;

impl QuestScript for Q00902ReclaimOurEra {
    fn id(&self) -> i32 {
        902
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00902_ReclaimOurEra"
    }
    fn start_npcs(&self) -> &[i32] {
        &[MATHIAS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[MATHIAS]
    }
    fn kill_npcs(&self) -> &[i32] {
        &KILL_NPCS
    }
    fn quest_items(&self) -> &[i32] {
        &[SHATTERED_BONES, STAKATO_CLAW, ANAIS_SCROLL]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| ctx.no_quest_html())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let route = match event {
            "31340-04.htm" => return Some(event.to_string()),
            "31340-05.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                return Some(event.to_string());
            }
            "31340-06.html" => 2,
            "31340-07.html" => 3,
            "31340-08.html" => 4,
            "31340-10.html" => 0,
            _ => return None,
        };
        if !ctx.is_started() || !ctx.is_cond(1) {
            return None;
        }
        if route != 0 {
            ctx.set_cond(route, true);
        }
        Some(event.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let npc_id = ctx.npc_id;
        let Some(&(_, drop, route)) = BOSSES.iter().find(|(id, ..)| *id == npc_id) else {
            return;
        };
        let range = ctx.world.cfg.character.alt_party_range;
        for member in ctx.players_for_each(true, false) {
            ctx.retarget(member);
            // Round 22: `checkIfInRange(..., false)` leaves the height out;
            // the port measured in 3D.
            if ctx.has_qs()
                && ctx.is_started()
                && ctx.is_cond(route)
                && ctx.check_if_in_range(member, range, false)
            {
                ctx.give_items(drop, 1);
                ctx.set_cond(5, true);
            }
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some("31340-02.htm".to_string());
            }
            ctx.set_state(state::CREATED);
        }
        if ctx.is_created() {
            let page = if ctx.player_level() >= MIN_LEVEL {
                "31340-01.htm"
            } else {
                "31340-03.htm"
            };
            return Some(page.to_string());
        }
        let page = match ctx.cond() {
            1 => "31340-09.html",
            2 => "31340-11.html",
            3 => "31340-12.html",
            4 => "31340-13.html",
            5 => {
                if let Some(&(_, proofs, adena)) = PAY
                    .iter()
                    .find(|(item, ..)| ctx.quest_items_count(*item) > 0)
                {
                    ctx.give_items(PROOF_OF_CHALLENGE, proofs);
                    ctx.give_adena(adena, true);
                }
                ctx.exit_quest_type(QuestType::Daily, true);
                "31340-14.html"
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
