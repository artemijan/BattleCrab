//! Divided Sakum, Kanilov (10336) — port of
//! `dist/game/data/scripts/quests/Q10336_DividedSakumKanilov/`: Zenath wants
//! Kanilov dead; back with Zenath the player gets Sakum's Sketch for the
//! Adventurers' Guildsman, who pays.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10336_DividedSakumKanilov";

// NPCs
const ZENATH: i32 = 33509;
const ADVENTURE_GUILDSMAN: i32 = 31795;
const KANILOV: i32 = 27451;
// Items
const SAKUM_SKETCH: i32 = 17584;

const MIN_LEVEL: i32 = 27;
const MAX_LEVEL: i32 = 40;

pub struct Q10336DividedSakumKanilov;

fn killed() -> String {
    format!("killed_{KANILOV}")
}

impl QuestScript for Q10336DividedSakumKanilov {
    fn id(&self) -> i32 {
        10336
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10336_DividedSakumKanilov"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ZENATH]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ZENATH, ADVENTURE_GUILDSMAN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[KANILOV]
    }
    fn quest_items(&self) -> &[i32] {
        &[SAKUM_SKETCH]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if let Some(html) = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33509-08.html") {
            return Some(html);
        }
        if !ctx
            .other_quest_completed(crate::scripts::quests::q10335_request_to_find_sakum::QUEST_NAME)
        {
            return Some("33509-08.html".to_string());
        }
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33509-02.htm" | "31795-05.html" => Some(event.to_string()),
            "33509-03.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                Some(event.to_string())
            }
            "31795-06.html" if ctx.is_cond(3) => {
                ctx.add_exp_and_sp(500000, 120);
                ctx.exit_quest(false, true);
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs() && ctx.is_started() && ctx.is_cond(1) {
            ctx.set_var(&killed(), "1");
            ctx.set_cond(2, true);
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let zenath = ctx.npc_id == ZENATH;
        let mut html = ctx.no_quest_html();
        if ctx.is_created() {
            html = if zenath {
                "33509-01.htm"
            } else {
                "31795-02.html"
            }
            .to_string();
        } else if ctx.is_started() {
            let page = match ctx.cond() {
                1 => Some(if zenath {
                    "33509-04.html"
                } else {
                    "31795-01.html"
                }),
                2 if zenath => {
                    ctx.set_cond(3, false);
                    ctx.give_items(SAKUM_SKETCH, 1);
                    Some("33509-05.html")
                }
                2 => Some("31795-03.html"),
                3 => Some(if zenath {
                    "33509-06.html"
                } else {
                    "31795-04.html"
                }),
                _ => None,
            };
            if let Some(page) = page {
                html = page.to_string();
            }
        } else {
            html = if zenath {
                "33509-07.html"
            } else {
                "31795-07.html"
            }
            .to_string();
        }
        Some(html)
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if ctx.is_started() && ctx.is_cond(1) {
            return vec![(KANILOV, false, ctx.get_int(&killed()))];
        }
        Vec::new()
    }
}
