//! Purifying Souls (772) — port of
//! `dist/game/data/scripts/quests/Q00772_PurifyingSouls/`: Fifty souls of
//! darkness from the Land of Chaos for Quincy, and faint souls of light for
//! more, daily, from 99. F176 on the start button. F237: the souls went to the
//! killer, whoever of the party the quest was counted for.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const QUINCY: i32 = 33838;
const MONSTERS: [i32; 8] = [23330, 23337, 23332, 23333, 23334, 25927, 23335, 23336];
const SOUL_OF_DARKNESS: i32 = 36680;
const FAINT_SOUL_OF_LIGHT: i32 = 36696;
const ELEXIR_OF_LIFE: i32 = 30357;
const ELEXIR_OF_MIND: i32 = 30358;
const ELEXIR_OF_BLESSING: i32 = 32316;
const SOE_LEND_OF_CHAOS: i32 = 37018;
const ELMORES_MYSTERIUS_BOX: i32 = 37021;
const ELMORES_NOBLE_BOX: i32 = 37022;
const ENERGY_OF_DESTRUCTION: i32 = 35562;
const MIN_LEVEL: i32 = 99;

pub struct Q00772PurifyingSouls;

impl QuestScript for Q00772PurifyingSouls {
    fn id(&self) -> i32 {
        772
    }

    fn name(&self) -> &'static str {
        "Q00772_PurifyingSouls"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00772_PurifyingSouls"
    }

    fn start_npcs(&self) -> &[i32] {
        &[QUINCY]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[QUINCY]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[SOUL_OF_DARKNESS, FAINT_SOUL_OF_LIGHT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "33838-0.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33838-2.htm" | "33838-3.htm" | "33838-7.html" | "33838-8.html" => {}
            "33838-4.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33838-9.html" if ctx.is_cond(2) && ctx.quest_items_count(SOUL_OF_DARKNESS) >= 50 => {
                match ctx.quest_items_count(FAINT_SOUL_OF_LIGHT) {
                    ..1000 => {}
                    1000..2000 => ctx.give_items(ELMORES_MYSTERIUS_BOX, 1),
                    _ => {
                        ctx.give_items(ELMORES_NOBLE_BOX, 1);
                        ctx.give_items(ENERGY_OF_DESTRUCTION, 1);
                    }
                }
                for item in [ELEXIR_OF_LIFE, ELEXIR_OF_MIND, ELEXIR_OF_BLESSING] {
                    ctx.give_items(item, 5);
                }
                ctx.give_items(SOE_LEND_OF_CHAOS, 1);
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
                return Some("33838-10.htm".to_string());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "33838-1.htm",
            (_, 1) if ctx.is_started() => "33838-5.html",
            (_, 2) if ctx.is_started() => "33838-6.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.retarget_random_party_member(-1, 3) {
            return;
        }
        if ctx.is_cond(1) && ctx.give_item_randomly(SOUL_OF_DARKNESS, 1, 50, 0.1, true) {
            ctx.set_cond(2, true);
        }
        if ctx.roll(100) < 40 {
            ctx.give_items(FAINT_SOUL_OF_LIGHT, 1);
        }
    }
}
