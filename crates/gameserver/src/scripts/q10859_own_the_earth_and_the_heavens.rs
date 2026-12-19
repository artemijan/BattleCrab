//! Own The Earth And The Heavens (10859) — port of
//! `dist/game/data/scripts/quests/Q10859_OwnTheEarthAndTheHeavens/`: Helios
//! felled, with a party near, for Kekropus, once, from 102 after "Superion
//! Appears". F176 on the start button. The fight is in `helios.rs`.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const KEKROPUS: i32 = 34222;
const HELIOS: i32 = 29305;
const BLOODY_ETERNAL_STONE_FRAGMENT: i32 = 37801;
const MIN_LEVEL: i32 = 102;

const RANGE: i32 = 1500;
pub struct Q10859OwnTheEarthAndTheHeavens;

impl QuestScript for Q10859OwnTheEarthAndTheHeavens {
    fn id(&self) -> i32 {
        10859
    }

    fn name(&self) -> &'static str {
        "Q10859_OwnTheEarthAndTheHeavens"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10859_OwnTheEarthAndTheHeavens"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KEKROPUS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KEKROPUS]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[HELIOS]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || !ctx.other_quest_completed("Q10856_SuperionAppears"))
            .then(|| "leader_kekrops_q10859_02.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "leader_kekrops_q10859_03.htm" | "leader_kekrops_q10859_04.htm" => {}
            "leader_kekrops_q10859_05.htm" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
            }
            "leader_kekrops_q10859_08.htm" if ctx.is_cond(2) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.exit_quest(false, true);
                ctx.give_items(BLOODY_ETERNAL_STONE_FRAGMENT, 1);
                ctx.add_exp_and_sp(895909764, 63997290);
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
            (_, _) if ctx.is_created() => "leader_kekrops_q10859_01.htm",
            (_, 1) if ctx.is_started() => "leader_kekrops_q10859_06.htm",
            (_, 2) if ctx.is_started() => "leader_kekrops_q10859_07.htm",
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
