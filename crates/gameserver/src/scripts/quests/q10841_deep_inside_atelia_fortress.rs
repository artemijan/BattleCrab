//! Deep Inside Atelia Fortress (10841) — port of
//! `dist/game/data/scripts/quests/Q10841_DeepInsideAteliaFortress/`: a piece
//! of Kelbim's armour, for Elikia and Kaysia, once, from 101. F176 on the
//! start button. F237: the last button paid at any step. Kelbim's
//! own fight is in `scripts/ai/bosses/kelbim.rs`.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::MinLevel,
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, Give},
    TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

const ELIKIA: i32 = 34057;
const KAYSIA: i32 = 34051;
const KELBIM: i32 = 26124;
const KELBIM_ARMOR_PIECE: i32 = 46144;
const SPIRIT_STONE_HAIR_ACCESSORY: i32 = 45937;
const SUPERIOR_GIANTS_CODEX: i32 = 46151;
const MIN_LEVEL: i32 = 101;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "34057-00.htm")];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("34057-02.htm", Show),
    ("34057-03.htm", Show),
    ("34057-04.htm", Show),
    ("34057-05.htm", Accept),
    (
        "34051-02.html",
        Do(
            2,
            &[
                Give(SPIRIT_STONE_HAIR_ACCESSORY, 1),
                Give(SUPERIOR_GIANTS_CODEX, 1),
                ExpSp(7_262_301_690, 17_429_400),
                Finish,
            ],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ELIKIA, Created, "34057-01.htm"),
    (ELIKIA, At(1), "34057-06.html"),
    (ELIKIA, At(2), "34057-07.html"),
    (KAYSIA, At(1), "34051-00.html"),
    (KAYSIA, At(2), "34051-01.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10841DeepInsideAteliaFortress;

impl QuestScript for Q10841DeepInsideAteliaFortress {
    fn id(&self) -> i32 {
        10841
    }

    fn name(&self) -> &'static str {
        "Q10841_DeepInsideAteliaFortress"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10841_DeepInsideAteliaFortress"
    }

    fn start_npcs(&self) -> &[i32] {
        &[ELIKIA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[ELIKIA, KAYSIA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[KELBIM]
    }

    fn quest_items(&self) -> &[i32] {
        &[KELBIM_ARMOR_PIECE]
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
            if !ctx.in_range_of_npc(player, range, true) {
                continue;
            }
            ctx.retarget(player);
            // Java: another piece (and the step sound) at every Kelbim kill
            // while the quest is on, not only at cond 1.
            if ctx.is_started() {
                ctx.give_items(KELBIM_ARMOR_PIECE, 1);
                ctx.set_cond(2, true);
            }
        }
    }
}
