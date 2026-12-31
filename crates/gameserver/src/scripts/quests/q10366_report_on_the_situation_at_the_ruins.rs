//! Report On The Situation At The Ruins (10366) — port of
//! `dist/game/data/scripts/quests/Q10366_ReportOnTheSituationAtTheRuins/`:
//! Sebion wants 40 husks of the ruins dead.

use crate::game_loop::quests::tables::{
    Button,
    Cond::{Finished, Levels},
    Press::{Accept, Show, ShowAndDo},
    StartRule,
    Step::{ExpSp, Finish},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10366_ReportOnTheSituationAtTheRuins";

const SEBION: i32 = 32978;
/// Critter, Avian, Rider, Eyesaroch.
const MONSTERS: [i32; 4] = [22993, 22994, 22995, 23122];

const MIN_LEVEL: i32 = 17;
const MAX_LEVEL: i32 = 25;
const KILL_COUNT_VAR: &str = "KillCount";
const DEFEAT_THE_HUSKS: (i32, bool) = (536606, true);

/// Who may take the quest.
const START: &[StartRule] = &[
    (Levels(MIN_LEVEL, MAX_LEVEL), "32978-08.html"),
    (
        Finished(super::q10365_for_the_searchdog_king::QUEST_NAME),
        "32978-08.html",
    ),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("32978-02.htm", Show),
    ("32978-02a.htm", Show),
    ("32978-03.htm", Accept),
    ("32978-06.html", ShowAndDo(2, &[ExpSp(114000, 15), Finish])),
];

pub struct Q10366ReportOnTheSituationAtTheRuins;

impl QuestScript for Q10366ReportOnTheSituationAtTheRuins {
    fn id(&self) -> i32 {
        10366
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10366_ReportOnTheSituationAtTheRuins"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SEBION]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SEBION]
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

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let html = if ctx.is_created() {
            "32978-01.htm"
        } else if ctx.is_completed() {
            "32978-07.html"
        } else if ctx.is_cond(1) {
            "32978-04.html"
        } else if ctx.is_cond(2) {
            "32978-05.html"
        } else {
            return None;
        };
        Some(html.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_cond(1) {
            return;
        }
        let kills = ctx.get_int(KILL_COUNT_VAR) + 1;
        ctx.set_var(KILL_COUNT_VAR, kills.to_string());
        if kills >= 40 {
            ctx.set_cond(2, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log_begun(ctx, 1, DEFEAT_THE_HUSKS, KILL_COUNT_VAR)
    }
}
