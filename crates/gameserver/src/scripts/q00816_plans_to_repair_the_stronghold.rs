//! Plans To Repair The Stronghold (816) — port of
//! `dist/game/data/scripts/quests/Q00816_PlansToRepairTheStronghold/`:
//! Materials of the Sel Mahum-held stronghold for Adolph: 200 to 800 of them,
//! more for those the Kingdom's Royal Guards trust, daily, from 101. F176 on
//! the start button. F237: the larger missions could be taken by a forged
//! button, or changed for another once under way; and the largest gave two
//! basic boxes or nothing, for all three chances read alike: it pays like the
//! third now, twice.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const ADOLPH: i32 = 34058;
const MONSTERS: [i32; 8] = [23505, 23506, 23507, 23508, 23509, 23510, 23511, 23512];
const MATERIAL_QUEST: i32 = 46142;
const BASIC_SUPPLY_BOX: i32 = 47175;
const INTERMEDIATE_SUPPLY_BOX: i32 = 47176;
const ADVANCED_SUPPLY_BOX: i32 = 47177;
const MIN_LEVEL: i32 = 101;

fn trust(ctx: &QuestCtx) -> i32 {
    ctx.faction_level(Faction::KingdomRoyalGuards)
}
fn missions(ctx: &QuestCtx) -> &'static str {
    match trust(ctx) {
        ..1 => "34058-04.htm",
        1..3 => "34058-04a.htm",
        3..6 => "34058-04b.htm",
        _ => "34058-04d.htm",
    }
}
pub struct Q00816PlansToRepairTheStronghold;

impl QuestScript for Q00816PlansToRepairTheStronghold {
    fn id(&self) -> i32 {
        816
    }

    fn name(&self) -> &'static str {
        "Q00816_PlansToRepairTheStronghold"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00816_PlansToRepairTheStronghold"
    }

    fn start_npcs(&self) -> &[i32] {
        &[ADOLPH]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[ADOLPH]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[MATERIAL_QUEST]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "34058-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34058-02.htm" | "34058-03.htm" | "34058-04.htm" | "34058-04a.htm"
            | "34058-04b.htm" | "34058-04d.htm" | "34058-06.html" | "34058-06a.html"
            | "34058-06b.html" | "34058-06d.html" => {}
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
            "34058-07.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
            }
            "34058-07a.html" if ctx.is_cond(1) && trust(ctx) >= 1 => {
                ctx.set_cond(3, true);
            }
            "34058-07b.html" if ctx.is_cond(1) && trust(ctx) >= 3 => {
                ctx.set_cond(4, true);
            }
            "34058-07d.html" if ctx.is_cond(1) && trust(ctx) >= 6 => {
                ctx.set_cond(5, true);
            }
            "34058-10.html" if ctx.cond() >= 6 => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                let size = i64::from(ctx.cond()) - 5;
                let boxes = if size == 4 { 2 } else { 1 };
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
                ctx.give_items(prize, boxes);
                ctx.add_exp_and_sp(18_155_754_360 * size, 18_155_700 * size);
                ctx.add_faction_points(Faction::KingdomRoyalGuards, 100 * size as i32);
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
            (_, _) if ctx.is_created() => "34058-01.htm",
            (_, 1) if ctx.is_started() => missions(ctx),
            (_, 2) if ctx.is_started() => "34058-08.html",
            (_, 3) if ctx.is_started() => "34058-08a.html",
            (_, 4) if ctx.is_started() => "34058-08b.html",
            (_, 5) if ctx.is_started() => "34058-08d.html",
            (_, _) if ctx.is_started() => "34058-09.html",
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
            if (2..=5).contains(&cond)
                && ctx.give_item_randomly(MATERIAL_QUEST, 1, i64::from(cond - 1) * 200, 1.0, true)
            {
                ctx.set_cond(cond + 4, true);
            }
        }
    }
}
