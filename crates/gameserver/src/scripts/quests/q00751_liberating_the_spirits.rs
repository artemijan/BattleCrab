//! Liberating the Spirits (751) — port of
//! `dist/game/data/scripts/quests/Q00751_LiberatingTheSpirits/`: Roderik's
//! daily, forty pieces of Deadman's Flesh and Scaldisect the Furious.
//!
//! F176 on the start button. F222: it paid at any step, and a party member's
//! quest gave the flesh to whoever struck the last blow.

use crate::game_loop::quests::tables::{
    ANY,
    Cond::MinLevel,
    StartRule, TalkPage,
    When::{At, Completed, Created, DoneToday, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::scripts::ai::areas::guillotine_fortress::SCALDISECT;
use crate::scripts::quests::q10751_winds_of_fate_encounters::TOP_CENTER;

const RODERIK: i32 = 30631;
const DEADMANS_FLESH: i32 = 34971;
const NEEDED: i64 = 40;
const MIN_LEVEL: i32 = 95;
const SUMMON_SCALDISECT_OF_HELLFIRE: i32 = 537_921;
/// Memo state: Scaldisect has been called.
const CALLED: i32 = 1;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "lvl.htm")];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, DoneToday, "30631-0.htm"),
    (ANY, Created, "30631.htm"),
    (ANY, At(1), "30631-3a.html"),
    (ANY, Started, "30631-4.html"),
    // Keeps the quest on the list after the daily reset, see `DoneToday`.
    (ANY, Completed, "30631-4.html"),
];

const KILL_NPCS: &[i32] = &[
    SCALDISECT, 23199, 23200, 23201, 23202, 23203, 23204, 23205, 23206, 23207, 23208, 23209, 23242,
    23243, 23244, 23245,
];

pub struct Q00751LiberatingTheSpirits;

impl QuestScript for Q00751LiberatingTheSpirits {
    fn id(&self) -> i32 {
        751
    }
    fn name(&self) -> &'static str {
        "Q00751_LiberatingTheSpirits"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00751_LiberatingTheSpirits"
    }
    fn start_npcs(&self) -> &[i32] {
        &[RODERIK]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[RODERIK]
    }
    fn kill_npcs(&self) -> &[i32] {
        KILL_NPCS
    }
    fn quest_items(&self) -> &[i32] {
        &[DEADMANS_FLESH]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        match event {
            "30631-1.htm" | "30631-2.htm" => {}
            "30631-3.html" => {
                ctx.accept_quest()?;
            }
            "30631-5.html" if ctx.is_cond(2) => {
                ctx.take_items(DEADMANS_FLESH, -1);
                ctx.add_exp_and_sp(600_000_000, 144_000);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.retarget_random_party_member(1, 3) {
            return;
        }
        let enough = ctx.give_item_randomly_without_npc(DEADMANS_FLESH, 1, NEEDED, 0.2, true);
        if enough && ctx.memo_state() != CALLED {
            ctx.set_memo_state(CALLED);
            ctx.send_screen_message_npc_string(SUMMON_SCALDISECT_OF_HELLFIRE, TOP_CENTER, 6000);
            if let Some((x, y, z, _)) = ctx.npc_location(ctx.npc) {
                ctx.add_spawn(SCALDISECT, (x + 100, y + 100, z, 0), false, 120_000, 0);
            }
        } else if ctx.npc_id == SCALDISECT
            && ctx.memo_state() == CALLED
            && ctx.quest_items_count(DEADMANS_FLESH) >= NEEDED
        {
            ctx.set_var(&SCALDISECT.to_string(), "1");
            ctx.send_npc_log_list();
            ctx.set_cond(2, true);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if ctx.memo_state() != CALLED {
            return Vec::new();
        }
        vec![(SCALDISECT, false, ctx.get_int(&SCALDISECT.to_string()))]
    }
}
