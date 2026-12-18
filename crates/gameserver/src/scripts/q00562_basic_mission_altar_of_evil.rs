//! Basic Mission: Altar of Evil (562) — port of
//! `dist/game/data/scripts/quests/Q00562_BasicMissionAltarOfEvil/`: Penny's
//! daily from 85 to 88: the way to Lapathia by Elisa, Bella and the Dark Elf
//! Village's teleport device, or straight there, and her two quests (581,
//! 582).
//!
//! F176 on the start button. F212: yesterday's 581 and 582 counted for
//! today; Lapathia's page gave a scroll of escape with every click, and
//! using hers took the player's own as well; the teleport device and
//! Lapathia set the quest back at any step, as did the buttons of the way;
//! and Penny's reminders at conds 2 to 4 were a missing page and the reward's.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::scripts::swampland_dailies;

pub const QUEST_NAME: &str = "Q00562_BasicMissionAltarOfEvil";
const PENNY: i32 = 34413;
const LAPATHIA: i32 = 34414;
const ELISA: i32 = 30848;
const BELLA: i32 = 30256;
const DE_VILLAGE_TELEPORT_DEVICE: i32 = 30134;
const SCROLL_OF_ESCAPE_BLOODY_SWAMPLAND: i32 = 39494;
const SCROLL_OF_ESCAPE_TOWN_OF_ADEN: i32 = 48413;
const MIN_LEVEL: i32 = 85;
const MAX_LEVEL: i32 = 88;
const TOWN_OF_ADEN: (i32, i32, i32) = (146632, 26760, -2213);
/// Lapathia has given her scroll.
const SCROLL_GIVEN: &str = "scroll";

pub struct Q00562BasicMissionAltarOfEvil;

/// Lapathia has been seen and both her quests are done.
fn is_done(ctx: &QuestCtx) -> bool {
    ctx.cond() >= 7
        || ctx.is_cond(6)
            && ctx.other_quest_done_today(swampland_dailies::Q00581.name)
            && ctx.other_quest_done_today(swampland_dailies::Q00582.name)
}

impl QuestScript for Q00562BasicMissionAltarOfEvil {
    fn id(&self) -> i32 {
        562
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00562_BasicMissionAltarOfEvil"
    }
    fn start_npcs(&self) -> &[i32] {
        &[PENNY]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[PENNY, LAPATHIA, ELISA, BELLA, DE_VILLAGE_TELEPORT_DEVICE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (!(MIN_LEVEL..=MAX_LEVEL).contains(&ctx.player_level())).then(|| "nolevel.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34413-02.htm" | "34413-03.htm" | "30256-02.html" | "34414-03.html" => {}
            "34413-04.htm" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
            }
            "34413-05.html" if ctx.is_cond(1) => ctx.set_cond(5, true),
            "34413-09.html" if ctx.is_cond(1) => ctx.set_cond(2, true),
            "30848-02.html" if ctx.is_cond(2) => ctx.set_cond(3, true),
            "30256-03.html" if ctx.is_cond(3) => ctx.set_cond(4, true),
            "34414-04.html" if ctx.is_cond(7) => {
                if ctx.get_int(SCROLL_GIVEN) == 0 {
                    ctx.set_var(SCROLL_GIVEN, "1");
                    ctx.give_items(SCROLL_OF_ESCAPE_TOWN_OF_ADEN, 1);
                }
            }
            "usescroll" if ctx.is_cond(7) => {
                ctx.set_cond(8, true);
                if ctx.take_items(SCROLL_OF_ESCAPE_TOWN_OF_ADEN, 1) {
                    let (x, y, z) = TOWN_OF_ADEN;
                    ctx.teleport_to(x, y, z);
                }
                return None;
            }
            "keepscroll" if ctx.is_cond(7) => {
                ctx.set_cond(8, true);
                return None;
            }
            "34413-07.html" if is_done(ctx) => {
                ctx.give_items(SCROLL_OF_ESCAPE_BLOODY_SWAMPLAND, 1);
                ctx.add_exp_and_sp(231_860_550, 231_840);
                ctx.add_faction_points(Faction::AdventureGuild, 200);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() && ctx.npc_id == PENNY {
            if !ctx.is_now_available() {
                return Some(ctx.already_completed_daily_html());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (PENNY, _) if ctx.is_created() => "34413-01.htm",
            _ if !ctx.is_started() => return Some(ctx.no_quest_html()),
            (PENNY, 1) => "34413-04.htm",
            (PENNY, 2..=4) => "34413-10.html",
            (PENNY, _) if is_done(ctx) => "34413-06.html",
            (PENNY, _) => "34413-08.html",
            (ELISA, 2) => "30848-01.html",
            (BELLA, 3) => "30256-01.html",
            (DE_VILLAGE_TELEPORT_DEVICE, 4) => {
                ctx.set_cond(5, true);
                "30134-01.html"
            }
            (LAPATHIA, 5) => {
                ctx.set_cond(6, true);
                "34414-01.html"
            }
            (LAPATHIA, 6) if is_done(ctx) => {
                ctx.set_cond(7, true);
                "34414-02.html"
            }
            (LAPATHIA, 6) => "34414-01.html",
            (LAPATHIA, 7) => "34414-02.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
