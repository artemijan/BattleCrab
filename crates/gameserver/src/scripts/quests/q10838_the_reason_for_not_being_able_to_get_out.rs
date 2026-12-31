//! The Reason For Not Being Able To Get Out (10838) — port of
//! `dist/game/data/scripts/quests/Q10838_TheReasonForNotBeingAbleToGetOut/`: a
//! hundred and fifty of the Embryo and ten naturalizers of dark Atelia, for
//! Hurak's report, once, from 101 with the Blackbird seal in the bag. F176 on
//! the start button. F237: the last button paid at any step.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{Holds, MinLevel},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, Give, Tell},
    TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use network::server_packets::quest_sounds;

const HURAK: i32 = 34064;
const MONSTERS: [i32; 4] = [23506, 23505, 23507, 23508];
const BLACKBIRD_REPORT_HURAK: i32 = 46135;
const BLACKBIRD_SEAL: i32 = 46132;
const DARK_ATELIA_NATURALIZER: i32 = 46133;
const MIN_LEVEL: i32 = 101;
const KILL_COUNT_VAR: &str = "KillCount";
const DEFEAT_THE_EMBRYO: (i32, bool) = (583_811, true);

const NEEDED: i32 = 150;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34064-00.htm"),
    (Holds(BLACKBIRD_SEAL, 1), "34064-03.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("34064-02.htm", Show),
    ("34064-04.htm", Show),
    ("34064-05.htm", Accept),
    (
        "34064-08.html",
        Do(
            2,
            &[
                Give(BLACKBIRD_REPORT_HURAK, 1),
                ExpSp(9_683_068_920, 23_239_200),
                Finish,
                Tell("Q10836_DisappearedClanMember", "REPORT"),
            ],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "34064-01.htm"),
    (ANY, At(1), "34064-06.html"),
    (ANY, Started, "34064-07.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10838TheReasonForNotBeingAbleToGetOut;

impl QuestScript for Q10838TheReasonForNotBeingAbleToGetOut {
    fn id(&self) -> i32 {
        10838
    }

    fn name(&self) -> &'static str {
        "Q10838_TheReasonForNotBeingAbleToGetOut"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10838_TheReasonForNotBeingAbleToGetOut"
    }

    fn start_npcs(&self) -> &[i32] {
        &[HURAK]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[HURAK]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[DARK_ATELIA_NATURALIZER]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if !ctx.is_cond(1) {
            return;
        }
        let killed = ctx.get_int(KILL_COUNT_VAR) + 1;
        ctx.set_var(KILL_COUNT_VAR, killed.to_string());
        if killed >= NEEDED && ctx.quest_items_count(DARK_ATELIA_NATURALIZER) >= 10 {
            ctx.set_cond(2, true);
            return;
        }
        if ctx.quest_items_count(DARK_ATELIA_NATURALIZER) < 10 && ctx.roll(100) > 90 {
            ctx.give_items(DARK_ATELIA_NATURALIZER, 1);
        }
        ctx.play_sound(quest_sounds::ITEMGET);
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log_begun(ctx, 1, DEFEAT_THE_EMBRYO, KILL_COUNT_VAR)
    }
}
