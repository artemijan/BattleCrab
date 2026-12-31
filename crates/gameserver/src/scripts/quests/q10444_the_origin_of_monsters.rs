//! The Origin Of Monsters (10444) — port of
//! `dist/game/data/scripts/quests/Q10444_TheOriginOfMonsters/`: two pieces of
//! Krogel for Quincy, from every kill the party makes near it, once, from 99
//! after "The Annihilated Plains - 2". F176 on the start button.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{Finished, MinLevel},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{Finish, Give},
    TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

const PARAJAN: i32 = 33842;
const QUINCY: i32 = 33838;
const KROGEL: i32 = 25927;
const BLOODY_ETERNEL_ENHANCEMENT_STONE: i32 = 35569;
const ELMORES_SUPPORT_BOX: i32 = 37020;
const CHUNK_OF_A_CROPSE: i32 = 36679;
const MIN_LEVEL: i32 = 99;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "33842-00.htm"),
    (Finished("Q10443_TheAnnihilatedPlains2"), "33842-00.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33842-02.htm", Show),
    ("33842-03.htm", Show),
    ("33842-04.htm", Accept),
    (
        "33838-02.html",
        Do(
            2,
            &[
                Finish,
                Give(BLOODY_ETERNEL_ENHANCEMENT_STONE, 1),
                Give(ELMORES_SUPPORT_BOX, 1),
            ],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (PARAJAN, Created, "33842-01.htm"),
    (PARAJAN, At(1), "33842-05.html"),
    (PARAJAN, At(2), "33842-06.html"),
    (QUINCY, At(2), "33838-01.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10444TheOriginOfMonsters;

impl QuestScript for Q10444TheOriginOfMonsters {
    fn id(&self) -> i32 {
        10444
    }

    fn name(&self) -> &'static str {
        "Q10444_TheOriginOfMonsters"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10444_TheOriginOfMonsters"
    }

    fn start_npcs(&self) -> &[i32] {
        &[PARAJAN]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[PARAJAN, QUINCY]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[KROGEL]
    }

    fn quest_items(&self) -> &[i32] {
        &[CHUNK_OF_A_CROPSE]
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
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, false) {
            if !ctx.check_if_in_range(player, range, false) {
                continue;
            }
            ctx.retarget(player);
            if !ctx.is_cond(1) {
                continue;
            }
            ctx.give_items(CHUNK_OF_A_CROPSE, 1);
            // Java plays the item sound for every one, and the step's on top
            // at the last.
            ctx.play_sound(quest_sounds::ITEMGET);
            if ctx.quest_items_count(CHUNK_OF_A_CROPSE) >= 2 {
                ctx.set_cond(2, true);
            }
        }
    }
}
