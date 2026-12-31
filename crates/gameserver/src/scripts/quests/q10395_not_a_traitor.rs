//! Not a Traitor (10395) — port of
//! `dist/game/data/scripts/quests/Q10395_NotATraitor/`: Leo wants fifty Oel
//! Mahums (three kills in four count), and Kelios pays.

use crate::game_loop::quests::tables::{
    Button,
    Cond::{Finished, Levels, NotRace},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSpFrom, Finish, StoryReward},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10395_NotATraitor";

const LEO: i32 = 33863;
const KELIOS: i32 = 33862;
const MONSTERS: [i32; 4] = [
    20161, // Oel Mahum
    20575, // Oel Mahum Warrior
    20576, // Oel Mahum Shaman
    21261, // Ol Mahum Transcender
];

const MIN_LEVEL: i32 = 46;
const MAX_LEVEL: i32 = 52;
const ERTHEIA: i32 = 6;
const ELIMINATE_THE_OEL_MAHUM_MONSTERS: i32 = 539_511;

/// Who may take the quest.
const START: &[StartRule] = &[
    (NotRace(ERTHEIA), "33863-06.html"),
    (Levels(MIN_LEVEL, MAX_LEVEL), "33863-05.htm"),
    (
        Finished(super::q10394_mutual_benefit::QUEST_NAME),
        "33863-05.htm",
    ),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33863-02.htm", Show),
    ("33863-03.htm", Show),
    ("33863-04.htm", Accept),
    (
        "33862-03.html",
        Do(
            2,
            &[Finish, StoryReward, ExpSpFrom(MIN_LEVEL, 8_419_210, 907)],
        ),
    ),
];

pub struct Q10395NotATraitor;

impl QuestScript for Q10395NotATraitor {
    fn id(&self) -> i32 {
        10395
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10395_NotATraitor"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LEO]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LEO, KELIOS]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs() && ctx.is_started() && ctx.is_cond(1) && ctx.roll(100) < 75 {
            let killed = ctx.get_int("killedMonsters") + 1;
            ctx.set_var("killedMonsters", killed.to_string());
            ctx.play_sound(quest_sounds::ITEMGET);
            if killed == 50 {
                ctx.set_cond(2, true);
            }
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let leo = ctx.npc_id == LEO;
        let page = if ctx.is_created() {
            leo.then_some("33863-01.htm")
        } else if ctx.is_started() {
            match ctx.cond() {
                1 => Some(if leo { "33863-04.htm" } else { "33862-01.html" }),
                2 => Some(if leo { "33863-04.htm" } else { "33862-02.html" }),
                _ => None,
            }
        } else if leo {
            return Some(ctx.already_completed_html());
        } else {
            None
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log(
            ctx,
            1,
            (ELIMINATE_THE_OEL_MAHUM_MONSTERS, true),
            "killedMonsters",
        )
    }
}
