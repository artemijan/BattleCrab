//! Disappeared Sakum (10333) — port of
//! `dist/game/data/scripts/quests/Q10333_DisappearedSakum/`: Bathis sends the
//! player to Vent at Windmill Hill, who wants seven Lizardmen, five Vaku Orcs
//! and five badges off the spiders; Schunain pays.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10333_DisappearedSakum";

// NPCs
const BATHIS: i32 = 30332;
const VENT: i32 = 33176;
const SCHUNAIN: i32 = 33508;
const LIZARDMEN: i32 = 20030;
const VAKU_ORC: i32 = 20017;
const SPIDERS: [i32; 3] = [
    23094, // Poisonous Spider
    23021, // Giant Venomous Spider
    23095, // Archnid Predator
];
// Items
const BADGE: i32 = 17583;

const MIN_LEVEL: i32 = 18;
const MAX_LEVEL: i32 = 40;
const ERTHEIA: i32 = 6;

pub struct Q10333DisappearedSakum;

fn killed(npc: i32) -> String {
    format!("killed_{npc}")
}

impl QuestScript for Q10333DisappearedSakum {
    fn id(&self) -> i32 {
        10333
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10333_DisappearedSakum"
    }
    fn start_npcs(&self) -> &[i32] {
        &[BATHIS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[BATHIS, VENT, SCHUNAIN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[LIZARDMEN, VAKU_ORC, SPIDERS[0], SPIDERS[1], SPIDERS[2]]
    }
    fn quest_items(&self) -> &[i32] {
        &[BADGE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some("30332-09.html".to_string());
        }
        ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "30332-10.html")
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30332-02.htm" | "30332-03.htm" | "30332-04.htm" | "33176-02.html"
            | "33508-02.html" => Some(event.to_string()),
            "30332-05.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    ctx.set_cond(2, false); // arrow hack
                    ctx.set_cond(1, false);
                }
                Some(event.to_string())
            }
            "33176-03.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
                Some(event.to_string())
            }
            "33508-03.html" if ctx.is_cond(3) => {
                ctx.add_exp_and_sp(180000, 43);
                ctx.exit_quest(false, true);
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(2) {
            return;
        }
        let mut lizardmen = ctx.get_int(&killed(LIZARDMEN));
        let mut vaku = ctx.get_int(&killed(VAKU_ORC));
        match ctx.npc_id {
            LIZARDMEN => {
                if lizardmen < 7 {
                    lizardmen += 1;
                    ctx.set_var(&killed(LIZARDMEN), lizardmen.to_string());
                    ctx.play_sound(quest_sounds::ITEMGET);
                }
            }
            VAKU_ORC => {
                if vaku < 5 {
                    vaku += 1;
                    ctx.set_var(&killed(VAKU_ORC), vaku.to_string());
                    ctx.play_sound(quest_sounds::ITEMGET);
                }
            }
            _ => {
                if ctx.quest_items_count(BADGE) < 5 && ctx.roll(2) == 0 {
                    ctx.give_items(BADGE, 1);
                    ctx.play_sound(quest_sounds::ITEMGET);
                }
            }
        }
        if ctx.quest_items_count(BADGE) == 5 && lizardmen == 7 && vaku == 5 {
            ctx.set_cond(3, true);
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let mut html = ctx.no_quest_html();
        if ctx.is_created() {
            if ctx.npc_id == BATHIS {
                html = "30332-01.htm".to_string();
            }
        } else if ctx.is_started() {
            let page = match (ctx.npc_id, ctx.cond()) {
                (BATHIS, 0) => Some("30332-06.html"),
                (BATHIS, _) => Some("30332-07.html"),
                (VENT, 1) => Some("33176-01.html"),
                (VENT, 2) => Some("33176-04.html"),
                (VENT, 3) => Some("33176-05.html"),
                (SCHUNAIN, 3) => Some("33508-01.html"),
                _ => None,
            };
            if let Some(page) = page {
                html = page.to_string();
            }
        } else {
            html = match ctx.npc_id {
                BATHIS => "30332-08.html",
                VENT => "33176-06.html",
                _ => "33508-04.html",
            }
            .to_string();
        }
        Some(html)
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if ctx.is_started() && ctx.is_cond(2) {
            return vec![
                (LIZARDMEN, false, ctx.get_int(&killed(LIZARDMEN))),
                (VAKU_ORC, false, ctx.get_int(&killed(VAKU_ORC))),
            ];
        }
        Vec::new()
    }
}
