//! Temple Missionary (134) — port of
//! `dist/game/data/scripts/quests/Q00134_TempleMissionary/`: Glyvka sends
//! the player to Rouke; Cruma Marshlands fragments make experimental tools,
//! a tool used on a kill draws out a traitor, and three traitors' reports
//! earn the Temple Missionary's badge (for 137).
//!
//! F169: a kill credits a random party member on cond 3 but Java gives the
//! drops to the killer and moves the member's cond by the killer's reports;
//! here both are the member's.
//! Round 22: the go-ahead buttons take their own step only, and every page
//! answers at its own NPC.
//! F170: Rouke's report button skips the hunt and Glyvka's reward button
//! pays at any step; here they need the reports handed in.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00134_TempleMissionary";

// NPCs
const GLYVKA: i32 = 30067;
const ROUKE: i32 = 31418;
// Items
const GIANTS_EXPERIMENTAL_TOOL_FRAGMENT: i32 = 10335;
const GIANTS_EXPERIMENTAL_TOOL: i32 = 10336;
const GIANTS_TECHNOLOGY_REPORT: i32 = 10337;
const ROUKES_REPORT: i32 = 10338;
const BADGE_TEMPLE_MISSIONARY: i32 = 10339;
// Monsters
const CRUMA_MARSHLANDS_TRAITOR: i32 = 27339;
const MOBS: [(i32, i32); 7] = [
    (20157, 78), // Marsh Stakato
    (20229, 75), // Stinger Wasp
    (20230, 86), // Marsh Stakato Worker
    (20231, 83), // Toad Lord
    (20232, 81), // Marsh Stakato Soldier
    (20233, 95), // Marsh Spider
    (20234, 96), // Marsh Stakato Drone
];
const KILL_IDS: [i32; 8] = [
    CRUMA_MARSHLANDS_TRAITOR,
    MOBS[0].0,
    MOBS[1].0,
    MOBS[2].0,
    MOBS[3].0,
    MOBS[4].0,
    MOBS[5].0,
    MOBS[6].0,
];

const MIN_LEVEL: i32 = 35;
const MAX_REWARD_LEVEL: i32 = 41;
const FRAGMENT_COUNT: i64 = 10;
const REPORT_COUNT: i64 = 3;

pub struct Q00134TempleMissionary;

