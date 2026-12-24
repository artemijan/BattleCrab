//! See The World (10746) — port of
//! `dist/game/data/scripts/quests/Q10746_SeeTheWorld/`: Karla sends the
//! player to Astiel, who sends them to Gludin's Levian for their first
//! equipment set.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10746_SeeTheWorld";

const KARLA: i32 = 33933;
const ASTIEL: i32 = 33948;
const LEVIAN: i32 = 30037;
const SOULSHOT: i32 = 1463;
const SPIRITSHOT: i32 = 3948;
const SCROLL_OF_ESCAPE: i32 = 736;
const PAULINA_EQUIPMENT_SET: i32 = 46849;
const GLUDIN_VILLAGE: (i32, i32, i32) = (-80684, 149770, -3040);

const MIN_LEVEL: i32 = 19;
const MAX_LEVEL: i32 = 25;
/// `Race.ERTHEIA` ordinal.
const ERTHEIA: i32 = 6;
const TOP_CENTER: i32 = 2;
const CHECK_YOUR_EQUIPMENT_IN_YOUR_INVENTORY: i32 = 1802620;

pub struct Q10746SeeTheWorld;

impl QuestScript for Q10746SeeTheWorld {
    fn id(&self) -> i32 {
        10746
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10746_SeeTheWorld"
    }
    fn start_npcs(&self) -> &[i32] {
        &[KARLA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[KARLA, ASTIEL, LEVIAN]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() != ERTHEIA {
            return Some(String::new());
        }
        ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33933-00.htm")
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33933-02.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33948-03.html" => {
                if ctx.is_cond(2) {
                    let (x, y, z) = GLUDIN_VILLAGE;
                    ctx.teleport_to(x, y, z);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let started = ctx.is_started();
        let html = match ctx.npc_id {
            KARLA if ctx.is_created() => "33933-01.htm".to_string(),
            KARLA if started && ctx.is_cond(1) => "33933-03.html".to_string(),
            KARLA if ctx.is_completed() => ctx.already_completed_html(),
            ASTIEL if started && ctx.is_cond(1) => {
                ctx.set_cond(2, true);
                "33948-01.html".to_string()
            }
            ASTIEL if started && ctx.is_cond(2) => "33948-02.html".to_string(),
            LEVIAN if started && ctx.is_cond(2) => {
                ctx.give_items(SOULSHOT, 1500);
                ctx.give_items(SPIRITSHOT, 1500);
                ctx.give_items(SCROLL_OF_ESCAPE, 10);
                ctx.give_items(PAULINA_EQUIPMENT_SET, 1);
                ctx.give_adena(147600, true);
                ctx.add_exp_and_sp(161998, 5);
                ctx.send_screen_message_npc_string(
                    CHECK_YOUR_EQUIPMENT_IN_YOUR_INVENTORY,
                    TOP_CENTER,
                    10000,
                );
                ctx.exit_quest(false, true);
                "30037-01.html".to_string()
            }
            LEVIAN if ctx.is_completed() => ctx.already_completed_html(),
            _ => ctx.no_quest_html(),
        };
        Some(html)
    }
}
