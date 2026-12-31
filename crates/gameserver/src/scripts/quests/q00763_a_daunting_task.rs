use crate::game_loop::quests::tables::{Cond::Levels, StartRule};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10751_winds_of_fate_encounters::TOP_CENTER;
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00763_ADauntingTask";

const ANDREI: i32 = 31292;
const JANITT: i32 = 33851;
const MONSTERS_MALICE: [i32; 4] = [21294, 21296, 23311, 23312];
const MONSTERS_EYE: [i32; 4] = [21295, 21297, 21299, 21304];
const MONSTERS: [i32; 8] = [21295, 21297, 21299, 21304, 21294, 21296, 23311, 23312];
const EYE: i32 = 36672;
const MALICE: i32 = 36673;
const NEEDED: i64 = 200;
const EXP: i64 = 474_767_890;
const SP: i64 = 5026;
const MIN_LEVEL: i32 = 70;
const MAX_LEVEL: i32 = 75;
const YOU_CAN_GATHER_MORE_POWERFUL_DARK_MALICE: i32 = 1_802_545;

const START: &[StartRule] = &[(Levels(MIN_LEVEL, MAX_LEVEL), "noLevel.html")];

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

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31292-02.htm" | "31292-03.htm" | "33851-02.html" => {}
            "31292-04.htm" => {
                ctx.accept_quest()?;
            }
            "33851-03.html" if ctx.npc_id == JANITT && ctx.is_started() && ctx.is_cond(1) => {
                ctx.set_cond(2, true);
            }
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
        if ctx.waits_for_reset() {
            return Some(ctx.already_completed_daily_html());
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
