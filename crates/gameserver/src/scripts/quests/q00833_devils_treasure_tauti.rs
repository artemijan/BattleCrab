//! Devil's Treasure, Tauti (833) — port of
//! `dist/game/data/scripts/quests/Q00833_DevilsTreasureTauti/`: the story of
//! Tauti, lived again in the Mystic Tavern: it starts before Deton's eyes and
//! is paid by Settlen. The story itself (`StoryOfTauti`), which sets the steps
//! between the kills, is R17's. F237: the reward button paid at any step.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Press::Do,
    Step::{ExpSp, FinishRepeatable, Run},
    TalkPage,
    When::{At, Completed, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::tavern_tale;
use network::server_packets::quest_sounds;

const DETON: i32 = 34170;
const SETTLEN: i32 = 34180;
const FLAME_SCORPION: i32 = 23682;
const FLAME_GOLEM: i32 = 23680;
const FLAME_SCARAB: i32 = 23709;
const SEAL_TOMBSTONE: i32 = 19607;
const FLAME_FLOWER: i32 = 46554;
const MOVIE_EPIC_TAUTI_SLIDE: i32 = 114;

const OF_EACH: i32 = 5;

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, At(8), "34180-01.html"),
    (ANY, Started, "34180-03.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[(
    "34180-02.html",
    Do(
        8,
        &[
            Run(|ctx| tavern_tale::give_prize(ctx, 40)),
            ExpSp(6_362_541_900, 15_270_101),
            FinishRepeatable,
        ],
    ),
)];

pub struct Q00833DevilsTreasureTauti;

impl QuestScript for Q00833DevilsTreasureTauti {
    fn id(&self) -> i32 {
        833
    }

    fn name(&self) -> &'static str {
        "Q00833_DevilsTreasureTauti"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00833_DevilsTreasureTauti"
    }

    fn start_npcs(&self) -> &[i32] {
        &[DETON]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[SETTLEN]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[FLAME_SCORPION, FLAME_GOLEM, FLAME_SCARAB, SEAL_TOMBSTONE]
    }

    fn creature_see_npcs(&self) -> &[i32] {
        &[DETON]
    }

    fn quest_items(&self) -> &[i32] {
        &[FLAME_FLOWER]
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
            match ctx.npc_id {
                FLAME_GOLEM => {
                    if ctx.is_cond(3) {
                        ctx.set_cond(5, true);
                    }
                }
                SEAL_TOMBSTONE => {
                    if ctx.is_cond(5) {
                        ctx.set_cond(6, true);
                    }
                }
                monster => {
                    let (during, next) = if monster == FLAME_SCORPION {
                        (1, 2)
                    } else {
                        (4, 5)
                    };
                    if !ctx.is_cond(during) {
                        continue;
                    }
                    let counter = format!("killed_{monster}");
                    let killed = ctx.get_int(&counter) + 1;
                    ctx.set_var(&counter, killed.to_string());
                    // Round 22: every counted kill plays the item sound, the
                    // fifth as well (before the step's), as in Java.
                    ctx.play_sound(quest_sounds::ITEMGET);
                    if killed >= OF_EACH {
                        ctx.set_cond(next, true);
                    }
                    ctx.send_npc_log_list();
                }
            }
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(1) && !ctx.is_cond(4) {
            return Vec::new();
        }
        [FLAME_SCORPION, FLAME_SCARAB]
            .iter()
            .map(|&id| (id, false, ctx.get_int(&format!("killed_{id}"))))
            .collect()
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, _creature: i32) {
        tavern_tale::begin(ctx, MOVIE_EPIC_TAUTI_SLIDE);
    }
}
