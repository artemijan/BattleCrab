//! Giants Evolution (10538) — port of
//! `dist/game/data/scripts/quests/Q10538_GiantsEvolution/`: a hundred traces
//! from the giants' roots and essences for Retbach, whose shine energy raises
//! some of them, once, from 100 with the Giant Trackers' trust. F176 on the
//! start button.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const RETBACH: i32 = 34218;
const LESSER_GIANT_SOLDIER: i32 = 23748;
const ESSENCE_LASSER_GIANTS: i32 = 23754;
const ROOT_LASSER_GIANTS: i32 = 23749;
const DEMON_TRACE: i32 = 46755;
const GINATS_ENERGY: i32 = 35563;
const INJECT_SHINE_ENERGY: i32 = 18583;
const MIN_LEVEL: i32 = 100;

const RAISED_MS: u64 = 60_000;
pub struct Q10538GiantsEvolution;

impl QuestScript for Q10538GiantsEvolution {
    fn id(&self) -> i32 {
        10538
    }

    fn name(&self) -> &'static str {
        "Q10538_GiantsEvolution"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10538_GiantsEvolution"
    }

    fn start_npcs(&self) -> &[i32] {
        &[RETBACH]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[RETBACH]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[ESSENCE_LASSER_GIANTS, ROOT_LASSER_GIANTS]
    }

    fn skill_see_npcs(&self) -> &[i32] {
        &[ESSENCE_LASSER_GIANTS, ROOT_LASSER_GIANTS]
    }

    fn quest_items(&self) -> &[i32] {
        &[DEMON_TRACE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.faction_level(Faction::GiantTrackers) < 2 || ctx.player_level() < MIN_LEVEL)
            .then(|| "34218-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34218-02.htm" | "34218-03.htm" => {}
            "34218-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34218-06.html" if ctx.is_cond(2) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.add_exp_and_sp(16_610_832_000, 39_865_770);
                ctx.give_items(GINATS_ENERGY, 1);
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
            (_, _) if ctx.is_created() => "34218-01.htm",
            (_, 1) if ctx.is_started() => "34218-04.htm",
            (_, _) if ctx.is_started() => "34218-05.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if ctx.is_cond(1) && ctx.give_item_randomly_without_npc(DEMON_TRACE, 1, 100, 1.0, true) {
            ctx.set_cond(2, true);
        }
    }

    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32, _skill_level: i32, _targets: &[i32]) {
        if skill_id != INJECT_SHINE_ENERGY || !ctx.has_qs() || !ctx.is_cond(1) {
            return;
        }
        let (npc, player) = (ctx.npc, ctx.player);
        if ctx.roll(100) >= 30 || !ctx.is_affected_by_skill(npc, INJECT_SHINE_ENERGY) {
            return;
        }
        let Some(spot) = ctx.npc_location(npc) else {
            return;
        };
        if let Some(giant) = ctx.add_spawn(LESSER_GIANT_SOLDIER, spot, false, RAISED_MS, 0) {
            ctx.npc_attack_player_desire(giant, player);
        }
        ctx.delete_npc();
    }
}