impl QuestScript for Q00134TempleMissionary {
    fn id(&self) -> i32 {
        134
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00134_TempleMissionary"
    }
    fn start_npcs(&self) -> &[i32] {
        &[GLYVKA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[GLYVKA, ROUKE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &KILL_IDS
    }
    fn quest_items(&self) -> &[i32] {
        &[
            GIANTS_EXPERIMENTAL_TOOL_FRAGMENT,
            GIANTS_EXPERIMENTAL_TOOL,
            GIANTS_TECHNOLOGY_REPORT,
            ROUKES_REPORT,
        ]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        // Each page is its NPC's: a button sent by hand at the other NPC
        // does nothing (J, fixed: Java acts on whichever NPC was last talked to).
        if !ctx.has_qs() || !event.starts_with(&ctx.npc_id.to_string()) {
            return None;
        }
        let talked = ctx.get_var("talk").is_some();
        match event {
            "30067-05.html" | "30067-09.html" | "31418-07.html" => {}
            "30067-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if ctx.player_level() < MIN_LEVEL {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            // J, fixed: Java moves these from any step, so a player with the
            // reports in hand could send the quest back to the start.
            "30067-06.html" if ctx.is_cond(1) => ctx.set_cond(2, true),
            "31418-03.html" if ctx.is_cond(2) => ctx.set_cond(3, true),
            "31418-08.html" if ctx.is_cond(4) && talked => {
                ctx.set_cond(5, true);
                ctx.give_items(ROUKES_REPORT, 1);
                ctx.unset("talk");
            }
            "30067-10.html" if ctx.is_cond(5) && talked => {
                ctx.give_items(BADGE_TEMPLE_MISSIONARY, 1);
                ctx.give_adena(15100, true);
                if ctx.player_level() < MAX_REWARD_LEVEL {
                    ctx.add_exp_and_sp(30000, 2000);
                }
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.retarget_random_party_member_on_cond(3) {
            return;
        }
        if ctx.npc_id == CRUMA_MARSHLANDS_TRAITOR {
            ctx.give_items(GIANTS_TECHNOLOGY_REPORT, 1);
            if ctx.quest_items_count(GIANTS_TECHNOLOGY_REPORT) >= REPORT_COUNT {
                ctx.set_cond(4, true);
            } else {
                ctx.play_sound(quest_sounds::ITEMGET);
            }
        } else if ctx.quest_items_count(GIANTS_EXPERIMENTAL_TOOL) > 0 {
            ctx.take_items(GIANTS_EXPERIMENTAL_TOOL, 1);
            if ctx.roll(100) != 0
                && let Some((x, y, z, heading)) = ctx.npc_location(ctx.npc)
            {
                ctx.add_spawn(
                    CRUMA_MARSHLANDS_TRAITOR,
                    (x + 20, y + 20, z, heading),
                    false,
                    60000,
                    0,
                );
            }
        } else {
            let chance = MOBS
                .iter()
                .find(|(id, _)| *id == ctx.npc_id)
                .map_or(0, |m| m.1);
            if ctx.roll(100) < chance {
                ctx.give_items(GIANTS_EXPERIMENTAL_TOOL_FRAGMENT, 1);
                ctx.play_sound(quest_sounds::ITEMGET);
            }
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let no_quest = ctx.no_quest_html();
        let talked = ctx.get_var("talk").is_some();
        let page = match ctx.npc_id {
            GLYVKA if ctx.is_created() => {
                if ctx.player_level() >= MIN_LEVEL {
                    "30067-01.htm"
                } else {
                    "30067-02.htm"
                }
            }
            GLYVKA if ctx.is_completed() => return Some(ctx.already_completed_html()),
            GLYVKA => match ctx.cond() {
                1 => "30067-04.html",
                2..=4 => "30067-07.html",
                5 if talked => "30067-09.html",
                5 => {
                    ctx.take_items(ROUKES_REPORT, -1);
                    ctx.set_var("talk", "1");
                    "30067-08.html"
                }
                _ => return Some(no_quest),
            },
            ROUKE if ctx.is_started() => {
                let fragments = ctx.quest_items_count(GIANTS_EXPERIMENTAL_TOOL_FRAGMENT);
                let reports = ctx.quest_items_count(GIANTS_TECHNOLOGY_REPORT);
                match ctx.cond() {
                    1 => "31418-01.html",
                    2 => "31418-02.html",
                    3 if fragments < FRAGMENT_COUNT && reports < REPORT_COUNT => "31418-04.html",
                    3 if fragments >= FRAGMENT_COUNT => {
                        let count = fragments / 10;
                        ctx.take_items(GIANTS_EXPERIMENTAL_TOOL_FRAGMENT, count * 10);
                        ctx.give_items(GIANTS_EXPERIMENTAL_TOOL, count);
                        "31418-05.html"
                    }
                    4 if talked => "31418-07.html",
                    4 if reports >= REPORT_COUNT => {
                        ctx.take_items(GIANTS_EXPERIMENTAL_TOOL_FRAGMENT, -1);
                        ctx.take_items(GIANTS_EXPERIMENTAL_TOOL, -1);
                        ctx.take_items(GIANTS_TECHNOLOGY_REPORT, -1);
                        ctx.set_var("talk", "1");
                        "31418-06.html"
                    }
                    5 => "31418-09.html",
                    _ => return Some(no_quest),
                }
            }
            _ => return Some(no_quest),
        };
        Some(page.to_string())
    }
}
