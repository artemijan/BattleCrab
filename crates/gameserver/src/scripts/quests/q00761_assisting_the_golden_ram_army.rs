//! Assisting the Golden Ram Army (761) — port of
//! `dist/game/data/scripts/quests/Q00761_AssistingTheGoldenRamArmy/`: Pierce's
//! daily for non-Ertheia fighters at 65–70 in the Swamp of Screams. Fifty
//! Intact Stakato Shells open the hand-in, and every Intact Stakato Talon
//! gathered after them raises the pay. F176: the start button checks
//! nothing; the port checks race, level and class group.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::scripts::quests::q10751_winds_of_fate_encounters::TOP_CENTER;
use data::model::quest::state;
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00761_AssistingTheGoldenRamArmy";

const PIERCE: i32 = 31553;
const MONSTERS: [i32; 10] = [
    21508, // Splinter Stakato
    21509, // Splinter Stakato Worker
    21510, // Splinter Stakato Soldier
    21511, // Splinter Stakato Drone
    21513, // Needle Stakato
    21514, // Needle Stakato Worker
    21515, // Needle Stakato Soldier
    21516, // Needle Stakato Drone
    21517, // Needle Stakato Drone
    21518, // Frenzied Stakato Soldier
];
// Items
const SHELL: i32 = 36668; // Intact Stakato Shell
const TALON: i32 = 36669; // Intact Stakato Talon
const STEEL_DOOR_BOX: i32 = 37391; // Steel Door Guild Reward Box (Low-grade)
/// Minimum talon count, exp, sp and boxes, best first.
const REWARD: [(i64, i64, i64, i64); 10] = [
    (900, 141_403_500, 33_930, 10),
    (800, 127_263_150, 30_537, 9),
    (700, 113_122_800, 27_144, 8),
    (600, 98_982_450, 23_751, 7),
    (500, 84_842_100, 20_358, 6),
    (400, 70_701_750, 16_965, 5),
    (300, 56_546_400, 13_572, 4),
    (200, 42_421_050, 10_179, 3),
    (100, 28_280_700, 6789, 2),
    (0, 14_140_350, 3393, 1),
];
const MIN_LEVEL: i32 = 65;
const MAX_LEVEL: i32 = 70;
const ERTHEIA: i32 = 6;
const CLASS_GROUP: &str = "FIGHTER_GROUP";
const YOU_CAN_GATHER_MORE: i32 = 1802543;

pub struct Q00761AssistingTheGoldenRamArmy;

impl QuestScript for Q00761AssistingTheGoldenRamArmy {
    fn id(&self) -> i32 {
        761
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00761_AssistingTheGoldenRamArmy"
    }
    fn start_npcs(&self) -> &[i32] {
        &[PIERCE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[PIERCE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[SHELL, TALON]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some("31553-10.html".to_string());
        }
        let refused =
            ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "").is_some() || !ctx.is_in_category(CLASS_GROUP);
        refused.then(|| "31553-11.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31553-02.htm" | "31553-03.htm" | "31553-07.html" | "31553-08.html" => {}
            "31553-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "31553-09.html" if ctx.is_started() && ctx.is_cond(2) => {
                let count = ctx.quest_items_count(TALON);
                let &(_, exp, sp, boxes) = REWARD.iter().find(|r| count >= r.0)?;
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(exp, sp);
                }
                ctx.give_items(STEEL_DOOR_BOX, boxes);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some(ctx.already_completed_daily_html());
            }
            ctx.set_state(state::CREATED);
        }
        Some(
            if ctx.is_created() {
                "31553-01.htm"
            } else if ctx.is_cond(1) {
                "31553-05.html"
            } else {
                "31553-06.html"
            }
            .to_string(),
        )
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || ctx.cond() > 2 || ctx.roll(100) >= 15 {
            return;
        }
        if ctx.quest_items_count(SHELL) < 50 {
            ctx.give_items(SHELL, 1);
            ctx.play_sound(quest_sounds::ITEMGET);
            if ctx.quest_items_count(SHELL) >= 50 {
                ctx.set_cond(2, true);
                ctx.send_screen_message_npc_string(YOU_CAN_GATHER_MORE, TOP_CENTER, 6000);
            }
        } else {
            ctx.give_items(TALON, 1);
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }
}
