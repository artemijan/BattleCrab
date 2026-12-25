//! A Daunting Task (763) — port of
//! `dist/game/data/scripts/quests/Q00763_ADauntingTask/`, a repeatable quest
//! for levels 70–75: Captain Andrei sends the player to Janitt at the Wall of
//! Argos for two hundred each of Malice and Eye from the valley's beasts and
//! their slaves.
//!
//! F176: the start button checks nothing; the port checks the level band.
//! F196: Janitt's go-ahead button set the hunt step from any NPC at any
//! step, so pressing it with the bag full set the quest back; the port
//! takes it only at Janitt, before the hunt. And Andrei answered a quest in
//! progress with `31292-04.html`, a page that does not exist, so the dialog
//! went blank; the reminder page is `31292-04.htm`. Round 22: Andrei's
//! reward button answers at him only.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10751_winds_of_fate_encounters::TOP_CENTER;
use data::model::quest::state;
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00763_ADauntingTask";

// NPCs
const ANDREI: i32 = 31292;
const JANITT: i32 = 33851;
const MONSTERS_MALICE: [i32; 4] = [
    21294, // Canyon Antelope
    21296, // Canyon Bandersnatch
    23311, // Valley Buffalo
    23312, // Valley Grendel
];
const MONSTERS_EYE: [i32; 4] = [
    21295, // Canyon Antelope Slave
    21297, // Canyon Bandersnatch Slave
    21299, // Valley Buffalo Slave
    21304, // Valley Grendel Slave
];
const MONSTERS: [i32; 8] = [21295, 21297, 21299, 21304, 21294, 21296, 23311, 23312];
// Items
const EYE: i32 = 36672;
const MALICE: i32 = 36673;
const NEEDED: i64 = 200;
const EXP: i64 = 474_767_890;
const SP: i64 = 5026;
const MIN_LEVEL: i32 = 70;
const MAX_LEVEL: i32 = 75;
const YOU_CAN_GATHER_MORE_POWERFUL_DARK_MALICE: i32 = 1802545;

pub struct Q00763ADauntingTask;

impl QuestScript for Q00763ADauntingTask {
    fn id(&self) -> i32 {
        763
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00763_ADauntingTask"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ANDREI]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ANDREI, JANITT]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[EYE, MALICE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "noLevel.html")
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31292-02.htm" | "31292-03.htm" | "33851-02.html" => {}
            "31292-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33851-03.html" if ctx.npc_id == JANITT && ctx.is_started() && ctx.is_cond(1) => {
                ctx.set_cond(2, true);
            }
            // J, fixed: Java acts on whichever NPC was last talked to; this button
            // answers at its own NPC only.
            "31292-06.html" if ctx.npc_id == ANDREI && ctx.is_started() && ctx.is_cond(3) => {
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(EXP, SP);
                }
                ctx.take_items(EYE, -1);
                ctx.take_items(MALICE, -1);
                ctx.exit_quest(true, true);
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
        let page = if ctx.is_created() {
            "31292-01.htm"
        } else if ctx.npc_id == ANDREI {
            if ctx.is_cond(3) {
                "31292-05.html"
            } else {
                "31292-04.htm"
            }
        } else if ctx.is_cond(1) {
            "33851-01.html"
        } else {
            "33851-03.html"
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(2) {
            return;
        }
        let item = if MONSTERS_EYE.contains(&ctx.npc_id) {
            EYE
        } else if MONSTERS_MALICE.contains(&ctx.npc_id) {
            MALICE
        } else {
            return;
        };
        if ctx.quest_items_count(item) < NEEDED {
            ctx.give_items(item, 1);
            ctx.play_sound(quest_sounds::ITEMGET);
        }
        if ctx.quest_items_count(EYE) >= NEEDED && ctx.quest_items_count(MALICE) >= NEEDED {
            ctx.set_cond(3, true);
            ctx.send_screen_message_npc_string(
                YOU_CAN_GATHER_MORE_POWERFUL_DARK_MALICE,
                TOP_CENTER,
                6000,
            );
        }
    }
}
