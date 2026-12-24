//! Brothers Bound In Chains (500) — port of
//! `dist/game/data/scripts/quests/Q00500_BrothersBoundInChains/`: The Dark
//! Judge's penance for a murderer, from 85: while a Sin Eater watches, one
//! kill in twenty leaves a crumb of penitence, and ten of them forgive up to
//! ten kills, daily. F176 on the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const DARK_JUDGE: i32 = 30981;
const GEMSTONE_B: i32 = 2132;
const PENITENT_MANACLES: i32 = 36060;
const CRUMBS_OF_PENITENCE: i32 = 36077;
const HOUR_OF_PENITENCE: i32 = 15325;
const SIN_EATER: i32 = 16098;
const DROP_CHANCE: i32 = 5;
const MIN_LEVEL: i32 = 85;

const CRUMBS_NEEDED: i64 = 10;
const BUFF: &str = "buff";
pub struct Q00500BrothersBoundInChains;

impl QuestScript for Q00500BrothersBoundInChains {
    fn id(&self) -> i32 {
        500
    }

    fn name(&self) -> &'static str {
        "Q00500_BrothersBoundInChains"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00500_BrothersBoundInChains"
    }

    fn start_npcs(&self) -> &[i32] {
        &[DARK_JUDGE]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[DARK_JUDGE]
    }

    fn quest_items(&self) -> &[i32] {
        &[PENITENT_MANACLES, CRUMBS_OF_PENITENCE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let (kills, reputation) = ctx
            .world
            .objects
            .get_component::<crate::model::Player>(&ctx.player)
            .map_or((0, 0), |p| (p.pk_kills, p.reputation));
        (ctx.player_level() < MIN_LEVEL || kills <= 0 || reputation < 0)
            .then(|| "30981-nopk.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30981-02.htm" | "30981-03.htm" => {}
            "30981-06.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "30981-04.htm" => {
                if ctx.quest_items_count(GEMSTONE_B) < 200 {
                    return Some("30981-05.html".to_string());
                }
                ctx.take_items(GEMSTONE_B, 200);
                ctx.give_items(PENITENT_MANACLES, 1);
            }
            "30981-09.html" if ctx.is_started() => {
                if ctx.quest_items_count(CRUMBS_OF_PENITENCE) < CRUMBS_NEEDED {
                    ctx.set_cond(1, false);
                    return Some("30981-07.html".to_string());
                }
                ctx.take_items(CRUMBS_OF_PENITENCE, -1);
                let forgiven = 1 + ctx.roll(10);
                ctx.forgive_pk_kills(forgiven);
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
                return Some(ctx.no_quest_html());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "30981-01.htm",
            (_, 2) if ctx.is_started() => "30981-08.html",
            (_, _) if ctx.is_started() => "30981-07.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_agathion(&self, ctx: &mut QuestCtx, agathion_id: i32, summoned: bool) {
        if agathion_id != SIN_EATER || !ctx.has_qs() {
            return;
        }
        if summoned {
            ctx.start_quest_timer_on(BUFF, 2500, 0);
        } else {
            ctx.cancel_quest_timer_on(BUFF, 0);
            let player = ctx.player;
            ctx.stop_skill_effects(player, HOUR_OF_PENITENCE);
        }
    }

    fn on_timer(&self, ctx: &mut QuestCtx, name: &str) {
        if name == BUFF && ctx.agathion_id() == SIN_EATER {
            let player = ctx.player;
            ctx.apply_skill_effects(HOUR_OF_PENITENCE, 1, player, player);
            ctx.start_quest_timer_on(BUFF, 270_000, 0);
        }
    }

    fn on_monster_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs()
            || !ctx.is_started()
            || ctx.agathion_id() != SIN_EATER
            || !ctx.is_affected_by_skill(ctx.player, HOUR_OF_PENITENCE)
            || ctx.roll(100) >= DROP_CHANCE
        {
            return;
        }
        ctx.give_items(CRUMBS_OF_PENITENCE, 1);
        if !ctx.is_cond(2) && ctx.quest_items_count(CRUMBS_OF_PENITENCE) >= CRUMBS_NEEDED {
            ctx.set_cond(2, true);
        }
    }

    fn handles_global_events(&self) -> bool {
        true
    }
}
