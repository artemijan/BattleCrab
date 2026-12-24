//! The Seal of Shilen's daily and Penny's mission to it (493, 569) — port of
//! `Q00493_KickingOutUnwelcomeGuests` and `Q00569_BasicMissionSealOfShilen`
//! in `dist/game/data/scripts/quests/`.
//!
//! F176 on the start buttons. F215, all in 569: the reward was paid without
//! the daily; Georgio's button set the quest back at any step; yesterday's
//! daily counted for today; Georgio had nothing to say on sending the player
//! home, and on the next day offered the mission that only Penny gives.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const GEORGIO: i32 = 33515;

const KICKING_OUT_UNWELCOME_GUESTS: &str = "Q00493_KickingOutUnwelcomeGuests";
/// Resurrected Creation, Lunatic, Undead and Hellish Creature, Shilen's
/// Messenger: fifty of each.
const GUESTS: [i32; 5] = [23147, 23148, 23149, 23150, 23151];
const GUESTS_NEEDED: i32 = 50;

pub struct Q00493KickingOutUnwelcomeGuests;

impl QuestScript for Q00493KickingOutUnwelcomeGuests {
    fn id(&self) -> i32 {
        493
    }
    fn name(&self) -> &'static str {
        KICKING_OUT_UNWELCOME_GUESTS
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00493_KickingOutUnwelcomeGuests"
    }
    fn start_npcs(&self) -> &[i32] {
        &[GEORGIO]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[GEORGIO]
    }
    fn kill_npcs(&self) -> &[i32] {
        &GUESTS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < 95).then(|| "33515-10.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33515-02.htm" | "33515-03.htm" | "33515-04.htm" => {}
            "33515-05.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33515-08.html" if ctx.is_cond(2) => {
                ctx.add_exp_and_sp(2_926_255_980, 2_926_200);
                ctx.give_adena(1_187_940, true);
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
                return Some("33515-09.html".to_string());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = if ctx.is_created() {
            "33515-01.htm"
        } else if ctx.is_cond(1) {
            "33515-06.html"
        } else {
            "33515-07.html"
        };
        Some(page.to_string())
    }

    /// Java's `executeForEachPlayer(…, true, false)`: every party member on
    /// step 1 takes the kill, wherever they stand (no range check).
    /// `actionForEachPlayer` sends no log list itself; `addKillId`'s tail
    /// (`notify_kill`) sends the killer's alone.
    fn on_kill(&self, ctx: &mut QuestCtx) {
        for player in ctx.players_for_each(true, false) {
            ctx.retarget(player);
            if !ctx.is_cond(1) {
                continue;
            }
            let var = ctx.npc_id.to_string();
            let kills = ctx.get_int(&var);
            if kills < GUESTS_NEEDED {
                ctx.set_var(&var, (kills + 1).to_string());
            }
            if GUESTS
                .iter()
                .all(|guest| ctx.get_int(&guest.to_string()) >= GUESTS_NEEDED)
            {
                ctx.set_cond(2, true);
            }
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(1) {
            return Vec::new();
        }
        GUESTS
            .map(|guest| (guest, false, ctx.get_int(&guest.to_string())))
            .to_vec()
    }
}

const PENNY: i32 = 34413;
const SCROLL_OF_ESCAPE_SEAL_OF_SHILEN: i32 = 39504;
const SCROLL_OF_ESCAPE_TOWN_OF_ADEN: i32 = 48413;

pub struct Q00569BasicMissionSealOfShilen;

impl QuestScript for Q00569BasicMissionSealOfShilen {
    fn id(&self) -> i32 {
        569
    }
    fn name(&self) -> &'static str {
        "Q00569_BasicMissionSealOfShilen"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00569_BasicMissionSealOfShilen"
    }
    fn start_npcs(&self) -> &[i32] {
        &[PENNY]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[PENNY, GEORGIO]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let page = if !(94..=96).contains(&ctx.player_level()) {
            "nolevel.html"
        } else if ctx.faction_level(Faction::AdventureGuild) < 5 {
            "34413-00.htm"
        } else {
            return None;
        };
        Some(page.to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34413-02.htm" | "34413-03.htm" | "33515-02.html" => {}
            "34413-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33515-03.html" if ctx.is_cond(1) => ctx.set_cond(2, true),
            "34413-07.html" if ctx.is_cond(3) => {
                ctx.give_items(SCROLL_OF_ESCAPE_SEAL_OF_SHILEN, 1);
                ctx.add_exp_and_sp(731_563_995, 731_550);
                ctx.add_faction_points(Faction::AdventureGuild, 130);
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
            (PENNY, 2) => "34413-05.html",
            (PENNY, _) => "34413-06.html",
            (_, 1) => "33515-01.html",
            (_, 2) if ctx.other_quest_done_today(KICKING_OUT_UNWELCOME_GUESTS) => {
                ctx.set_cond(3, true);
                ctx.give_items(SCROLL_OF_ESCAPE_TOWN_OF_ADEN, 1);
                "33515-04.html"
            }
            (_, 2) => "33515-03.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
