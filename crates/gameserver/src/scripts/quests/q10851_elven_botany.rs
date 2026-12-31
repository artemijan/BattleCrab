//! Elven Botany (10851) — port of
//! `dist/game/data/scripts/quests/Q10851_ElvenBotany/`: samples of two plants
//! of the Enchanted Valley, for Celestiel and Irene, once, from 102 for those
//! the Mother Tree Guardians trust. F176 on the start button. F237: the first
//! page was skipped, and Irene's button put back a finished hunt.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{FactionLevel, MinLevel},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, Give, NeedLevel, SetCond},
    TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use data::enums::Faction;
use network::server_packets::quest_sounds;

const CELESTIEL: i32 = 34234;
const IRENE: i32 = 34233;
const MIN_LEVEL: i32 = 102;
const FLOWER_BUD: i32 = 19600;
const APHERUS: i32 = 23581;
const APHERUS_SAMPLE: i32 = 47200;
const FLOWER_BUD_SAMPLE: i32 = 47201;
const BASIC_SUPPLY_BOX: i32 = 47178;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "guardian_follower_q10851_02.htm"),
    (
        FactionLevel(Faction::MotherTreeGuardians, 2),
        "guardian_follower_q10851_03.htm",
    ),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("guardian_follower_q10851_04.htm", Show),
    ("guardian_follower_q10851_05.htm", Show),
    ("guardian_follower_q10851_06.htm", Accept),
    ("guardian_leader_q10851_02.html", Do(1, &[SetCond(2)])),
    (
        "guardian_leader_q10851_05.html",
        Do(
            3,
            &[
                NeedLevel(MIN_LEVEL),
                Give(BASIC_SUPPLY_BOX, 1),
                ExpSp(44_442_855_900, 44_442_720),
                Finish,
            ],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (CELESTIEL, Created, "guardian_follower_q10851_01.htm"),
    (CELESTIEL, Started, "guardian_follower_q10851_07.html"),
    (IRENE, At(1), "guardian_leader_q10851_01.html"),
    (IRENE, At(2), "guardian_leader_q10851_03.html"),
    (IRENE, At(3), "guardian_leader_q10851_04.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10851ElvenBotany;

impl QuestScript for Q10851ElvenBotany {
    fn id(&self) -> i32 {
        10851
    }

    fn name(&self) -> &'static str {
        "Q10851_ElvenBotany"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10851_ElvenBotany"
    }

    fn start_npcs(&self) -> &[i32] {
        &[CELESTIEL]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[CELESTIEL, IRENE]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[FLOWER_BUD, APHERUS]
    }

    fn quest_items(&self) -> &[i32] {
        &[APHERUS_SAMPLE, FLOWER_BUD_SAMPLE]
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
        if !ctx.is_cond(2) {
            return;
        }
        let (sample, needed) = if ctx.npc_id == FLOWER_BUD {
            (FLOWER_BUD_SAMPLE, 50)
        } else {
            (APHERUS_SAMPLE, 150)
        };
        if ctx.quest_items_count(sample) < needed {
            ctx.give_items(sample, 1);
            ctx.play_sound(quest_sounds::ITEMGET);
        }
        if ctx.quest_items_count(FLOWER_BUD_SAMPLE) >= 50
            && ctx.quest_items_count(APHERUS_SAMPLE) >= 150
        {
            ctx.set_cond(3, true);
        }
    }
}
