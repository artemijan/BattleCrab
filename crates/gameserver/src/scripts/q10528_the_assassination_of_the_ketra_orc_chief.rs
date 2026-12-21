//! The Assassination of the Ketra Orc Chief (10528) — port of
//! `dist/game/data/scripts/quests/Q10528_TheAssassinationOfTheKetraOrcChief/`:
//! after 10527, Lugonnes sends an Ertheia mage of 76–80 after Chief Brakki,
//! who calls Belos, Sakum's clone, to avenge him as he falls. F176: the
//! start button checks nothing; the port checks race, class group, level
//! and 10527.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10528_TheAssassinationOfTheKetraOrcChief";

const LUGONNES: i32 = 33852;
const CHIEF_BRAKKI: i32 = 27501;
const BELOS: i32 = 27513;
const COME_BELOS_PROTECT_ME: i32 = 1802370;
const MIN_LEVEL: i32 = 76;
const MAX_LEVEL: i32 = 80;
const ERTHEIA: i32 = 6;
const CLASS_GROUP: &str = "MAGE_GROUP";
// The refusals: not Ertheia; not of the class group; level or 10527.
const NOT_ERTHEIA: &str = "33852-00.html";
const WRONG_CLASS: &str = "33852-00a.htm";
const NOT_YET: &str = "33852-00a.htm";

pub struct Q10528TheAssassinationOfTheKetraOrcChief;

impl QuestScript for Q10528TheAssassinationOfTheKetraOrcChief {
    fn id(&self) -> i32 {
        10528
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10528_TheAssassinationOfTheKetraOrcChief"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LUGONNES]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LUGONNES]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[CHIEF_BRAKKI]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let page = if ctx.player_race() != ERTHEIA {
            NOT_ERTHEIA
        } else if !ctx.is_in_category(CLASS_GROUP) {
            WRONG_CLASS
        } else if ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "").is_some()
            || !ctx.other_quest_completed(
                super::q10527_the_assassination_of_the_ketra_orc_commander::QUEST_NAME,
            )
        {
            NOT_YET
        } else {
            return None;
        };
        Some(page.to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33852-02.htm" | "33852-03.htm" => {}
            "33852-04.htm" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
            }
            "33852-07.html" if ctx.is_started() && ctx.is_cond(2) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.add_exp_and_sp(351479151, 1839);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            Some("33852-01.htm")
        } else if ctx.is_started() {
            match ctx.cond() {
                1 => Some("33852-05.html"),
                2 => Some("33852-06.html"),
                _ => None,
            }
        } else {
            return Some(ctx.already_completed_html());
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return;
        }
        let (chief, player) = (ctx.npc, ctx.player);
        ctx.npc_say_of(chief, COME_BELOS_PROTECT_ME);
        if let Some(at) = ctx.npc_location(chief)
            && let Some(belos) = ctx.add_spawn(BELOS, at, false, 120_000, 0)
        {
            ctx.npc_attack_player_desire(belos, player);
        }
        ctx.set_cond(2, true);
    }
}
