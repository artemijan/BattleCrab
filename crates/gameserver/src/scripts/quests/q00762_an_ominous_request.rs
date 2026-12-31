use crate::game_loop::quests::tables::{
    ANY, Button,
    Cond::{Category, Levels, NotRace},
    DONE_FOR_TODAY,
    Press::{Accept, Do, Show},
    StartRule,
    Step::Run,
    TalkPage,
    When::{At, Created, DoneToday, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::mercenary_daily::{self, MIN_LEVEL};

pub const QUEST_NAME: &str = "Q00762_AnOminousRequest";

const MYSTERIOUS_WIZARD: i32 = 31522;
const MONSTERS: [i32; 38] = [
    21547, 21551, 21553, 21557, 21559, 21561, 21563, 21565, 21567, 21570, 21572, 21574, 21578,
    21580, 21581, 21583, 21587, 21590, 21593, 21596, 21599, 21549, 21555, 21560, 21562, 21564,
    21566, 21568, 21571, 21573, 21576, 21579, 21582, 21585, 21586, 21588, 21591, 21595,
];
const BONE: i32 = 36670;
const BLOOD: i32 = 36671;
const MAX_LEVEL: i32 = 70;
const ERTHEIA: i32 = 6;
const CLASS_GROUP: &str = "MAGE_GROUP";

const START: &[StartRule] = &[
    (NotRace(ERTHEIA), "31522-10.html"),
    (Levels(MIN_LEVEL, MAX_LEVEL), "31522-11.htm"),
    (Category(CLASS_GROUP), "31522-11.htm"),
];

const TALK: &[TalkPage] = &[
    (ANY, DoneToday, DONE_FOR_TODAY),
    (ANY, Created, "31522-01.htm"),
    (ANY, At(1), "31522-05.html"),
    (ANY, Started, "31522-06.html"),
];

const BUTTONS: &[Button] = &[
    ("31522-02.htm", Show),
    ("31522-03.htm", Show),
    ("31522-07.html", Show),
    ("31522-08.html", Show),
    ("31522-04.htm", Accept),
    (
        "31522-09.html",
        Do(2, &[Run(|ctx| mercenary_daily::pay(ctx, BLOOD))]),
    ),
];

pub struct Q00762AnOminousRequest;

impl QuestScript for Q00762AnOminousRequest {
    fn id(&self) -> i32 {
        762
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00762_AnOminousRequest"
    }
    fn start_npcs(&self) -> &[i32] {
        &[MYSTERIOUS_WIZARD]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[MYSTERIOUS_WIZARD]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[BONE, BLOOD]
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
        mercenary_daily::gather(ctx, BONE, BLOOD);
    }
}
