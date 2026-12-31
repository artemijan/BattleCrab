//! Oath (464) — port of `dist/game/data/scripts/quests/Q00464_Oath/`: the
//! Monastery of Silence's monsters rarely drop a Strongbox of Promise, whose
//! page starts this daily from 82. Sophia names one of eight old friends to
//! return the book to, each with their own reward. F206: any of the eight
//! paid out the named one's reward; the port pays only at the one Sophia
//! named. Round 9: Sophia's buttons are answered only at Sophia; Java
//! named the friend and swapped the books at any NPC.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use commons::number::ToNumber;
use data::model::quest::state;

pub const QUEST_NAME: &str = "Q00464_Oath";

const SOPHIA: i32 = 32596;
/// Cond 2 onward: the friend Sophia names, her page's suffix, and the exp,
/// SP and adena for the book.
const FRIENDS: [(i32, &str, i64, i64, i64); 8] = [
    (30657, "", 15449, 17696, 42910),    // Seresin
    (30839, "a", 189_377, 21692, 52599), // Holly
    (30899, "b", 249_180, 28542, 69210), // Flauen
    (31350, "c", 249_180, 28542, 69210), // Dominic
    (30539, "d", 19408, 47062, 169_442), // Chichirin
    (30297, "e", 24146, 58551, 210_806), // Tobias
    (31960, "f", 15449, 17696, 42910),   // Buryun
    (31588, "g", 15449, 17696, 42910),   // Agnes
];
const TALK_NPCS: [i32; 9] = [
    SOPHIA, 30657, 30839, 30899, 31350, 30539, 30297, 31960, 31588,
];
const STRONGBOX: i32 = 15537;
const BOOK: i32 = 15538;
const BOOK2: i32 = 15539;
const MIN_LEVEL: i32 = 82;
/// Each monster and its strongbox chance out of 1000.
const MOBS: [(i32, i32); 12] = [
    (22789, 5),
    (22790, 5),
    (22791, 4),
    (22792, 4),
    (22793, 5),
    (22794, 6),
    (22795, 8),
    (22796, 9),
    (22797, 7),
    (22798, 9),
    (22799, 9),
    (22800, 10),
];
const MOB_IDS: [i32; 12] = {
    let mut ids = [0; 12];
    let mut i = 0;
    while i < ids.len() {
        ids[i] = MOBS[i].0;
        i += 1;
    }
    ids
};

/// The friend named at this cond.
fn friend(cond: i32) -> Option<&'static (i32, &'static str, i64, i64, i64)> {
    usize::try_from(cond - 2).ok().and_then(|i| FRIENDS.get(i))
}

pub struct Q00464Oath;

impl QuestScript for Q00464Oath {
    fn id(&self) -> i32 {
        464
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00464_Oath"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &TALK_NPCS
    }
    fn kill_npcs(&self) -> &[i32] {
        &MOB_IDS
    }
    fn item_talk_items(&self) -> &[i32] {
        &[STRONGBOX]
    }
    fn quest_items(&self) -> &[i32] {
        &[BOOK, BOOK2]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32596-02.html" | "32596-03.html" | "32596-04.html" if ctx.npc_id != SOPHIA => None,
            "32596-02.html" | "32596-03.html" => Some(event.to_string()),
            "32596-04.html" => {
                if ctx.quest_items_count(BOOK) == 0 {
                    return Some(ctx.no_quest_html());
                }
                let cond = 2 + ctx.roll(FRIENDS.len().to_i32());
                let &(npc, suffix, ..) = friend(cond)?;
                ctx.set_var("npc", npc.to_string());
                ctx.set_cond(cond, true);
                ctx.take_items(BOOK, 1);
                ctx.give_items(BOOK2, 1);
                Some(format!("32596-04{suffix}.html"))
            }
            "end_quest" => {
                let named = friend(ctx.cond()).filter(|f| f.0 == ctx.npc_id);
                let (Some(&(npc, _, exp, sp, adena)), true) =
                    (named, ctx.quest_items_count(BOOK2) > 0)
                else {
                    return Some(ctx.no_quest_html());
                };
                ctx.add_exp_and_sp(exp, sp);
                ctx.give_adena(adena, true);
                ctx.exit_quest_type(QuestType::Daily, true);
                Some(format!("{npc}-02.html"))
            }
            _ => None,
        }
    }

    fn on_item_talk(&self, ctx: &mut QuestCtx, _item_id: i32) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_started() {
            return Some("strongbox-02.html".to_string());
        }
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some("strongbox-03.html".to_string());
            }
            ctx.set_state(state::CREATED);
        }
        if ctx.player_level() < MIN_LEVEL {
            return Some("strongbox-00.htm".to_string());
        }
        ctx.start_quest();
        ctx.take_items(STRONGBOX, 1);
        ctx.give_items(BOOK, 1);
        Some("strongbox-01.htm".to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let named = friend(ctx.cond());
        if ctx.is_started() {
            if ctx.npc_id == SOPHIA {
                if ctx.is_cond(1) {
                    return Some("32596-01.html".to_string());
                }
                if let Some((_, suffix, ..)) = named {
                    return Some(format!("32596-05{suffix}.html"));
                }
            } else if named.is_some_and(|f| f.0 == ctx.npc_id) {
                return Some(format!("{}-01.html", ctx.npc_id));
            }
        }
        Some(ctx.no_quest_html())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let npc_id = ctx.npc_id;
        if MOBS
            .iter()
            .any(|&(id, chance)| id == npc_id && ctx.roll(1000) < chance)
        {
            ctx.drop_item_from_npc(STRONGBOX, 1);
        }
    }
}
