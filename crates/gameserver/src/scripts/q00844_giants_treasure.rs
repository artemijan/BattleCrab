//! Giants Treasure (844) — port of
//! `dist/game/data/scripts/quests/Q00844_GiantsTreasure/`: Ten or twenty old
//! boxes of the giants for Krenaht, daily, from 100 with the Giant Trackers'
//! trust. F176 on the start button. F237: the larger missions could be taken
//! by a forged button, or changed for another once under way.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const KRENAHT: i32 = 34237;
const MONSTERS: [i32; 4] = [23730, 23731, 23732, 23751];
const MIN_LEVEL: i32 = 100;
const OLD_BOX: i32 = 47212;
const GIANT_TRACKERS_BASIC_SUPPLY_BOX: i32 = 47359;
const GIANT_TRACKERS_INTERMEDIATE_SUPPLY_BOX: i32 = 47360;
const GIANT_TRACKERS_ADVANCED_SUPPLY_BOX: i32 = 47361;

fn trust(ctx: &QuestCtx) -> i32 {
    ctx.faction_level(Faction::GiantTrackers)
}
fn missions(ctx: &QuestCtx) -> &'static str {
    match trust(ctx) {
        ..4 => "34237-04.htm",
        _ => "34237-04a.htm",
    }
}
pub struct Q00844GiantsTreasure;

impl QuestScript for Q00844GiantsTreasure {
    fn id(&self) -> i32 {
        844
    }

    fn name(&self) -> &'static str {
        "Q00844_GiantsTreasure"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00844_GiantsTreasure"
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
        &[OLD_BOX]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || ctx.faction_level(Faction::GiantTrackers) < 2)
            .then(|| "34237-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34237-02.htm" | "34237-03.htm" | "34237-04.htm" | "34237-04a.htm"
            | "34237-06.html" | "34237-06a.html" => {}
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
            "34237-07.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
            }
            "34237-07a.html" if ctx.is_cond(1) && trust(ctx) >= 4 => {
                ctx.set_cond(3, true);
            }
            "34237-10.html" if ctx.cond() > 3 => {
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
                    5_932_440_000 * i64::from(size),
                    14_237_820 * i64::from(size),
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
            (_, _) if ctx.is_created() => "34237-01.htm",
            (_, 1) if ctx.is_started() => missions(ctx),
            (_, 2) if ctx.is_started() => "34237-08.html",
            (_, 3) if ctx.is_started() => "34237-08a.html",
            (_, _) if ctx.is_started() => "34237-09.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, false) {
            if !ctx.in_range_of_npc(player, range, true) {
                continue;
            }
            ctx.retarget(player);
            let cond = ctx.cond();
            if (2..=3).contains(&cond)
                && ctx.give_item_randomly(OLD_BOX, 1, i64::from(cond - 1) * 10, 1.0, true)
            {
                ctx.set_cond(cond + 2, true);
            }
        }
    }
}
