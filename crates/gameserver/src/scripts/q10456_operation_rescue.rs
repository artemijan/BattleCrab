//! Operation Rescue (10456) — port of
//! `dist/game/data/scripts/quests/Q10456_OperationRescue/`: the captives of
//! Beleth's magic circle for Devianne: the guards of an abnormal circle give
//! them up, five in a hundred, once, from 99 with the Blackbird Clan's trust
//! after "Elikia's Letter". F176 on the start button.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const DEVIANNE: i32 = 31590;
const MONSTERS: [i32; 11] = [
    23354, 23355, 23356, 23357, 23358, 23360, 23361, 23362, 23363, 23364, 23365,
];
const MIN_LEVEL: i32 = 99;
const I_HOPE_THEY_ARE_SAFE: i32 = 545621;

pub struct Q10456OperationRescue;

impl QuestScript for Q10456OperationRescue {
    fn id(&self) -> i32 {
        10456
    }

    fn name(&self) -> &'static str {
        "Q10456_OperationRescue"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10456_OperationRescue"
    }

    fn start_npcs(&self) -> &[i32] {
        &[DEVIANNE]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[DEVIANNE]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("31590-00.htm".to_string())
        } else if ctx.faction_level(Faction::BlackbirdClan) < 2 {
            Some("31590-05.html".to_string())
        } else if !ctx.other_quest_completed("Q10455_ElikiasLetter") {
            Some("31590-00.htm".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31590-02.htm" | "31590-03.htm" => {}
            "31590-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                ctx.npc_say(I_HOPE_THEY_ARE_SAFE);
            }
            "31590-08.html" if ctx.is_cond(2) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.add_exp_and_sp(1_507_456_500, 3_617_880);
                ctx.give_adena(659_250, false);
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
            (_, _) if ctx.is_created() => "31590-01.htm",
            (_, 1) if ctx.is_started() => "31590-06.html",
            (_, _) if ctx.is_started() => "31590-07.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if ctx.is_cond(1) && ctx.npc_title(ctx.npc) == "Abnormal Magic Circle" && ctx.roll(100) < 5
        {
            ctx.set_cond(2, true);
        }
    }
}
