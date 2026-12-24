//! Bloody Battle - Meeting the Commander (10846) — port of
//! `dist/game/data/scripts/quests/Q10846_BloodyBattleMeetingTheCommander/`:
//! Burnstein felled in his command post, for Devianne, once, from 101 for
//! those the Royal Guards trust. F176 on the start button.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const HURAK: i32 = 34064;
const DEVIANNE: i32 = 34323;
const BURNSTEIN: i32 = 26136;
const RUNE_STONE: i32 = 39738;
const SCROLL_OF_ESCAPE_BLACKBIRD_CAMPSITE: i32 = 46158;
const MIN_LEVEL: i32 = 101;

pub struct Q10846BloodyBattleMeetingTheCommander;

impl QuestScript for Q10846BloodyBattleMeetingTheCommander {
    fn id(&self) -> i32 {
        10846
    }

    fn name(&self) -> &'static str {
        "Q10846_BloodyBattleMeetingTheCommander"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10846_BloodyBattleMeetingTheCommander"
    }

    fn start_npcs(&self) -> &[i32] {
        &[HURAK]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[HURAK, DEVIANNE]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[BURNSTEIN]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || ctx.faction_level(Faction::KingdomRoyalGuards) < 4)
            .then(|| "34064-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34064-02.htm" | "34064-03.htm" | "34064-04.htm" | "34323-02.html" => {}
            "34064-05.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34323-03.html" if ctx.is_cond(2) => {
                ctx.give_items(RUNE_STONE, 1);
                ctx.give_items(SCROLL_OF_ESCAPE_BLACKBIRD_CAMPSITE, 1);
                ctx.add_exp_and_sp(7_262_301_690, 17_429_400);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (HURAK, _) if ctx.is_created() => "34064-01.htm",
            (HURAK, 1) if ctx.is_started() => "34064-06.html",
            (DEVIANNE, 2) if ctx.is_started() => "34323-01.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        for player in ctx.players_for_each(true, false) {
            ctx.retarget(player);
            if ctx.is_cond(1) {
                ctx.set_cond(2, true);
            }
        }
    }
}
