//! The Villain of the Underground Mine, Teredor (459) — port of
//! `dist/game/data/scripts/quests/Q00459_TheVillainOfTheUndergroundMineTeredor/`:
//! Teredor for Filaur, once a day. F176 on the start button. F230: asking
//! again gave it a second time on the same day, and the next day's first
//! question said "no quest". Round 22: Java's range test leaves the height
//! out (`checkIfInRange(…, false)`); on cond 1 Filaur answers with the reminder
//! page 30535-06 where Java repeats the accept page 30535-05 (J, fixed: 06 is
//! otherwise unused and is the reminder).

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const FILAUR: i32 = 30535;
const TEREDOR: i32 = 25785;
const PROOF_OF_FIDELITY: i32 = 19450;
const MIN_LEVEL: i32 = 85;

pub struct Q00459TheVillainOfTheUndergroundMineTeredor;

impl QuestScript for Q00459TheVillainOfTheUndergroundMineTeredor {
    fn id(&self) -> i32 {
        459
    }
    fn name(&self) -> &'static str {
        "Q00459_TheVillainOfTheUndergroundMineTeredor"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00459_TheVillainOfTheUndergroundMineTeredor"
    }
    fn start_npcs(&self) -> &[i32] {
        &[FILAUR]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[FILAUR]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[TEREDOR]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "30535-00.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        match event {
            "30535-02.htm" | "30535-03.htm" | "30535-04.htm" => {}
            "30535-05.htm" => {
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
                return Some("Complete.html".to_string());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = if ctx.is_created() {
            "30535-01.htm"
        } else if ctx.is_cond(2) {
            ctx.give_items(PROOF_OF_FIDELITY, 6);
            ctx.exit_quest_type(QuestType::Daily, true);
            "30535-07.html"
        } else {
            // J, fixed: Java answers 30535-05.htm (the accept page) again.
            "30535-06.html"
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for member in ctx.players_for_each(true, true) {
            ctx.retarget(member);
            // `checkIfInRange(ALT_PARTY_RANGE, npc, player, false)`: no height.
            if ctx.is_cond(1) && ctx.check_if_in_range(member, range, false) {
                ctx.set_cond(2, true);
            }
        }
    }
}
