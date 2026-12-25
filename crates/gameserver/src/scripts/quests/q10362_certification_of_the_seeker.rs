//! Certification Of The Seeker (10362) — port of
//! `dist/game/data/scripts/quests/Q10362_CertificationOfTheSeeker/`: Lakcis
//! sends the player to Chesha, who wants ten Stalkers and ten Crawlers; Nagel
//! pays.
//!
//! F81: Java's Chesha button (`33449-03.html`) sets cond 2 from any step.
//! Pressed again at cond 3 it sends the quest back to the hunt with both
//! counts already full, where no kill can finish it again. Here it moves
//! only cond 1.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10362_CertificationOfTheSeeker";

// NPCs
const LAKCIS: i32 = 32977;
const CHESHA: i32 = 33449;
const NAGEL: i32 = 33450;
const STALKER: i32 = 22992;
const CRAWLER: i32 = 22991;

const GLOVES: i32 = 49;
const MIN_LEVEL: i32 = 9;
const MAX_LEVEL: i32 = 20;

pub struct Q10362CertificationOfTheSeeker;

impl QuestScript for Q10362CertificationOfTheSeeker {
    fn id(&self) -> i32 {
        10362
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10362_CertificationOfTheSeeker"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LAKCIS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LAKCIS, CHESHA, NAGEL]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[STALKER, CRAWLER]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if let Some(html) = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33449-05.html") {
            return Some(html);
        }
        if !ctx.other_quest_completed(
            crate::scripts::quests::q10330_to_the_ruins_of_ye_sagira::QUEST_NAME,
        ) {
            return Some("33449-05.html".to_string());
        }
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32977-02.htm" | "32977-03.htm" | "33449-02.html" => Some(event.to_string()),
            "32977-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    ctx.set_memo_state_ex(STALKER, 0);
                    ctx.set_memo_state_ex(CRAWLER, 0);
                }
                Some(event.to_string())
            }
            "33449-03.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
                Some(event.to_string())
            }
            "33450-02.html" if ctx.is_cond(3) => {
                ctx.give_items(GLOVES, 1);
                ctx.add_exp_and_sp(40000, 12);
                ctx.exit_quest(false, true);
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_cond(2) {
            return;
        }
        let mut stalkers = ctx.memo_state_ex(STALKER);
        let mut crawlers = ctx.memo_state_ex(CRAWLER);
        let counter = match ctx.npc_id {
            STALKER => {
                stalkers += 1;
                Some((STALKER, stalkers))
            }
            CRAWLER => {
                crawlers += 1;
                Some((CRAWLER, crawlers))
            }
            _ => None,
        };
        if let Some((slot, n)) = counter
            && n <= 10
        {
            ctx.set_memo_state_ex(slot, n);
            ctx.play_sound(quest_sounds::ITEMGET);
        }
        if stalkers == 10 && crawlers == 10 {
            // Through 0, as Java does: the skip to 3 stores the quest log's
            // completed-step flags (step 2 skipped).
            ctx.set_cond(0, false);
            ctx.set_cond(3, true);
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let mut html = ctx.no_quest_html();
        if ctx.is_created() {
            if ctx.npc_id == LAKCIS {
                html = "32977-01.htm".to_string();
            }
        } else if ctx.is_started() {
            match (ctx.npc_id, ctx.cond()) {
                (LAKCIS, 1) => html = "32977-05.html".to_string(),
                (CHESHA, 1) => html = "33449-01.html".to_string(),
                (CHESHA, 2) => html = "33449-04.html".to_string(),
                (NAGEL, 3) => html = "33450-01.html".to_string(),
                _ => {}
            }
        } else {
            html = ctx.already_completed_html();
        }
        Some(html)
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if ctx.is_cond(2) {
            return vec![
                (STALKER, false, ctx.memo_state_ex(STALKER)),
                (CRAWLER, false, ctx.memo_state_ex(CRAWLER)),
            ];
        }
        Vec::new()
    }
}
