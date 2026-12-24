//! Giant Of The Restoration Room (924) — port of
//! `dist/game/data/scripts/quests/Q00924_GiantOfTheRestorationRoom/`: The
//! giants of the restoration room for Shumadriba: 100 to 300 of them, more for
//! those the Giant Trackers trust, daily, from 100. F176 on the start button.
//! F237: the larger missions could be taken by a forged button, or changed for
//! another once under way.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::network::server_packets::quest_sounds;

const SHUMADRIBA: i32 = 34217;
const MONSTERS: [i32; 4] = [23727, 23728, 23729, 23750];
const BASIC_SUPPLY_BOX: i32 = 47359;
const INTERMEDIATE_SUPPLY_BOX: i32 = 47360;
const ADVANCED_SUPPLY_BOX: i32 = 47361;
const MIN_LEVEL: i32 = 100;
const ELIMINATE_THE_GIANT: i32 = 92411;

fn trust(ctx: &QuestCtx) -> i32 {
    ctx.faction_level(Faction::GiantTrackers)
}
fn missions(ctx: &QuestCtx) -> &'static str {
    match trust(ctx) {
        ..1 => "34217-04.htm",
        1..3 => "34217-04a.htm",
        _ => "34217-04b.htm",
    }
}
const KILLED: &str = "AncientGhosts";
pub struct Q00924GiantOfTheRestorationRoom;

impl QuestScript for Q00924GiantOfTheRestorationRoom {
    fn id(&self) -> i32 {
        924
    }

    fn name(&self) -> &'static str {
        "Q00924_GiantOfTheRestorationRoom"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00924_GiantOfTheRestorationRoom"
    }

    fn start_npcs(&self) -> &[i32] {
        &[SHUMADRIBA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[SHUMADRIBA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "34217-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34217-02.htm" | "34217-03.htm" | "34217-04.htm" | "34217-04a.htm"
            | "34217-04b.htm" | "34217-06.html" | "34217-06a.html" | "34217-06b.html" => {}
            "select_mission" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                return Some(missions(ctx).to_string());
            }
            "return" => {
                return Some(missions(ctx).to_string());
            }
            "34217-07.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
            }
            "34217-07a.html" if ctx.is_cond(1) && trust(ctx) >= 1 => {
                ctx.set_cond(3, true);
            }
            "34217-07b.html" if ctx.is_cond(1) && trust(ctx) >= 3 => {
                ctx.set_cond(4, true);
            }
            "34217-10.html" if ctx.cond() > 4 => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                let size = ctx.cond() - 4;
                let (rare, some, most) = match size {
                    1 => (
                        ADVANCED_SUPPLY_BOX,
                        INTERMEDIATE_SUPPLY_BOX,
                        BASIC_SUPPLY_BOX,
                    ),
                    2 => (
                        ADVANCED_SUPPLY_BOX,
                        BASIC_SUPPLY_BOX,
                        INTERMEDIATE_SUPPLY_BOX,
                    ),
                    _ => (
                        BASIC_SUPPLY_BOX,
                        INTERMEDIATE_SUPPLY_BOX,
                        ADVANCED_SUPPLY_BOX,
                    ),
                };
                let prize = match ctx.roll(100) {
                    ..2 => rare,
                    2..20 => some,
                    _ => most,
                };
                ctx.give_items(prize, 1);
                ctx.add_exp_and_sp(
                    14_831_100_000 * i64::from(size),
                    14_831_100 * i64::from(size),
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
            (_, _) if ctx.is_created() => "34217-01.htm",
            (_, 1) if ctx.is_started() => missions(ctx),
            (_, 2) if ctx.is_started() => "34217-08.html",
            (_, 3) if ctx.is_started() => "34217-08a.html",
            (_, 4) if ctx.is_started() => "34217-08b.html",
            (_, _) if ctx.is_started() => "34217-09.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.retarget_random_party_member(-1, 3) {
            return;
        }
        let cond = ctx.cond();
        if !(2..=4).contains(&cond) {
            return;
        }
        let killed = ctx.get_int(KILLED) + 1;
        ctx.set_var(KILLED, killed.to_string());
        // Java plays the item sound for every one, and the step's on top
        // at the last.
        ctx.play_sound(quest_sounds::ITEMGET);
        if killed >= (cond - 1) * 100 {
            ctx.set_cond(cond + 3, true);
        }
        ctx.send_npc_log_list();
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if ctx.cond() < 2 {
            return Vec::new();
        }
        vec![(ELIMINATE_THE_GIANT, true, ctx.get_int(KILLED))]
    }
}
