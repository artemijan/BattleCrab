use crate::game_loop::quests::tables::{
    Button,
    Cond::{Begun, Holds, MinLevel},
    Press::{AcceptHolding, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, Give, NeedLevel, Take, Tell},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::{kills, talk};

const ELIKIA: i32 = 31620;
const ELIKIA_CERTIFICATE: i32 = 45623;
const PROOF_OF_DISPOSAL: i32 = 45871;
const LIONEL_HUNTERS_LIST_PART_1: (i32, i64) = (45627, 1);
const MONSTERS: [i32; 51] = [
    23811, 23812, 23813, 23814, 23815, 23354, 23355, 23356, 23357, 23358, 23360, 23361, 23362,
    23363, 23364, 23365, 23366, 23367, 23368, 23369, 23370, 23372, 23373, 23384, 23385, 23386,
    23387, 23388, 23393, 23394, 23395, 23396, 23397, 23398, 23399, 19574, 23314, 23315, 23316,
    23317, 23318, 23319, 23320, 23321, 23322, 23323, 23324, 29291, 29292, 29296, 29297,
];
const MIN_LEVEL: i32 = 99;
const PROOF_OF_DISPOSAL_NEEDED: i64 = 8000;

const MAIN: &str = "Q10811_ExaltedOneWhoFacesTheLimit";

const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "31620-09.htm"),
    (Begun(MAIN), "31620-06.htm"),
    (Holds(LIONEL_HUNTERS_LIST_PART_1.0, 1), "noItem.html"),
];

const BUTTONS: &[Button] = &[
    ("31620-02.htm", Show),
    ("31620-03.htm", Show),
    ("31620-04.html", AcceptHolding(LIONEL_HUNTERS_LIST_PART_1.0)),
    (
        "31620-08.html",
        Do(
            2,
            &[
                NeedLevel(MIN_LEVEL),
                Take(PROOF_OF_DISPOSAL, -1),
                Give(ELIKIA_CERTIFICATE, 1),
                ExpSp(0, 498_204_432),
                Finish,
                Tell(MAIN, "SUBQUEST_FINISHED_NOTIFY"),
            ],
        ),
    ),
];

pub struct Q10812FacingSadness;

impl QuestScript for Q10812FacingSadness {
    fn id(&self) -> i32 {
        10812
    }

    fn name(&self) -> &'static str {
        "Q10812_FacingSadness"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10812_FacingSadness"
    }

    fn start_npcs(&self) -> &[i32] {
        &[ELIKIA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[ELIKIA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[PROOF_OF_DISPOSAL]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if let Some(page) = talk::offer_or_completed(ctx, "31620-01.htm") {
            return Some(page);
        }
        let all_proofs = ctx.quest_items_count(PROOF_OF_DISPOSAL) >= PROOF_OF_DISPOSAL_NEEDED;
        match ctx.cond() {
            1 => Some("31620-05.html".to_string()),
            2 if all_proofs => Some("31620-07.html".to_string()),
            _ => Some(ctx.no_quest_html()),
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::each_near_finds(ctx, 1, PROOF_OF_DISPOSAL, PROOF_OF_DISPOSAL_NEEDED);
    }
}
