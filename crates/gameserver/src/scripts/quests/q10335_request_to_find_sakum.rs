//! Request to Find Sakum (10335) — port of
//! `dist/game/data/scripts/quests/Q10335_RequestToFindSakum/`: Bathis sends
//! the player to Kallesin in the Ruins of Agony, who wants ten Skeleton
//! Trackers, ten Skeleton Bowmen, fifteen Ruin Spartoi and fifteen Ruin
//! Zombies; Zenath pays.

use crate::game_loop::quests::tables::{
    ANY, Button,
    Cond::{Levels, NotRace},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, SetCondQuietly},
    TalkPage,
    When::{At, Between, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10335_RequestToFindSakum";

// NPCs
const BATHIS: i32 = 30332;
const KALLESIN: i32 = 33177;
const ZENATH: i32 = 33509;
const SKELETON_TRACKER: i32 = 20035;
const SKELETON_BOWMAN: i32 = 20051;
const RUIN_SPARTOI: i32 = 20054;
const RUIN_ZOMBIE: i32 = 20026;
const RUIN_ZOMBIE_LEADER: i32 = 20029;

const MIN_LEVEL: i32 = 23;
const MAX_LEVEL: i32 = 40;
const ERTHEIA: i32 = 6;

/// The counters and their caps; the Zombie Leader counts as a Ruin Zombie.
const COUNTERS: [(i32, i32); 4] = [
    (SKELETON_TRACKER, 10),
    (SKELETON_BOWMAN, 10),
    (RUIN_SPARTOI, 15),
    (RUIN_ZOMBIE, 15),
];

/// Who may take the quest.
const START: &[StartRule] = &[
    (NotRace(ERTHEIA), "30332-08.html"),
    (Levels(MIN_LEVEL, MAX_LEVEL), "30332-07.html"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("30332-02.htm", Show),
    ("33509-03.html", Show),
    ("30332-03.html", Accept),
    ("33177-02.html", Do(1, &[SetCondQuietly(2)])),
    ("33509-04.html", Do(3, &[ExpSp(350000, 84), Finish])),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (BATHIS, Created, "30332-01.htm"),
    (BATHIS, At(1), "30332-04.html"),
    (BATHIS, Started, "30332-05.html"),
    (BATHIS, Completed, "30332-06.html"),
    (KALLESIN, At(1), "33177-01.html"),
    (KALLESIN, At(2), "33177-03.html"),
    (KALLESIN, At(3), "33177-04.html"),
    (KALLESIN, Completed, "33177-05.html"),
    (ZENATH, Between(1, 2), "33509-01.html"),
    (ZENATH, At(3), "33509-02.html"),
    (ANY, Completed, "33509-05.html"),
];

pub struct Q10335RequestToFindSakum;

fn killed(npc: i32) -> String {
    format!("killed_{npc}")
}

impl QuestScript for Q10335RequestToFindSakum {
    fn id(&self) -> i32 {
        10335
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10335_RequestToFindSakum"
    }
    fn start_npcs(&self) -> &[i32] {
        &[BATHIS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[BATHIS, KALLESIN, ZENATH]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[
            SKELETON_TRACKER,
            SKELETON_BOWMAN,
            RUIN_SPARTOI,
            RUIN_ZOMBIE,
            RUIN_ZOMBIE_LEADER,
        ]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(2) {
            return;
        }
        let slot = if ctx.npc_id == RUIN_ZOMBIE_LEADER {
            RUIN_ZOMBIE
        } else {
            ctx.npc_id
        };
        if let Some(&(_, cap)) = COUNTERS.iter().find(|(id, _)| *id == slot) {
            let n = ctx.get_int(&killed(slot));
            if n < cap {
                ctx.set_var(&killed(slot), (n + 1).to_string());
                ctx.play_sound(quest_sounds::ITEMGET);
            }
        }
        if COUNTERS
            .iter()
            .all(|&(id, cap)| ctx.get_int(&killed(id)) == cap)
        {
            ctx.set_cond(3, true);
        }
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if ctx.is_started() && ctx.is_cond(2) {
            return COUNTERS
                .iter()
                .map(|&(id, _)| (id, false, ctx.get_int(&killed(id))))
                .collect();
        }
        Vec::new()
    }
}
