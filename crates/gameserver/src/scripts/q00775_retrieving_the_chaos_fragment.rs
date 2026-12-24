//! Retrieving The Chaos Fragment (775) — port of
//! `dist/game/data/scripts/quests/Q00775_RetrievingTheChaosFragment/`:
//! Fragments of chaos for Leona Blackbird: 250 to 750 of them, daily, from 99
//! after "Elikia's Letter". F176 on the start button. F237: the larger
//! missions could be taken by a forged button, or changed for another once
//! under way.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const LEONA_BLACKBIRD: i32 = 31595;
const MONSTERS: [i32; 23] = [
    23388, 23387, 23385, 23384, 23386, 23395, 23397, 23399, 23398, 23395, 23396, 23357, 23356,
    23361, 23358, 23355, 23360, 23354, 23357, 23363, 23364, 23362, 23365,
];
const MIN_LEVEL: i32 = 99;
const CHAOS_FRAGMENT: i32 = 37766;
const INTERMEDIATE_SUPPLY_BOX: i32 = 47173;
const ADVANCED_SUPPLY_BOX: i32 = 47174;
/// Java pays `CHAOS_FRAGMENT` in this box's place, a quest item that the
/// `exitQuest` right after takes away again.
const BASIC_SUPPLY_BOX: i32 = 47172;

fn trust(ctx: &QuestCtx) -> i32 {
    ctx.faction_level(Faction::BlackbirdClan)
}
fn missions(ctx: &QuestCtx) -> &'static str {
    match trust(ctx) {
        ..1 => "31595-04.htm",
        1..2 => "31595-04a.htm",
        _ => "31595-04b.htm",
    }
}
pub struct Q00775RetrievingTheChaosFragment;

impl QuestScript for Q00775RetrievingTheChaosFragment {
    fn id(&self) -> i32 {
        775
    }

    fn name(&self) -> &'static str {
        "Q00775_RetrievingTheChaosFragment"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00775_RetrievingTheChaosFragment"
    }

    fn start_npcs(&self) -> &[i32] {
        &[LEONA_BLACKBIRD]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[LEONA_BLACKBIRD]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[CHAOS_FRAGMENT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || !ctx.other_quest_completed("Q10455_ElikiasLetter"))
            .then(|| "31595-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31595-02.htm" | "31595-03.htm" | "31595-04.htm" | "31595-04a.htm"
            | "31595-04b.htm" | "31595-06.html" | "31595-06a.html" | "31595-06b.html" => {}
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
            "31595-07.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
            }
            "31595-07a.html" if ctx.is_cond(1) && trust(ctx) >= 1 => {
                ctx.set_cond(3, true);
            }
            "31595-07b.html" if ctx.is_cond(1) && trust(ctx) >= 2 => {
                ctx.set_cond(4, true);
            }
            "31595-10.html" if ctx.cond() > 4 => {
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
                    12_113_489_880 * i64::from(size),
                    12_113_460 * i64::from(size),
                );
                ctx.add_faction_points(Faction::BlackbirdClan, 100 * size);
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
            (_, _) if ctx.is_created() => "31595-01.htm",
            (_, 1) if ctx.is_started() => missions(ctx),
            (_, 2) if ctx.is_started() => "31595-08.html",
            (_, 3) if ctx.is_started() => "31595-08a.html",
            (_, 4) if ctx.is_started() => "31595-08b.html",
            (_, _) if ctx.is_started() => "31595-09.html",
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
                && ctx.give_item_randomly(CHAOS_FRAGMENT, 1, i64::from(cond - 1) * 250, 1.0, true)
            {
                ctx.set_cond(cond + 3, true);
            }
        }
    }
}
