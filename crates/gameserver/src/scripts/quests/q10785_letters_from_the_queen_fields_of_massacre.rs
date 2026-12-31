use crate::scripts::letters_from_the_queen::{Answers, QueenLetter};
use crate::scripts::quests::letter_quest::{Letter, Mark};

pub const QUEST_NAME: &str = "Q10785_LettersFromTheQueenFieldsOfMassacre";

const ORVEN: i32 = 30857;
const SHUVANN: i32 = 33867;
const SOE_ADEN: i32 = 39578;
const SOE_FIELDS_OF_MASSACRE: i32 = 39579;

const GROW_STRONGER_UNTIL_NAVARI_AT_LV_65: i32 = 1_802_675;

pub(in crate::scripts) const QUEST: QueenLetter = QueenLetter {
    name: QUEST_NAME,
    html_dir: "quests/Q10785_LettersFromTheQueenFieldsOfMassacre",
    letter: Letter {
        quest_id: 10785,
        start_soe: SOE_ADEN,
        teleport: (147_446, 22761, -1984),
        ertheia: true,
        start_sound: "Npcdialog1.serenia_quest_7",
        min_level: 61,
        max_level: 64,
        mark: Mark::Anyone,
    },
    npcs: [ORVEN, SHUVANN],
    scrolls: [SOE_ADEN, SOE_FIELDS_OF_MASSACRE],
    scroll_hint: None,
    reward_exp: 807_240,
    reward_sp: 193,
    farewell: GROW_STRONGER_UNTIL_NAVARI_AT_LV_65,
    answers: Answers::PagesOnly,
};
