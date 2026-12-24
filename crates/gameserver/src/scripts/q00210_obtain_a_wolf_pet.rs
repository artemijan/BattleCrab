//! Obtain a Wolf Pet (210) — port of
//! `dist/game/data/scripts/quests/Q00210_ObtainAWolfPet/`. A pure dialog
//! chain: Lundy (30827, Gludin) sends you round three NPCs — Bella (30256)
//! → Bynn (30335) → Sydnia (30321) — and back to Lundy, who hands over the
//! **Wolf Collar** (2375), the summon item for the starter wolf pet (G29).
//!
//! One-time (`exitQuest(false)`), minimum level 15. The named
//! `Quest Q00210_ObtainAWolfPet` bypass drives every button, so the html
//! filenames are load-bearing.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const LUNDY: i32 = 30827;
const BELLA: i32 = 30256;
const BYNN: i32 = 30335;
const SYDNIA: i32 = 30321;
const WOLF_COLLAR: i32 = 2375;
const MIN_LEVEL: i32 = 15;

pub struct Q00210ObtainAWolfPet;

impl QuestScript for Q00210ObtainAWolfPet {
    fn id(&self) -> i32 {
        210
    }
    fn name(&self) -> &'static str {
        "Q00210_ObtainAWolfPet"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00210_ObtainAWolfPet"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LUNDY]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LUNDY, BELLA, BYNN, SYDNIA]
    }

    /// `addCondMinLevel(15, "no_level.htm")`.
    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "no_level.htm".to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            (ctx.npc_id == LUNDY).then_some("30827-01.htm")
        } else if ctx.is_started() {
            match ctx.npc_id {
                LUNDY if ctx.is_cond(1) || ctx.is_cond(2) => Some("30827-07.html"),
                LUNDY if ctx.is_cond(4) => Some("30827-04.html"),
                BELLA if ctx.is_cond(1) => Some("30256-01.html"),
                BYNN if ctx.is_cond(2) => Some("30335-01.html"),
                SYDNIA if ctx.is_cond(3) => Some("30321-01.html"),
                _ => None,
            }
        } else if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        } else {
            None
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            // `30827-04.htm` is listed in Java but no file by that name ships.
            "30827-02.htm" | "30827-04.htm" | "30256-02.html" => {}
            "30827-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "30256-03.html" if ctx.is_cond(1) => ctx.set_cond(2, false),
            "30335-02.html" if ctx.is_cond(2) => ctx.set_cond(3, false),
            "30321-02.html" if ctx.is_cond(3) => ctx.set_cond(4, false),
            "30827-05.html" if ctx.is_cond(4) => {
                ctx.reward_items(WOLF_COLLAR, 1);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }
}
