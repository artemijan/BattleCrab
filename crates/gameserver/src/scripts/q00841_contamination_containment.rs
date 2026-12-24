//! Contamination Containment (841) — port of
//! `dist/game/data/scripts/quests/Q00841_ContaminationContainment/`: The
//! enraged nymphs for Guardian Irene: 30 to 90 of them, more for those the
//! Mother Tree Guardians trust, daily, from 102 after "Elven Botany"; an amity
//! token doubles the pay. F176 on the start button. F237: no kill was ever
//! counted once the mission was chosen, and Java asked for 100 to 300 where
//! the pages say 30 to 90. The weekly request (838) it reports to is an empty
//! shell in Java.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::network::server_packets::quest_sounds;

const IRENE: i32 = 34233;
const MONSTERS: [i32; 4] = [23786, 23787, 23788, 23789];
const PURIFIED_WATER: i32 = 47170;
const SUPPLY_BOX_BASIC: i32 = 47178;
const SUPPLY_BOX_INTERMEDIATE: i32 = 47179;
const SUPPLY_BOX_ADVANCED: i32 = 47180;
const FACTION_AMITY_TOKEN: i32 = 48030;
const MIN_LEVEL: i32 = 102;
const DEFEAT_THE_ENRAGED_NYMPH: i32 = 84105;

fn trust(ctx: &QuestCtx) -> i32 {
    ctx.faction_level(Faction::MotherTreeGuardians)
}
fn page(number: &str) -> String {
    format!("guardian_leader_q0841_{number}.htm")
}
/// The choice of missions on page `number`, by what the player may take.
fn missions(ctx: &QuestCtx, number: &str) -> String {
    let tier = match trust(ctx) {
        ..4 => "",
        4..5 => "a",
        _ => "b",
    };
    page(&format!("{number}{tier}"))
}
const KILLED: &str = "killed_Nymphs";
pub struct Q00841ContaminationContainment;

impl QuestScript for Q00841ContaminationContainment {
    fn id(&self) -> i32 {
        841
    }

    fn name(&self) -> &'static str {
        "Q00841_ContaminationContainment"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00841_ContaminationContainment"
    }

    fn start_npcs(&self) -> &[i32] {
        &[IRENE]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[IRENE]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[PURIFIED_WATER]
    }

    fn menu_select_npcs(&self) -> &[i32] {
        &[IRENE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.faction_level(Faction::MotherTreeGuardians) < 2 {
            Some("guardian_leader_q0841_02a.htm".to_string())
        } else if ctx.player_level() < MIN_LEVEL || !ctx.other_quest_completed("Q10851_ElvenBotany")
        {
            Some("guardian_leader_q0841_02.htm".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "guardian_leader_q0841_07.htm" | "guardian_leader_q0841_07a.htm" => {}
            "quest_accept" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                return Some(missions(ctx, "05"));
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
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "guardian_leader_q0841_01.htm",
            (_, 1) if ctx.is_started() => {
                return Some(missions(ctx, "08"));
            }
            (_, 2) if ctx.is_started() => "guardian_leader_q0841_11.htm",
            (_, 3) if ctx.is_started() => "guardian_leader_q0841_11a.htm",
            (_, 4) if ctx.is_started() => "guardian_leader_q0841_11b.htm",
            (_, 5) if ctx.is_started() => "guardian_leader_q0841_12.htm",
            (_, 6) if ctx.is_started() => "guardian_leader_q0841_12a.htm",
            (_, _) if ctx.is_started() => "guardian_leader_q0841_12b.htm",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        let cond = ctx.cond();
        if !(2..=4).contains(&cond) {
            return;
        }
        // Java's arms (dead behind its cond-1 check, F237) move on only at
        // the kill after the count is reached (`if (killed >= N) setCond;
        // else count++`), with no sound on it. J, fixed: the step moves on
        // the kill that reaches the 30/60/90 the pages ask for.
        let killed = ctx.get_int(KILLED) + 1;
        ctx.set_var(KILLED, killed.to_string());
        if killed >= (cond - 1) * 30 {
            ctx.set_cond(cond + 3, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !(2..=4).contains(&ctx.cond()) {
            return Vec::new();
        }
        vec![(DEFEAT_THE_ENRAGED_NYMPH, true, ctx.get_int(KILLED))]
    }

    fn on_menu_select(&self, ctx: &mut QuestCtx, ask: i32, reply: i32) {
        if ask != self.id() || !ctx.has_qs() {
            return;
        }
        let page = match reply {
            1 if ctx.is_created() => page("03"),
            2 if ctx.is_created() => page("04"),
            10 if ctx.is_cond(1) => missions(ctx, "06"),
            11 if ctx.is_cond(1) => page("09"),
            12 if ctx.is_cond(1) && trust(ctx) >= 4 => page("09a"),
            13 if ctx.is_cond(1) && trust(ctx) >= 5 => page("09b"),
            21 if ctx.is_cond(1) => {
                ctx.set_cond(2, false);
                ctx.give_items(PURIFIED_WATER, 1);
                page("10")
            }
            22 if ctx.is_cond(1) && trust(ctx) >= 4 => {
                ctx.set_cond(3, false);
                ctx.give_items(PURIFIED_WATER, 1);
                page("10a")
            }
            23 if ctx.is_cond(1) && trust(ctx) >= 5 => {
                ctx.set_cond(4, false);
                ctx.give_items(PURIFIED_WATER, 1);
                page("10b")
            }
            3101 | 3102 | 3201 | 3202 | 3301 | 3302 if ctx.cond() == reply / 100 - 30 + 4 => {
                let size = reply / 100 - 30;
                let tier = ["", "a", "b"][size as usize - 1];
                let doubled = reply % 100 == 2;
                if doubled && !ctx.take_items(FACTION_AMITY_TOKEN, 1) {
                    page(&format!("14{tier}"))
                } else {
                    ctx.exit_quest_type(QuestType::Daily, true);
                    let times = if doubled { 2 } else { 1 };
                    let (most, some, rare) = match size {
                        1 => (
                            SUPPLY_BOX_BASIC,
                            SUPPLY_BOX_INTERMEDIATE,
                            SUPPLY_BOX_ADVANCED,
                        ),
                        2 => (
                            SUPPLY_BOX_INTERMEDIATE,
                            SUPPLY_BOX_BASIC,
                            SUPPLY_BOX_ADVANCED,
                        ),
                        _ => (
                            SUPPLY_BOX_ADVANCED,
                            SUPPLY_BOX_INTERMEDIATE,
                            SUPPLY_BOX_BASIC,
                        ),
                    };
                    let prize = if ctx.roll(100) <= 60 {
                        most
                    } else if ctx.roll(100) <= 70 {
                        some
                    } else {
                        rare
                    };
                    ctx.give_items(prize, 1);
                    ctx.add_exp_and_sp(
                        5_536_944_000 * i64::from(size * times),
                        13_288_590 * i64::from(size * times),
                    );
                    ctx.add_faction_points(Faction::MotherTreeGuardians, 100 * size * times);
                    page(&format!("13{tier}"))
                }
            }
            _ => return,
        };
        ctx.show_html_file(&page);
    }
}
