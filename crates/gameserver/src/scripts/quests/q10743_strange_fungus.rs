//! Strange Fungus (10743) — port of
//! `dist/game/data/scripts/quests/Q10743_StrangeFungus/`: every third
//! Growler a player kills brings out an Evolved Growler; ten Peculiar
//! Mushroom Spores from those, for Milone's leather shoes.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10743_StrangeFungus";

const LEIRA: i32 = 33952;
const MILONE: i32 = 33953;
const GROWLER: i32 = 23455;
const ROBUST_GROWLER: i32 = 23486;
const EVOLVED_GROWLER: i32 = 23456;
const PECULIAR_MUSHROOM_SPORE: i32 = 39530;
const LEATHER_SHOES: i32 = 37;

const MIN_LEVEL: i32 = 13;
const MAX_LEVEL: i32 = 20;
/// `Race.ERTHEIA` ordinal.
const ERTHEIA: i32 = 6;
const EVOLVED_SPAWN_VAR: &str = "EvolvedSpawn";
const KILL_COUNT_VAR: &str = "KillCount";
const TOP_CENTER: i32 = 2;
const CHECK_YOUR_EQUIPMENT_IN_YOUR_INVENTORY: i32 = 1802620;

pub struct Q10743StrangeFungus;

impl QuestScript for Q10743StrangeFungus {
    fn id(&self) -> i32 {
        10743
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10743_StrangeFungus"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LEIRA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LEIRA, MILONE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[GROWLER, ROBUST_GROWLER, EVOLVED_GROWLER]
    }
    fn quest_items(&self) -> &[i32] {
        &[PECULIAR_MUSHROOM_SPORE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() != ERTHEIA {
            return Some(String::new());
        }
        ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33952-00.htm")
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33952-02.htm" | "33953-02.html" | "33953-04.html" => {}
            "33952-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33953-03.html" => {
                if ctx.is_cond(2) {
                    ctx.add_exp_and_sp(93982, 0);
                    ctx.give_items(LEATHER_SHOES, 1);
                    ctx.send_screen_message_npc_string(
                        CHECK_YOUR_EQUIPMENT_IN_YOUR_INVENTORY,
                        TOP_CENTER,
                        10000,
                    );
                    ctx.exit_quest(false, true);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let html = match ctx.npc_id {
            LEIRA if ctx.is_created() => "33952-01.htm".to_string(),
            LEIRA if ctx.is_started() => if ctx.is_cond(1) {
                "33952-04.html"
            } else {
                "33952-05.html"
            }
            .to_string(),
            LEIRA if ctx.is_completed() => ctx.already_completed_html(),
            MILONE if ctx.is_started() && ctx.is_cond(1) => "33953-04.html".to_string(),
            MILONE if ctx.is_started() && ctx.is_cond(2) => "33953-01.html".to_string(),
            _ => ctx.no_quest_html(),
        };
        Some(html)
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_cond(1) || ctx.quest_items_count(PECULIAR_MUSHROOM_SPORE) >= 10
        {
            return;
        }
        match ctx.npc_id {
            GROWLER | ROBUST_GROWLER => {
                let kills = ctx.get_int(EVOLVED_SPAWN_VAR) + 1;
                if kills >= 3 {
                    if let Some((x, y, z, heading)) = ctx.npc_location(ctx.npc) {
                        let player = ctx.player;
                        if let Some(evolved) =
                            ctx.add_spawn(EVOLVED_GROWLER, (x, y, z, heading), false, 0, 0)
                        {
                            ctx.seed_npc_attack(evolved, player);
                        }
                    }
                    ctx.set_var(EVOLVED_SPAWN_VAR, "0");
                } else {
                    ctx.set_var(EVOLVED_SPAWN_VAR, kills.to_string());
                }
                let total = ctx.get_int(KILL_COUNT_VAR) + 1;
                ctx.set_var(KILL_COUNT_VAR, total.to_string());
            }
            EVOLVED_GROWLER => {
                let done = ctx.give_item_randomly(PECULIAR_MUSHROOM_SPORE, 1, 10, 1.0, true);
                if done {
                    ctx.set_cond(2, false);
                }
            }
            _ => {}
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if ctx.is_cond(1) {
            let kills = ctx.get_int(KILL_COUNT_VAR);
            if kills > 0 {
                return vec![(GROWLER, false, kills)];
            }
        }
        Vec::new()
    }
}
