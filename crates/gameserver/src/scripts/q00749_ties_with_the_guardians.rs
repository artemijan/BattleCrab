//! Ties with the Guardians (749) — port of
//! `dist/game/data/scripts/quests/Q00749_TiesWithTheGuardians/`: Rafini's
//! daily from 88 to 100, for the Mother Tree Guardians: one of the Fairy
//! Settlement's dailies 773 and 774, or both from amity level 1. A Faction
//! Amity Token doubles the pay. F217.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00749_TiesWithTheGuardians";

const RAFINI: i32 = 34356;
const FACTION_AMITY_TOKEN: i32 = 48030;
const MIN_LEVEL: i32 = 88;
const MAX_LEVEL: i32 = 100;
/// The basic mission's pay; the intermediate one's is double.
const EXP: i64 = 1_288_579_410;
const SP: i64 = 1_288_530;
const POINTS: i32 = 100;

pub struct Q00749TiesWithTheGuardians;

/// 773 or 774 was handed in.
pub(super) fn issue_solved(ctx: &mut QuestCtx) {
    match ctx.cond() {
        2 => ctx.set_cond(4, true),
        3 => {
            let solved = ctx.memo_state_ex(RAFINI) + 1;
            if solved < 2 {
                ctx.set_memo_state_ex(RAFINI, solved);
                ctx.play_sound(quest_sounds::ITEMGET);
            } else {
                ctx.set_cond(5, true);
            }
        }
        _ => {}
    }
}

fn trusted(ctx: &QuestCtx) -> bool {
    ctx.faction_level(Faction::MotherTreeGuardians) >= 1
}

/// The choice of missions, by what the player may take.
fn missions(ctx: &QuestCtx) -> &'static str {
    if trusted(ctx) { "05a" } else { "05" }
}

fn page(number: &str) -> String {
    format!("guardian_rapini_q0749_{number}.htm")
}

impl QuestScript for Q00749TiesWithTheGuardians {
    fn id(&self) -> i32 {
        749
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00749_TiesWithTheGuardians"
    }
    fn start_npcs(&self) -> &[i32] {
        &[RAFINI]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[RAFINI]
    }
    fn menu_select_npcs(&self) -> &[i32] {
        &[RAFINI]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        match ctx.player_level() {
            level if level < MIN_LEVEL => Some(page("02")),
            level if level > MAX_LEVEL => Some(page("02a")),
            _ => None,
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "guardian_rapini_q0749_07.htm" => Some(event.to_string()),
            "back" if ctx.is_cond(1) => Some(page(missions(ctx))),
            "quest_accept" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                Some(page(missions(ctx)))
            }
            _ => None,
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some(ctx.already_completed_daily_html());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let number = match ctx.cond() {
            _ if ctx.is_created() => "01",
            1 => missions(ctx),
            2 => "11",
            3 => "11a",
            4 => "12",
            _ => "12a",
        };
        Some(page(number))
    }

    fn on_menu_select(&self, ctx: &mut QuestCtx, ask: i32, reply: i32) {
        if ask != self.id() || !ctx.has_qs() {
            return;
        }
        let number = match reply {
            1 => "03",
            2 => "04",
            10 if ctx.is_cond(1) => missions(ctx),
            11 if ctx.is_cond(1) => "09",
            // The page's button says 12, Java's script 13.
            12 | 13 if ctx.is_cond(1) && trusted(ctx) => "09a",
            21 if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
                "10"
            }
            22 if ctx.is_cond(1) && trusted(ctx) => {
                ctx.set_cond(3, true);
                "10a"
            }
            3101 | 3102 | 3201 | 3202 if ctx.player_level() >= MIN_LEVEL => {
                let intermediate = reply > 3200;
                if !ctx.is_cond(if intermediate { 5 } else { 4 }) {
                    return;
                }
                let token = reply % 100 == 2;
                if token && !ctx.take_items(FACTION_AMITY_TOKEN, 1) {
                    if intermediate { "14a" } else { "14" }
                } else {
                    let times = (1 + i32::from(intermediate)) * (1 + i32::from(token));
                    ctx.exit_quest_type(QuestType::Daily, true);
                    ctx.add_exp_and_sp(EXP * i64::from(times), SP * i64::from(times));
                    // Java pays the Giant Trackers, whose mission this is not
                    // (J, fixed): Rafini is a Mother Tree Guardian.
                    ctx.add_faction_points(Faction::MotherTreeGuardians, POINTS * times);
                    if intermediate { "13a" } else { "13" }
                }
            }
            _ => return,
        };
        ctx.show_html_file(&page(number));
    }
}
