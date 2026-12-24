//! Obtaining Ferins Trust (790) — port of
//! `dist/game/data/scripts/quests/Q00790_ObtainingFerinsTrust/`: Souls of the
//! mutated spirits for Cyphona: 200 to 600 of them, more for those the
//! Unworldly Visitors trust, daily, from 102. F176 on the start button. F237:
//! the larger missions could be taken by a forged button, or changed for
//! another once under way.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const CYPHONA: i32 = 34055;
const MONSTERS: [i32; 16] = [
    23541, 23550, 23542, 23551, 23543, 23552, 23544, 23553, 23546, 23555, 23547, 23556, 23545,
    23557, 23549, 23558,
];
const MIN_LEVEL: i32 = 102;
const MUTATED_SPIRITS_SOUL: i32 = 45849;
const UNWORLDLY_VISITORS_BASIC_SUPPLY_BOX: i32 = 47181;
const UNWORLDLY_VISITORS_INTERMEDIATE_SUPPLY_BOX: i32 = 47182;
const UNWORLDLY_VISITORS_ADVANCED_SUPPLY_BOX: i32 = 47183;

fn trust(ctx: &QuestCtx) -> i32 {
    ctx.faction_level(Faction::UnworldlyVisitors)
}
fn missions(ctx: &QuestCtx) -> &'static str {
    match trust(ctx) {
        ..1 => "34055-04.htm",
        1..2 => "34055-04a.htm",
        _ => "34055-04b.htm",
    }
}
pub struct Q00790ObtainingFerinsTrust;

impl QuestScript for Q00790ObtainingFerinsTrust {
    fn id(&self) -> i32 {
        790
    }

    fn name(&self) -> &'static str {
        "Q00790_ObtainingFerinsTrust"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00790_ObtainingFerinsTrust"
    }

    fn start_npcs(&self) -> &[i32] {
        &[CYPHONA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[CYPHONA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[MUTATED_SPIRITS_SOUL]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "34055-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34055-02.htm" | "34055-03.htm" | "34055-04.htm" | "34055-04a.htm"
            | "34055-04b.htm" | "34055-06.html" | "34055-06a.html" | "34055-06b.html" => {}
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
            "34055-07.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
            }
            "34055-07a.html" if ctx.is_cond(1) && trust(ctx) >= 1 => {
                ctx.set_cond(3, true);
            }
            "34055-07b.html" if ctx.is_cond(1) && trust(ctx) >= 2 => {
                ctx.set_cond(4, true);
            }
            "34055-10.html" if ctx.cond() > 4 => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                let size = ctx.cond() - 4;
                let (rare, some, most) = match size {
                    1 => (
                        UNWORLDLY_VISITORS_ADVANCED_SUPPLY_BOX,
                        UNWORLDLY_VISITORS_INTERMEDIATE_SUPPLY_BOX,
                        UNWORLDLY_VISITORS_BASIC_SUPPLY_BOX,
                    ),
                    2 => (
                        UNWORLDLY_VISITORS_ADVANCED_SUPPLY_BOX,
                        UNWORLDLY_VISITORS_BASIC_SUPPLY_BOX,
                        UNWORLDLY_VISITORS_INTERMEDIATE_SUPPLY_BOX,
                    ),
                    _ => (
                        UNWORLDLY_VISITORS_BASIC_SUPPLY_BOX,
                        UNWORLDLY_VISITORS_INTERMEDIATE_SUPPLY_BOX,
                        UNWORLDLY_VISITORS_ADVANCED_SUPPLY_BOX,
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
                ctx.add_faction_points(Faction::UnworldlyVisitors, 100 * size);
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
            (_, _) if ctx.is_created() => "34055-01.htm",
            (_, 1) if ctx.is_started() => missions(ctx),
            (_, 2) if ctx.is_started() => "34055-08.html",
            (_, 3) if ctx.is_started() => "34055-08a.html",
            (_, 4) if ctx.is_started() => "34055-08b.html",
            (_, _) if ctx.is_started() => "34055-09.html",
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
                && ctx.give_item_randomly(
                    MUTATED_SPIRITS_SOUL,
                    1,
                    i64::from(cond - 1) * 200,
                    1.0,
                    true,
                )
            {
                ctx.set_cond(cond + 3, true);
            }
        }
    }
}
