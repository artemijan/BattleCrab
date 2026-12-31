use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Press::Do,
    Step::{ExpSp, FinishRepeatable, Run},
    TalkPage,
    When::{At, Completed},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use crate::scripts::quest_kinds::tavern_tale;

const KANNA: i32 = 34173;
const SETTLEN: i32 = 34180;
const MONSTERS: [i32; 2] = [23686, 23687];
const ICE_CRYSTAL_SHARD: i32 = 46594;
const MOVIE_EPIC_FREYA_SLIDE: i32 = 112;

const TALK: &[TalkPage] = &[
    (ANY, At(5), "34180-01.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

const BUTTONS: &[Button] = &[(
    "34180-02.html",
    Do(
        5,
        &[
            Run(|ctx| tavern_tale::give_prize(ctx, 50)),
            ExpSp(6_362_541_900, 15_270_101),
            FinishRepeatable,
        ],
    ),
)];

pub struct Q00835PitiableMelisa;

impl QuestScript for Q00835PitiableMelisa {
    fn id(&self) -> i32 {
        835
    }

    fn name(&self) -> &'static str {
        "Q00835_PitiableMelisa"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00835_PitiableMelisa"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KANNA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[SETTLEN]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn creature_see_npcs(&self) -> &[i32] {
        &[KANNA]
    }

    fn quest_items(&self) -> &[i32] {
        &[ICE_CRYSTAL_SHARD]
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::collect_each_near(ctx, 2, (ICE_CRYSTAL_SHARD, 10, 1.0));
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, _creature: i32) {
        tavern_tale::begin(ctx, MOVIE_EPIC_FREYA_SLIDE);
    }
}
