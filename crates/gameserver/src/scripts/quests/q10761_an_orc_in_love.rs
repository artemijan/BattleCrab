use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{MinLevel, Race},
    Press::{Accept, Show, ShowAndDo},
    StartRule,
    Step::{ExpSp, Finish, StoryReward},
    TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use crate::scripts::quests::q10751_winds_of_fate_encounters::ERTHEIA;
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10761_AnOrcInLove";

const VORBOS: i32 = 33966;
const MONSTERS: [i32; 9] = [
    20494, 20495, 20496, 20497, 20498, 20499, 20500, 20501, 20546,
];

const MIN_LEVEL: i32 = 30;
const KILL_COUNT_VAR: &str = "KillCount";
const KILL_TUREK_ORCS: (i32, bool) = (576_111, true);

const START: &[StartRule] = &[
    (Race(ERTHEIA), "33966-00.htm"),
    (MinLevel(MIN_LEVEL), "33966-00.htm"),
];

const BUTTONS: &[Button] = &[
    ("33966-02.htm", Show),
    ("33966-03.htm", Show),
    ("33966-04.htm", Show),
    ("33966-05.htm", Accept),
    (
        "33966-08.html",
        ShowAndDo(2, &[StoryReward, ExpSp(706_841, 85), Finish]),
    ),
];

const TALK: &[TalkPage] = &[
    (ANY, Created, "33966-01.htm"),
    (ANY, At(1), "33966-06.html"),
    (ANY, Started, "33966-07.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10761AnOrcInLove;

impl QuestScript for Q10761AnOrcInLove {
    fn id(&self) -> i32 {
        10761
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10761_AnOrcInLove"
    }
    fn start_npcs(&self) -> &[i32] {
        &[VORBOS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[VORBOS]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    /// The reward page shows even when its cond is not met.
    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_cond(1) {
            return;
        }
        ctx.play_sound(quest_sounds::ITEMGET);
        kills::count_silently(ctx, KILL_COUNT_VAR, 30, 2);
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log_begun(ctx, 1, KILL_TUREK_ORCS, KILL_COUNT_VAR)
    }
}
