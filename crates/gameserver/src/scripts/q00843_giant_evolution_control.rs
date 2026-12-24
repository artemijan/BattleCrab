//! Giant Evolution Control (843) — port of
//! `dist/game/data/scripts/quests/Q00843_GiantEvolutionControl/`: The marred
//! giants for Krenaht: 50 or 100 of them, daily, from 100 with the Giant
//! Trackers' trust; an amity token doubles the pay. F176 on the start button.
//! F237: Krenaht never gave the shine stone he talks of, and offered the
//! trusted the smaller mission only, once the window was closed. The weekly
//! request (837) it reports to is an empty shell in Java. The larger
//! mission's plain reward (3201) draws its box as the amity one (3202) does:
//! Java's 3201 copies the smaller mission's draw. Round 6: the reward has no
//! level check, as in Java.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::network::server_packets::quest_sounds;

const KRENAHT: i32 = 34237;
const MONSTERS: [i32; 4] = [23791, 23792, 23793, 23794];
const SHINE_STONE: i32 = 47171;
const SUPPLY_BOX_BASIC: i32 = 47184;
const SUPPLY_BOX_INTERMEDIATE: i32 = 47360;
const SUPPLY_BOX_ADVANCED: i32 = 47361;
const FACTION_AMITY_TOKEN: i32 = 48030;
const MIN_LEVEL: i32 = 100;
const ELIMINATE_THE_MARRED_GIANT: i32 = 84305;

fn trust(ctx: &QuestCtx) -> i32 {
    ctx.faction_level(Faction::GiantTrackers)
}
fn page(number: &str) -> String {
    format!("giantchaser_officer_q0843_{number}.htm")
}
/// The choice of missions on page `number`, by what the player may take.
fn missions(ctx: &QuestCtx, number: &str) -> String {
    let tier = match trust(ctx) {
        ..5 => "",
        _ => "a",
    };
    page(&format!("{number}{tier}"))
}
const KILLED: &str = "843";
pub struct Q00843GiantEvolutionControl;

impl QuestScript for Q00843GiantEvolutionControl {
    fn id(&self) -> i32 {
        843
    }

    fn name(&self) -> &'static str {
        "Q00843_GiantEvolutionControl"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00843_GiantEvolutionControl"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KRENAHT]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KRENAHT]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[SHINE_STONE]
    }

    fn menu_select_npcs(&self) -> &[i32] {
        &[KRENAHT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.faction_level(Faction::GiantTrackers) < 2 || ctx.player_level() < MIN_LEVEL)
            .then(|| "giantchaser_officer_q0843_02a.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "giantchaser_officer_q0843_07.htm" => {}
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
            (_, _) if ctx.is_created() => "giantchaser_officer_q0843_01.htm",
            (_, 1) if ctx.is_started() => {
                return Some(missions(ctx, "08"));
            }
            (_, 2) if ctx.is_started() => "giantchaser_officer_q0843_11.htm",
            (_, 3) if ctx.is_started() => "giantchaser_officer_q0843_11a.htm",
            (_, 4) if ctx.is_started() => "giantchaser_officer_q0843_12.htm",
            (_, _) if ctx.is_started() => "giantchaser_officer_q0843_12a.htm",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        let cond = ctx.cond();
        if !(2..=3).contains(&cond) {
            return;
        }
        let killed = ctx.get_int(KILLED) + 1;
        ctx.set_var(KILLED, killed.to_string());
        if killed >= (cond - 1) * 50 {
            ctx.set_cond(cond + 2, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !(2..=3).contains(&ctx.cond()) {
            return Vec::new();
        }
        vec![(ELIMINATE_THE_MARRED_GIANT, true, ctx.get_int(KILLED))]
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
            12 if ctx.is_cond(1) && trust(ctx) >= 5 => page("09a"),
            // Java's `setCond(n)`: no sound.
            21 if ctx.is_cond(1) => {
                ctx.set_cond(2, false);
                ctx.give_items(SHINE_STONE, 1);
                page("10")
            }
            22 if ctx.is_cond(1) && trust(ctx) >= 5 => {
                ctx.set_cond(3, false);
                ctx.give_items(SHINE_STONE, 1);
                page("10a")
            }
            // Java checks no level here, unlike the other faction dailies.
            3101 | 3102 | 3201 | 3202 if ctx.cond() == reply / 100 - 30 + 3 => {
                let size = reply / 100 - 30;
                let tier = ["", "a"][size as usize - 1];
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
                        _ => (
                            SUPPLY_BOX_INTERMEDIATE,
                            SUPPLY_BOX_BASIC,
                            SUPPLY_BOX_ADVANCED,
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
                    ctx.add_faction_points(Faction::GiantTrackers, 100 * size * times);
                    page(&format!("13{tier}"))
                }
            }
            _ => return,
        };
        ctx.show_html_file(&page);
    }
}
