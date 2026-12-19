//! How to Cover Shilen's Eyes (667) — port of
//! `dist/game/data/scripts/quests/Q00667_HowToCoverShilensEyes/`: a daily
//! from 85 and amity level 1 with Arcturus or Colin: Anakim or Lilith, and a
//! Faction Amity Token doubles the points.
//!
//! F176 on the start button. F211: Java's level condition had no page, so a
//! player under 85 was shown nothing; and it asked for an Anakim and a Lilith
//! that nothing spawns, so the grand bosses count too. F233: the whole command
//! channel gets credit, for those two take 98 players at the least.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const ARCTURUS: i32 = 34267;
const COLIN: i32 = 30703;
/// Anakim and Lilith: Java's ids, which nothing spawns, and the grand bosses.
const BOSSES: [i32; 4] = [25915, 25919, 25286, 25283];
const FACTION_AMITY_TOKEN: i32 = 48030;
const MIN_LEVEL: i32 = 85;
const POINTS: i32 = 150;
const CREDIT_RANGE: i32 = 1000;

pub struct Q00667HowToCoverShilensEyes;

fn page(ctx: &QuestCtx, number: i32) -> String {
    let npc = if ctx.npc_id == ARCTURUS {
        "hunter_leader_arcturus"
    } else {
        "union_member_colin"
    };
    format!("{npc}_q0667_{number:02}.htm")
}

impl QuestScript for Q00667HowToCoverShilensEyes {
    fn id(&self) -> i32 {
        667
    }
    fn name(&self) -> &'static str {
        "Q00667_HowToCoverShilensEyes"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00667_HowToCoverShilensEyes"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ARCTURUS, COLIN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ARCTURUS, COLIN]
    }
    fn menu_select_npcs(&self) -> &[i32] {
        &[ARCTURUS, COLIN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &BOSSES
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || ctx.faction_level(Faction::HuntersGuild) < 1)
            .then(|| page(ctx, 2))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event != "quest_accept"
            || !ctx.has_qs()
            || !ctx.is_created()
            || self.start_condition_html(ctx).is_some()
        {
            return None;
        }
        ctx.start_quest();
        Some(page(ctx, 5))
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
            _ if ctx.is_created() => 1,
            1 => 6,
            _ => 7,
        };
        Some(page(ctx, number))
    }

    fn on_menu_select(&self, ctx: &mut QuestCtx, ask: i32, reply: i32) {
        if ask != self.id() || !ctx.has_qs() {
            return;
        }
        let number = match reply {
            1 => 3,
            2 => 4,
            1001 | 1002 if ctx.is_cond(2) => {
                let doubled = reply == 1002;
                if doubled && !ctx.take_items(FACTION_AMITY_TOKEN, 1) {
                    9
                } else {
                    ctx.exit_quest_type(QuestType::Daily, true);
                    let points = if doubled { 2 * POINTS } else { POINTS };
                    ctx.add_faction_points(Faction::HuntersGuild, points);
                    8
                }
            }
            _ => return,
        };
        let page = page(ctx, number);
        ctx.show_html_file(&page);
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        for player in ctx.players_for_each(true, true) {
            ctx.retarget(player);
            if ctx.is_cond(1) && ctx.in_range_of_npc(player, CREDIT_RANGE, true) {
                ctx.set_cond(2, true);
            }
        }
    }
}
