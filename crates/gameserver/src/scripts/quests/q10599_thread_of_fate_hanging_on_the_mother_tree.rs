//! Thread Of Fate Hanging On The Mother Tree (10599) — port of
//! `dist/game/data/scripts/quests/Q10599_ThreadOfFateHangingOnTheMotherTree/`:
//! thirty of the giants under the Mother Tree and the thread of fate held by
//! their guardian, for Nerupa, once, from 103 with the Mother Tree Guardians'
//! highest trust after "The Mother Tree Revival Project" and "With All Your
//! Might". F176 on the start button. F237: it asked for faction level 10,
//! where that faction ends at 6.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{FactionLevel, Finished, MinLevel},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, Give, SetCond, Take},
    TalkPage,
    When::{At, Between, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use data::enums::Faction;
use network::server_packets::quest_sounds;

const NERUPA: i32 = 34412;
const BOSS: i32 = 26312;
const MONSTERS: [i32; 6] = [24118, 24120, 24122, 24124, 24126, 24128];
const THREAD_OF_FATE: i32 = 48367;
const IMMORTAL_SCROLL_CHAPTER: i32 = 26431;
const RUNE_STONE: i32 = 39738;
const HUNTERS_AMULET: i32 = 47739;
const MIN_LEVEL: i32 = 103;
const KILL_COUNT_VAR: &str = "KillCount";
const DEFEAT_REPEAT: (i32, bool) = (559_912, true);

/// The last level the faction has.
const TRUST: i32 = 6;
const NEEDED: i32 = 30;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34412-00.htm"),
    (
        FactionLevel(Faction::MotherTreeGuardians, TRUST),
        "34412-00.htm",
    ),
    (
        Finished("Q10852_TheMotherTreeRevivalProject"),
        "34412-00.htm",
    ),
    (Finished("Q10598_WithAllYourMight"), "34412-00.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("34412-02.htm", Show),
    ("34412-03.htm", Show),
    ("34412-06.html", Show),
    ("34412-04.htm", Accept),
    ("34412-07.html", Do(3, &[SetCond(4)])),
    (
        "34412-09.html",
        Do(
            5,
            &[
                ExpSp(108_766_499_040, 108_766_440),
                Take(THREAD_OF_FATE, -1),
                Give(IMMORTAL_SCROLL_CHAPTER, 1),
                Give(HUNTERS_AMULET, 1),
                Give(RUNE_STONE, 1),
                Finish,
            ],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "34412-01.htm"),
    (ANY, Between(1, 2), "34412-04.htm"),
    (ANY, At(3), "34412-05.html"),
    (ANY, At(4), "34412-07.html"),
    (ANY, At(5), "34412-08.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10599ThreadOfFateHangingOnTheMotherTree;

impl QuestScript for Q10599ThreadOfFateHangingOnTheMotherTree {
    fn id(&self) -> i32 {
        10599
    }

    fn name(&self) -> &'static str {
        "Q10599_ThreadOfFateHangingOnTheMotherTree"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10599_ThreadOfFateHangingOnTheMotherTree"
    }

    fn start_npcs(&self) -> &[i32] {
        &[NERUPA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[NERUPA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[24118, 24120, 24122, 24124, 24126, 24128, BOSS]
    }

    fn quest_items(&self) -> &[i32] {
        &[THREAD_OF_FATE]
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
        if ctx.is_cond(4) && ctx.npc_id == BOSS {
            ctx.set_cond(5, true);
            ctx.give_items(THREAD_OF_FATE, 1);
            return;
        }
        if ctx.is_cond(1) {
            ctx.set_cond(2, true);
        }
        if !ctx.is_cond(2) || !MONSTERS.contains(&ctx.npc_id) {
            return;
        }
        let killed = ctx.get_int(KILL_COUNT_VAR) + 1;
        ctx.set_var(KILL_COUNT_VAR, killed.to_string());
        if killed >= NEEDED {
            ctx.set_cond(3, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log_begun(ctx, 2, DEFEAT_REPEAT, KILL_COUNT_VAR)
    }
}
