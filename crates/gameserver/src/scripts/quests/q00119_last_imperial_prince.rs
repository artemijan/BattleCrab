//! Last Imperial Prince (119) — port of
//! `dist/game/data/scripts/quests/Q00119_LastImperialPrince/`: the Nameless
//! Spirit sends a holder of the Antique Brooch to Nurse Devorin in Rune for
//! the lullaby she once sang. F176: the start button checks nothing; the
//! port checks level 74 and the brooch. F197: coming back without the
//! brooch ended the quest as completed, so it could never be taken again,
//! though the page says to try again once the brooch is found; the port
//! drops the quest instead.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q00119_LastImperialPrince";

// NPCs
const NAMELESS_SPIRIT: i32 = 31453;
const DEVORIN: i32 = 32009;
// Item
const ANTIQUE_BROOCH: i32 = 7262;
const MIN_LEVEL: i32 = 74;

fn has_brooch(ctx: &QuestCtx) -> bool {
    ctx.quest_items_count(ANTIQUE_BROOCH) > 0
}

pub struct Q00119LastImperialPrince;

impl QuestScript for Q00119LastImperialPrince {
    fn id(&self) -> i32 {
        119
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00119_LastImperialPrince"
    }
    fn start_npcs(&self) -> &[i32] {
        &[NAMELESS_SPIRIT]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[NAMELESS_SPIRIT, DEVORIN]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31453-02.htm" | "31453-03.htm" | "31453-10.html" => {}
            "31453-04.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if ctx.player_level() < MIN_LEVEL || !has_brooch(ctx) {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "31453-11.html" if ctx.is_started() && ctx.is_cond(2) => {
                ctx.give_adena(150_292, true);
                ctx.add_exp_and_sp(902_439, 90067);
                ctx.exit_quest(false, true);
            }
            "brooch" => {
                let page = if has_brooch(ctx) {
                    "32009-02.html"
                } else {
                    "32009-03.html"
                };
                return Some(page.to_string());
            }
            "32009-04.html" if ctx.is_started() && ctx.is_cond(1) && has_brooch(ctx) => {
                ctx.set_cond(2, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let spirit = ctx.npc_id == NAMELESS_SPIRIT;
        let page = if ctx.is_completed() {
            spirit.then_some("31453-06.html")
        } else if ctx.is_created() {
            Some(if ctx.player_level() >= MIN_LEVEL && has_brooch(ctx) {
                "31453-01.htm"
            } else {
                "31453-05.html"
            })
        } else if spirit {
            match ctx.cond() {
                1 if has_brooch(ctx) => Some("31453-07.html"),
                1 => {
                    ctx.exit_quest(true, true);
                    Some("31453-08.html")
                }
                2 => Some("31453-09.html"),
                _ => None,
            }
        } else {
            match ctx.cond() {
                1 => Some("32009-01.html"),
                2 => Some("32009-05.html"),
                _ => None,
            }
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }
}
