//! Parcel Delivery (13) — port of
//! `dist/game/data/scripts/quests/Q00013_ParcelDelivery/`: Fundin sends a
//! package to Vulcan. F176: the start button checks nothing and gave a
//! package on every press; the port checks level 74 and starts once.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q00013_ParcelDelivery";

const FUNDIN: i32 = 31274;
const VULCAN: i32 = 31539;
const PACKAGE: i32 = 7263;
const MIN_LEVEL: i32 = 74;

pub struct Q00013ParcelDelivery;

impl QuestScript for Q00013ParcelDelivery {
    fn id(&self) -> i32 {
        13
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00013_ParcelDelivery"
    }
    fn start_npcs(&self) -> &[i32] {
        &[FUNDIN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[FUNDIN, VULCAN]
    }
    fn quest_items(&self) -> &[i32] {
        &[PACKAGE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "31274-01.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(event.to_string());
        }
        match event {
            "31274-02.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    ctx.give_items(PACKAGE, 1);
                }
            }
            "31539-01.html" => {
                if !ctx.is_started() || !ctx.is_cond(1) || ctx.quest_items_count(PACKAGE) == 0 {
                    return Some("31539-02.html".to_string());
                }
                ctx.give_adena(271980, true);
                ctx.add_exp_and_sp(1_279_632, 307);
                ctx.exit_quest(false, true);
            }
            _ => {}
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            (ctx.npc_id == FUNDIN).then_some("31274-00.htm")
        } else if ctx.is_started() {
            match (ctx.cond(), ctx.npc_id) {
                (1, FUNDIN) => Some("31274-02.html"),
                (1, _) => Some("31539-00.html"),
                _ => None,
            }
        } else {
            return Some(ctx.already_completed_html());
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }
}
