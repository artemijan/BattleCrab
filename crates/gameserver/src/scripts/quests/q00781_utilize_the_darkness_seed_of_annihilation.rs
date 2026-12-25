//! Utilize The Darkness Seed Of Annihilation (781) — port of
//! `dist/game/data/scripts/quests/Q00781_UtilizeTheDarknessSeedOfAnnihilation/`:
//! 50 to 500 soul stone dusts from the Seed of Annihilation for Klemis, from
//! 85. F176 on the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const KLEMIS: i32 = 32734;
const MONSTER_LIST: [i32; 20] = [
    22746, 22747, 22748, 22749, 22750, 22751, 22752, 22753, 22754, 22755, 22756, 22757, 22758,
    22759, 22760, 22761, 22762, 22763, 22764, 22765,
];
const SOUL_STONE_DUST: i32 = 15536;
const SOUL_STONE_FRAGMENT: i32 = 15486;
const MIN_LEVEL: i32 = 85;

pub struct Q00781UtilizeTheDarknessSeedOfAnnihilation;

impl QuestScript for Q00781UtilizeTheDarknessSeedOfAnnihilation {
    fn id(&self) -> i32 {
        781
    }

    fn name(&self) -> &'static str {
        "Q00781_UtilizeTheDarknessSeedOfAnnihilation"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00781_UtilizeTheDarknessSeedOfAnnihilation"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KLEMIS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KLEMIS]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTER_LIST
    }

    fn quest_items(&self) -> &[i32] {
        &[SOUL_STONE_DUST]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "clemis_q0781_02.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "clemis_q0781_03.htm" | "clemis_q0781_09.htm" => {}
            "clemis_q0781_04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "clemis_q0781_08.htm" if ctx.is_cond(2) || ctx.is_cond(3) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                let dust = ctx.quest_items_count(SOUL_STONE_DUST);
                ctx.take_items(SOUL_STONE_DUST, dust);
                ctx.give_items(SOUL_STONE_FRAGMENT, dust / 5);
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
            (_, _) if ctx.is_created() => "clemis_q0781_01.htm",
            (_, 1) if ctx.is_started() => "clemis_q0781_05.htm",
            (_, 2) if ctx.is_started() => "clemis_q0781_06.htm",
            (_, 3) if ctx.is_started() => "clemis_q0781_07.htm",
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
            ctx.give_item_randomly(SOUL_STONE_DUST, 1, 500, 0.25, true);
            let dust = ctx.quest_items_count(SOUL_STONE_DUST);
            if ctx.is_cond(1) && dust >= 50 {
                ctx.set_cond(2, true);
            }
            if ctx.is_cond(2) && dust >= 500 {
                ctx.set_cond(3, true);
            }
        }
    }
}
