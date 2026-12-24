//! Sweet Whispers (15) — port of
//! `dist/game/data/scripts/quests/Q00015_SweetWhispers/`: Vladimir sends the
//! player to the Mysterious Necromancer, then to the Hierarch. F176: the
//! start button checks nothing; the port checks Vladimir's level 60.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q00015_SweetWhispers";

const VLADIMIR: i32 = 31302;
const HIERARCH: i32 = 31517;
const M_NECROMANCER: i32 = 31518;
const MIN_LEVEL: i32 = 60;

pub struct Q00015SweetWhispers;

impl QuestScript for Q00015SweetWhispers {
    fn id(&self) -> i32 {
        15
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00015_SweetWhispers"
    }
    fn start_npcs(&self) -> &[i32] {
        &[VLADIMIR]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[VLADIMIR, HIERARCH, M_NECROMANCER]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "31302-00a.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(event.to_string());
        }
        match event {
            "31302-01.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "31518-01.html" if ctx.is_started() && ctx.is_cond(1) => ctx.set_cond(2, false),
            "31517-01.html" if ctx.is_started() && ctx.is_cond(2) => {
                ctx.add_exp_and_sp(714215, 171);
                ctx.exit_quest(false, true);
            }
            _ => {}
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.is_started(), ctx.cond()) {
            (VLADIMIR, false, _) => Some("31302-00.htm"),
            (VLADIMIR, true, 1) => Some("31302-01a.html"),
            (M_NECROMANCER, true, 1) => Some("31518-00.html"),
            (M_NECROMANCER, true, 2) => Some("31518-01a.html"),
            (HIERARCH, true, 2) => Some("31517-00.html"),
            _ => None,
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }
}
