//! Never Forget (10740) — port of
//! `dist/game/data/scripts/quests/Q10740_NeverForget/`: twenty Unnamed
//! Relics from the Keen Floatos and Ratels to the Remembrance Tower, which
//! lights up, then Sivanthe's ring and potions.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10740_NeverForget";

const SIVANTHE: i32 = 33951;
const REMEMBRANCE_TOWER: i32 = 33989;
const UNNAMED_RELICS: i32 = 39526;
const RING_OF_KNOWLEDGE: i32 = 875;
const HEALING_POTION: i32 = 1060;
/// Keen Floato, Ratel, Robust Ratel.
const MOBS: [i32; 3] = [23449, 23450, 23451];

const MIN_LEVEL: i32 = 8;
const MAX_LEVEL: i32 = 20;
/// `Race.ERTHEIA` ordinal.
const ERTHEIA: i32 = 6;
const TOP_CENTER: i32 = 2;
const CHECK_YOUR_EQUIPMENT_IN_YOUR_INVENTORY: i32 = 1802620;

pub struct Q10740NeverForget;

impl QuestScript for Q10740NeverForget {
    fn id(&self) -> i32 {
        10740
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10740_NeverForget"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SIVANTHE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SIVANTHE, REMEMBRANCE_TOWER]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MOBS
    }
    fn quest_items(&self) -> &[i32] {
        &[UNNAMED_RELICS]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() != ERTHEIA {
            return Some(String::new());
        }
        ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33951-07.htm")
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33951-02.htm" => {}
            "33951-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33989-02.html" => {
                if ctx.is_cond(2) && ctx.quest_items_count(UNNAMED_RELICS) >= 20 {
                    let npc = ctx.npc;
                    ctx.notify_script_event(
                        crate::scripts::ai::areas::faeron_village::remembrance_tower::SCRIPT_NAME,
                        "action",
                        npc,
                    );
                    ctx.take_items(UNNAMED_RELICS, -1);
                    ctx.set_cond(3, true);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let mut html = ctx.no_quest_html();
        match ctx.npc_id {
            SIVANTHE => {
                if ctx.is_created() {
                    html = "33951-01.htm".to_string();
                } else if ctx.is_completed() {
                    html = ctx.already_completed_html();
                } else {
                    match ctx.cond() {
                        1 => html = "33951-04.html".to_string(),
                        2 => html = "33951-05.html".to_string(),
                        3 => {
                            ctx.send_screen_message_npc_string(
                                CHECK_YOUR_EQUIPMENT_IN_YOUR_INVENTORY,
                                TOP_CENTER,
                                10000,
                            );
                            ctx.give_items(RING_OF_KNOWLEDGE, 2);
                            ctx.give_items(HEALING_POTION, 100);
                            ctx.add_exp_and_sp(24001, 0);
                            ctx.exit_quest(false, true);
                            html = "33951-06.html".to_string();
                        }
                        _ => {}
                    }
                }
            }
            REMEMBRANCE_TOWER if ctx.is_started() => match ctx.cond() {
                2 => html = "33989-01.html".to_string(),
                3 => html = "33989-03.html".to_string(),
                _ => {}
            },
            _ => {}
        }
        Some(html)
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs()
            && ctx.is_cond(1)
            && ctx.give_item_randomly(UNNAMED_RELICS, 1, 20, 1.0, true)
        {
            ctx.set_cond(2, false);
        }
    }
}
