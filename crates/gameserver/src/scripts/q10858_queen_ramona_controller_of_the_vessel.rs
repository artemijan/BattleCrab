//! Queen Ramona Controller Of The Vessel (10858) — port of
//! `dist/game/data/scripts/quests/Q10858_QueenRamonaControllerOfTheVessel/`:
//! Queen Ramona felled, with a party near, for Kekropus, once, from 102 after
//! "Superion Appears". F176 on the start button. The fight is in
//! `ramona.rs`.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const KEKROPUS: i32 = 34222;
const RAMONA: i32 = 26143;
const SUPER_GIANT_CHAPTER_1: i32 = 46150;
const MIN_LEVEL: i32 = 102;

const RANGE: i32 = 1500;
pub struct Q10858QueenRamonaControllerOfTheVessel;

impl QuestScript for Q10858QueenRamonaControllerOfTheVessel {
    fn id(&self) -> i32 {
        10858
    }

    fn name(&self) -> &'static str {
        "Q10858_QueenRamonaControllerOfTheVessel"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10858_QueenRamonaControllerOfTheVessel"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KEKROPUS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KEKROPUS]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[RAMONA]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || !ctx.other_quest_completed("Q10856_SuperionAppears"))
            .then(|| "leader_kekrops_q10858_02.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "leader_kekrops_q10858_03.htm" | "leader_kekrops_q10858_04.htm" => {}
            "leader_kekrops_q10858_05.htm" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
            }
            "leader_kekrops_q10858_08.htm" if ctx.is_cond(2) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.exit_quest(false, true);
                ctx.give_items(SUPER_GIANT_CHAPTER_1, 1);
                ctx.add_exp_and_sp(1630746824, 14221620);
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
            (_, _) if ctx.is_created() => "leader_kekrops_q10858_01.htm",
            (_, 1) if ctx.is_started() => "leader_kekrops_q10858_06.htm",
            (_, 2) if ctx.is_started() => "leader_kekrops_q10858_07.htm",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.retarget_random_party_member(1, 3) {
            return;
        }
        if ctx.in_range_of_npc(ctx.player, RANGE, false) {
            ctx.set_cond(2, true);
        }
    }
}
