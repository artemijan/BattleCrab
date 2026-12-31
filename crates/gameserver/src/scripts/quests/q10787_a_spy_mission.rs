//! The search button is taken only at a box, or it could be pressed anywhere
//! for another chance at the missive.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY,
    Cond::{Finished, Levels, Race},
    StartRule, TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10787_ASpyMission";

const SHUVANN: i32 = 33867;
const SUSPICIOUS_BOX: i32 = 33994;
const EMBRYO_PURIFIER: i32 = 27540;
const EMBRYO_MISSIVES: i32 = 39724;
const MIN_LEVEL: i32 = 61;
const MAX_LEVEL: i32 = 65;
const ERTHEIA: i32 = 6;
const ITEMGET_CHANCE: i32 = 30;

const START: &[StartRule] = &[
    (Race(ERTHEIA), "33867-00.html"),
    (Levels(MIN_LEVEL, MAX_LEVEL), "33867-01.htm"),
    (
        Finished(super::q10786_resident_problem_solver::QUEST_NAME),
        "33867-01.htm",
    ),
];

const TALK: &[TalkPage] = &[
    (SHUVANN, Created, "33867-02.htm"),
    (SHUVANN, At(1), "33867-06.html"),
    (SHUVANN, Started, "33867-07.html"),
    (SHUVANN, Completed, ALREADY_COMPLETED),
    (ANY, At(1), "33994-01.html"),
];

pub struct Q10787ASpyMission;

impl QuestScript for Q10787ASpyMission {
    fn id(&self) -> i32 {
        10787
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10787_ASpyMission"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SHUVANN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SHUVANN, SUSPICIOUS_BOX]
    }
    fn quest_items(&self) -> &[i32] {
        &[EMBRYO_MISSIVES]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let mut page = event;
        match event {
            "33867-03.htm" | "33867-04.htm" => {}
            "33867-05.htm" => {
                ctx.accept_quest()?;
            }
            "33994-02.html" => {
                if ctx.npc_id != SUSPICIOUS_BOX {
                    return None;
                }
                if ctx.is_started() && ctx.is_cond(1) {
                    if ctx.roll(100) < ITEMGET_CHANCE {
                        ctx.give_items(EMBRYO_MISSIVES, 1);
                        ctx.set_cond(2, true);
                        page = "33994-03.html";
                    }
                    let player = ctx.player;
                    for mob in ctx.npcs_near(EMBRYO_PURIFIER, 150) {
                        ctx.npc_attack_player_desire(mob, player);
                    }
                    ctx.add_timer("DESPAWN", 1000, ctx.npc, 0);
                }
            }
            "33867-08.html" => {
                if ctx.is_started() && ctx.is_cond(2) {
                    ctx.give_story_quest_reward();
                    if ctx.player_level() >= MIN_LEVEL {
                        ctx.add_exp_and_sp(17_234_475, 750);
                    }
                    ctx.exit_quest(false, true);
                }
            }
            _ => return None,
        }
        Some(page.to_string())
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if event == "DESPAWN"
            && ctx.npc != 0
            && crate::game_loop::npc::npc_id_of(ctx.world, ctx.npc) == Some(SUSPICIOUS_BOX)
        {
            ctx.delete_npc_of(ctx.npc);
        }
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }
}
