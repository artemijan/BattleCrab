//! A Spy Mission (10787) — port of
//! `dist/game/data/scripts/quests/Q10787_ASpyMission/`: after 10786, Shuvann
//! sends an Ertheia to search the suspicious boxes of the Fields of
//! Massacre for the embryos' missives; each box opened rouses the embryo
//! purifiers around it and vanishes.
//!
//! F191: the box's search button checks nothing about where it is pressed,
//! so a player could press it at Shuvann again and again, each press a 30%
//! chance at the missive, without going near a box. The port searches only
//! at a box. F176: the start button checks nothing; the port checks race,
//! level and 10786.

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

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() != ERTHEIA {
            return Some("33867-00.html".to_string());
        }
        if let Some(html) = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33867-01.htm") {
            return Some(html);
        }
        (!ctx.other_quest_completed(
            crate::scripts::quests::q10786_resident_problem_solver::QUEST_NAME,
        ))
        .then(|| "33867-01.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let mut page = event;
        match event {
            "33867-03.htm" | "33867-04.htm" => {}
            "33867-05.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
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
                        ctx.add_exp_and_sp(17234475, 750);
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

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        Some(if ctx.npc_id == SHUVANN {
            if ctx.is_created() {
                "33867-02.htm".to_string()
            } else if ctx.is_started() {
                if ctx.is_cond(1) {
                    "33867-06.html"
                } else {
                    "33867-07.html"
                }
                .to_string()
            } else {
                ctx.already_completed_html()
            }
        } else if ctx.is_started() && ctx.is_cond(1) {
            "33994-01.html".to_string()
        } else {
            ctx.no_quest_html()
        })
    }
}
