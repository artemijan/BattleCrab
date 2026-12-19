//! Captive Demons (842) — port of
//! `dist/game/data/scripts/quests/Q00842_CaptiveDemons/`: Two or four hundred
//! of the captive demons put down for Sthor, daily, from 100 with the Giant
//! Trackers' trust. F176 on the start button. F237: the larger missions could
//! be taken by a forged button, or changed for another once under way.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::network::server_packets::quest_sounds;

const STHOR: i32 = 34219;
const MONSTERS: [i32; 4] = [23735, 23736, 23737, 23738];
const GIANT_TRACKERS_BASIC_SUPPLY_BOX: i32 = 47184;
const GIANT_TRACKERS_INTERMEDIATE_SUPPLY_BOX: i32 = 47185;
const GIANT_TRACKERS_ADVANCED_SUPPLY_BOX: i32 = 47186;
const MIN_LEVEL: i32 = 100;
const DEFEATING_THE_CAPTIVE_DEMONS: i32 = 84205;

fn trust(ctx: &QuestCtx) -> i32 {
    ctx.faction_level(Faction::GiantTrackers)
}
fn missions(ctx: &QuestCtx) -> &'static str {
    match trust(ctx) {
        ..3 => "34219-04.htm",
        _ => "34219-04a.htm",
    }
}
const KILLED: &str = "AncientGhosts";
pub struct Q00842CaptiveDemons;

impl QuestScript for Q00842CaptiveDemons {
    fn id(&self) -> i32 {
        842
    }

    fn name(&self) -> &'static str {
        "Q00842_CaptiveDemons"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00842_CaptiveDemons"
    }

    fn start_npcs(&self) -> &[i32] {
        &[STHOR]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[STHOR]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || ctx.faction_level(Faction::GiantTrackers) < 1)
            .then(|| "34219-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34219-02.htm" | "34219-03.htm" | "34219-04.htm" | "34219-04a.htm"
            | "34219-06.html" | "34219-06a.html" => {}
            "select_mission" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
                return Some(missions(ctx).to_string());
            }
            "return" => {
                return Some(missions(ctx).to_string());
            }
            "34219-07.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
            }
            "34219-07a.html" if ctx.is_cond(1) && trust(ctx) >= 3 => {
                ctx.set_cond(3, true);
            }
            "34219-10.html" if ctx.cond() > 3 => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                let size = ctx.cond() - 3;
                let (rare, some, most) = match size {
                    1 => (
                        GIANT_TRACKERS_ADVANCED_SUPPLY_BOX,
                        GIANT_TRACKERS_INTERMEDIATE_SUPPLY_BOX,
                        GIANT_TRACKERS_BASIC_SUPPLY_BOX,
                    ),
                    _ => (
                        GIANT_TRACKERS_ADVANCED_SUPPLY_BOX,
                        GIANT_TRACKERS_BASIC_SUPPLY_BOX,
                        GIANT_TRACKERS_INTERMEDIATE_SUPPLY_BOX,
                    ),
                };
                let prize = match ctx.roll(100) {
                    ..2 => rare,
                    2..20 => some,
                    _ => most,
                };
                ctx.give_items(prize, 1);
                ctx.add_exp_and_sp(
                    5_536_944_000 * i64::from(size),
                    13_288_590 * i64::from(size),
                );
                ctx.add_faction_points(Faction::GiantTrackers, 100 * size);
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
                return Some(ctx.already_completed_daily_html());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "34219-01.htm",
            (_, 1) if ctx.is_started() => missions(ctx),
            (_, 2) if ctx.is_started() => "34219-08.html",
            (_, 3) if ctx.is_started() => "34219-08a.html",
            (_, _) if ctx.is_started() => "34219-09.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.retarget_random_party_member(-1, 3) {
            return;
        }
        let cond = ctx.cond();
        if !(2..=3).contains(&cond) {
            return;
        }
        let killed = ctx.get_int(KILLED) + 1;
        ctx.set_var(KILLED, killed.to_string());
        if killed >= (cond - 1) * 200 {
            ctx.set_cond(cond + 2, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
        ctx.send_npc_log_list();
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if ctx.cond() < 2 {
            return Vec::new();
        }
        vec![(DEFEATING_THE_CAPTIVE_DEMONS, true, ctx.get_int(KILLED))]
    }
}
