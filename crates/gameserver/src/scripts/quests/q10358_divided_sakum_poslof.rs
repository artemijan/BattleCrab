//! Divided Sakum, Poslof (10358) — port of
//! `dist/game/data/scripts/quests/Q10358_DividedSakumPoslof/`: Lef wants
//! twenty Zombie Warriors and twenty-three Veelan Bugbear Warriors, then
//! Poslof; Lef's Sakum Sketch goes to the Adventurers' Guildsman, who pays.
//!
//! F168: Java's kill handler sets cond 4 on any of the three monsters at
//! cond 3, and counts a Poslof as a Veelan at cond 1. Here only Poslof
//! finishes cond 3, and only the two hunts count at cond 1.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10358_DividedSakumPoslof";

// NPCs
const LEF: i32 = 33510;
const ADVENTURER_GUIDE: i32 = 31795;
const ZOMBIE_WARRIOR: i32 = 20458;
const VEELEAN: i32 = 20402; // Veelan Bugbear Warrior
const POSLOF: i32 = 27452;
// Items
const SAKUM_SKETCH: i32 = 17585;

const MIN_LEVEL: i32 = 33;
const MAX_LEVEL: i32 = 40;

pub struct Q10358DividedSakumPoslof;

fn killed(npc: i32) -> String {
    format!("killed_{npc}")
}

impl QuestScript for Q10358DividedSakumPoslof {
    fn id(&self) -> i32 {
        10358
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10358_DividedSakumPoslof"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LEF]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LEF, ADVENTURER_GUIDE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[ZOMBIE_WARRIOR, VEELEAN, POSLOF]
    }
    fn quest_items(&self) -> &[i32] {
        &[SAKUM_SKETCH]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if !ctx.other_quest_completed(crate::scripts::quests::q10337_sakums_impact::QUEST_NAME) {
            return Some("33510-09.html".to_string());
        }
        ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33510-09.html")
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33510-02.htm" | "31795-04.html" => Some(event.to_string()),
            "33510-03.html" => {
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
            "31795-05.html" if ctx.is_cond(4) => {
                ctx.add_exp_and_sp(750000, 180);
                ctx.exit_quest(false, true);
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() {
            return;
        }
        if ctx.is_cond(1) && ctx.npc_id != POSLOF {
            let (slot, cap) = if ctx.npc_id == ZOMBIE_WARRIOR {
                (ZOMBIE_WARRIOR, 20)
            } else {
                (VEELEAN, 23)
            };
            let n = ctx.get_int(&killed(slot));
            if n < cap {
                ctx.set_var(&killed(slot), (n + 1).to_string());
                ctx.play_sound(quest_sounds::ITEMGET);
            }
            if ctx.get_int(&killed(ZOMBIE_WARRIOR)) == 20 && ctx.get_int(&killed(VEELEAN)) == 23 {
                ctx.set_cond(2, true);
            }
        } else if ctx.is_cond(3) && ctx.npc_id == POSLOF {
            ctx.set_var(&killed(POSLOF), "1");
            ctx.set_cond(4, false);
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let lef = ctx.npc_id == LEF;
        let mut html = ctx.no_quest_html();
        if ctx.is_created() {
            html = if lef { "33510-01.htm" } else { "31795-02.html" }.to_string();
        } else if ctx.is_started() {
            let page = match ctx.cond() {
                1 => Some(if lef {
                    "33510-04.html"
                } else {
                    "31795-01.html"
                }),
                2 if lef => {
                    ctx.set_cond(3, false);
                    ctx.give_items(SAKUM_SKETCH, 1);
                    Some("33510-05.html")
                }
                2 => Some("31795-01.html"),
                3 => Some(if lef {
                    "33510-06.html"
                } else {
                    "31795-01.html"
                }),
                4 => Some(if lef {
                    "33510-07.html"
                } else {
                    "31795-03.html"
                }),
                _ => None,
            };
            if let Some(page) = page {
                html = page.to_string();
            }
        } else {
            html = if lef {
                "33510-08.html"
            } else {
                "31795-06.html"
            }
            .to_string();
        }
        Some(html)
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_started() {
            return Vec::new();
        }
        if ctx.is_cond(1) {
            return vec![
                (ZOMBIE_WARRIOR, false, ctx.get_int(&killed(ZOMBIE_WARRIOR))),
                (VEELEAN, false, ctx.get_int(&killed(VEELEAN))),
            ];
        }
        if ctx.is_cond(3) {
            return vec![(POSLOF, false, ctx.get_int(&killed(POSLOF)))];
        }
        Vec::new()
    }
}
