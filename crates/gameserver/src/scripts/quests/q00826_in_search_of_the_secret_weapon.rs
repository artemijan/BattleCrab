//! In Search Of The Secret Weapon (826) — port of
//! `dist/game/data/scripts/quests/Q00826_InSearchOfTheSecretWeapon/`: Eight
//! certificates off the Ashen Shadow's commanders for Neti, daily, from 100.
//! F176 on the start button.

use crate::game_loop::quests::tables::{
    ANY, Button,
    Cond::MinLevel,
    Press::{Accept, Do, Show},
    StartRule,
    Step::{FinishDaily, GiveRated},
    TalkPage,
    When::{At, Created, DoneToday, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;

const NETI: i32 = 34095;
const COMMANDERS: [i32; 12] = [
    23653, 23654, 23655, 23656, 23657, 23658, 23659, 23660, 23661, 23662, 23663, 23664,
];
const ASHEN_CERTIFICATE: i32 = 46371;
const SHADOW_WEAPON_COUPON: i32 = 46376;
const MIN_LEVEL: i32 = 100;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "34095-00.htm")];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("34095-02.htm", Show),
    ("34095-03.htm", Show),
    ("34095-04.html", Accept),
    (
        "34095-07.html",
        Do(2, &[GiveRated(SHADOW_WEAPON_COUPON, 1), FinishDaily]),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, DoneToday, "34095-08.html"),
    (ANY, Created, "34095-01.htm"),
    (ANY, At(1), "34095-05.html"),
    (ANY, Started, "34095-06.html"),
];

pub struct Q00826InSearchOfTheSecretWeapon;

impl QuestScript for Q00826InSearchOfTheSecretWeapon {
    fn id(&self) -> i32 {
        826
    }

    fn name(&self) -> &'static str {
        "Q00826_InSearchOfTheSecretWeapon"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00826_InSearchOfTheSecretWeapon"
    }

    fn start_npcs(&self) -> &[i32] {
        &[NETI]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[NETI]
    }

    fn kill_npcs(&self) -> &[i32] {
        &COMMANDERS
    }

    fn quest_items(&self) -> &[i32] {
        &[ASHEN_CERTIFICATE]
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
        kills::collect_each_near(ctx, 1, (ASHEN_CERTIFICATE, 8, 1.0));
    }
}
