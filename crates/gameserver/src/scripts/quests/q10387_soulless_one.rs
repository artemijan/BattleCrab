//! Soulless One (10387) — port of `Q10387_SoullessOne` in
//! `dist/game/data/scripts/quests/`: Spicula Zero in Nornil's Garden
//! (`crate::scripts::nornils_garden`).
//!
//! F176 on the start button. F215: the third reward is four pouches on
//! Verna's page and was one in the hand.

use crate::game_loop::quests::tables::{
    Cond::{Finished, MinLevel},
    StartRule, TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use crate::scripts::quests::q10386_mysterious_journey::MYSTERIOUS_JOURNEY;

pub const SOULLESS_ONE: &str = "Q10387_SoullessOne";

const HESED: i32 = 33780;
const VERNA: i32 = 33796;
const SPICULA_ZERO: i32 = 25901;
const SCROLL_ENCHANT_WEAPON_R: i32 = 17526;
const SCROLL_ENCHANT_ARMOR_R: i32 = 17527;
const SYNTHETIC_COKES: i32 = 36563;
const INGREDIENT_AND_HARDENER_POUCH_R: i32 = 34861;
const MIN_LEVEL: i32 = 93;
/// `Movie.SC_METUCELLAR_OPENING`.
const SC_METUCELLAR_OPENING: i32 = 74;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "33796-12.htm"),
    (Finished(MYSTERIOUS_JOURNEY), "33796-12.htm"),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (HESED, Created, "33780-01.htm"),
    (HESED, At(1), "33780-03.html"),
    (HESED, Completed, "33780-04.html"),
    (VERNA, At(1), "33796-01.htm"),
    (VERNA, At(2), "33796-06.html"),
    (VERNA, At(3), "33796-07.html"),
    (VERNA, Completed, "33796-11.htm"),
];

pub struct Q10387SoullessOne;

impl QuestScript for Q10387SoullessOne {
    fn id(&self) -> i32 {
        10387
    }
    fn name(&self) -> &'static str {
        SOULLESS_ONE
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10387_SoullessOne"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HESED]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HESED, VERNA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[SPICULA_ZERO]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let (item, count, armor_scrolls) = match event {
            "33796-02.html" | "33796-03.html" | "33796-04.html" | "33796-08.html"
            | "33796-09.html" => return Some(event.to_string()),
            "33780-02.htm" => {
                ctx.accept_quest()?;
                return Some(event.to_string());
            }
            "33796-05.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
                ctx.play_movie(ctx.player, SC_METUCELLAR_OPENING);
                return Some(event.to_string());
            }
            "reward1" => (SYNTHETIC_COKES, 68, 5),
            "reward2" => (SCROLL_ENCHANT_WEAPON_R, 1, 6),
            "reward3" => (INGREDIENT_AND_HARDENER_POUCH_R, 4, 5),
            _ => return None,
        };
        if !ctx.is_cond(3) {
            return None;
        }
        ctx.give_items(item, count);
        ctx.give_items(SCROLL_ENCHANT_ARMOR_R, armor_scrolls);
        if ctx.player_level() >= MIN_LEVEL {
            ctx.add_exp_and_sp(817_330_500, 196_159);
        }
        ctx.exit_quest(false, true);
        Some("33796-10.html".to_string())
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        // J, fixed: Java's `actionForEachPlayer` credits every party member
        // wherever they are; like the other boss-kill steps, only those
        // within the party range of Spicula get it.
        kills::each_near(ctx, |ctx| kills::advance(ctx, 2));
    }
}
