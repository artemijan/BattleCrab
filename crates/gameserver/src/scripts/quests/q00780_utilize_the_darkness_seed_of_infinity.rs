//! Utilize The Darkness Seed Of Infinity (780) — port of
//! `dist/game/data/scripts/quests/Q00780_UtilizeTheDarknessSeedOfInfinity/`:
//! 50 to 500 marred soul crystals from the Seed of Infinity for Officer
//! Tepios, from 95. F176 on the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const TEPIOS: i32 = 32530;
const MONSTER_LIST: [i32; 7] = [23405, 23406, 23407, 23409, 23411, 23412, 23413];
const MARRED_SOUL_CRYSTAL: i32 = 38580;
const FREED_SOUL_CRYSTAL: i32 = 38576;
const MIN_LEVEL: i32 = 95;

pub struct Q00780UtilizeTheDarknessSeedOfInfinity;

impl QuestScript for Q00780UtilizeTheDarknessSeedOfInfinity {
    fn id(&self) -> i32 {
        780
    }

    fn name(&self) -> &'static str {
        "Q00780_UtilizeTheDarknessSeedOfInfinity"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00780_UtilizeTheDarknessSeedOfInfinity"
    }

    fn start_npcs(&self) -> &[i32] {
        &[TEPIOS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[TEPIOS]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTER_LIST
    }

    fn quest_items(&self) -> &[i32] {
        &[MARRED_SOUL_CRYSTAL]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "officer_tepios_q0780_02.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "officer_tepios_q0780_03.htm" | "officer_tepios_q0780_09.htm" => {}
            "officer_tepios_q0780_04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "officer_tepios_q0780_08.htm" if ctx.is_cond(2) || ctx.is_cond(3) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                let crystals = ctx.quest_items_count(MARRED_SOUL_CRYSTAL);
                ctx.take_items(MARRED_SOUL_CRYSTAL, crystals);
                ctx.give_items(FREED_SOUL_CRYSTAL, crystals / 5);
                ctx.add_exp_and_sp(1_637_472_704, 0);
                ctx.exit_quest(true, true);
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
            (_, _) if ctx.is_created() => "officer_tepios_q0780_01.htm",
            (_, 1) if ctx.is_started() => "officer_tepios_q0780_05.htm",
            (_, 2) if ctx.is_started() => "officer_tepios_q0780_06.htm",
            (_, 3) if ctx.is_started() => "officer_tepios_q0780_07.htm",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        for player in ctx.players_for_each(true, false) {
            ctx.retarget(player);
            if !ctx.in_range_of_npc(player, 1000, true) || !(ctx.is_cond(1) || ctx.is_cond(2)) {
                continue;
            }
            ctx.give_item_randomly(MARRED_SOUL_CRYSTAL, 1, 500, 0.25, true);
            let crystals = ctx.quest_items_count(MARRED_SOUL_CRYSTAL);
            if ctx.is_cond(1) && crystals >= 50 {
                ctx.set_cond(2, true);
            }
            if ctx.is_cond(2) && crystals >= 500 {
                ctx.set_cond(3, true);
            }
        }
    }
}
