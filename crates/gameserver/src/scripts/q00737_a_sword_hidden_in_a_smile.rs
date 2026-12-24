//! A Sword Hidden In A Smile (737) — port of
//! `dist/game/data/scripts/quests/Q00737_ASwordHiddenInASmile/`: Ten to thirty
//! proofs of liberty for Histy, daily, from 102 with the Giant Trackers'
//! trust. F176 on the start button. F237: the larger missions could be taken
//! by a forged button, or changed for another once under way.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const HISTY: i32 = 34243;
const MONSTERS: [i32; 2] = [23816, 23817];
const MIN_LEVEL: i32 = 102;
const FIGHTER_STONE_SHARD: i32 = 48166;
const PROOF_OF_LIBERTY: i32 = 48165;
const BASIC_SUPPLY_BOX: i32 = 48254;
const INTERMEDIATE_SUPPLY_BOX: i32 = 48255;
const ADVANCED_SUPPLY_BOX: i32 = 48256;

fn trust(ctx: &QuestCtx) -> i32 {
    ctx.faction_level(Faction::GiantTrackers)
}
fn missions(ctx: &QuestCtx) -> &'static str {
    match trust(ctx) {
        ..8 => "34243-04.htm",
        8..9 => "34243-04a.htm",
        _ => "34243-04b.htm",
    }
}
pub struct Q00737ASwordHiddenInASmile;

impl QuestScript for Q00737ASwordHiddenInASmile {
    fn id(&self) -> i32 {
        737
    }

    fn name(&self) -> &'static str {
        "Q00737_ASwordHiddenInASmile"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00737_ASwordHiddenInASmile"
    }

    fn start_npcs(&self) -> &[i32] {
        &[HISTY]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[HISTY]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[PROOF_OF_LIBERTY]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || ctx.faction_level(Faction::GiantTrackers) < 4)
            .then(|| "34243-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34243-02.htm" | "34243-03.htm" | "34243-04.htm" | "34243-04a.htm"
            | "34243-04b.htm" | "34243-06.html" | "34243-06a.html" | "34243-06b.html" => {}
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
            "34243-07.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
            }
            "34243-07a.html" if ctx.is_cond(1) && trust(ctx) >= 8 => {
                ctx.set_cond(3, true);
            }
            "34243-07b.html" if ctx.is_cond(1) && trust(ctx) >= 9 => {
                ctx.set_cond(4, true);
            }
            "34243-10.html" if ctx.cond() > 4 => {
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
                    22_221_427_950 * i64::from(size),
                    22_221_360 * i64::from(size),
                );
                ctx.add_faction_points(Faction::GiantTrackers, 100 * size);
                ctx.give_items(FIGHTER_STONE_SHARD, i64::from(size * 2 - 1));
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
            (_, _) if ctx.is_created() => "34243-01.htm",
            (_, 1) if ctx.is_started() => missions(ctx),
            (_, 2) if ctx.is_started() => "34243-08.html",
            (_, 3) if ctx.is_started() => "34243-08a.html",
            (_, 4) if ctx.is_started() => "34243-08b.html",
            (_, _) if ctx.is_started() => "34243-09.html",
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
            if (2..=4).contains(&cond)
                && ctx.give_item_randomly(PROOF_OF_LIBERTY, 1, i64::from(cond - 1) * 10, 1.0, true)
            {
                ctx.set_cond(cond + 3, true);
            }
        }
    }
}
