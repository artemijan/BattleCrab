//! Sakum's Impact (10337) — port of
//! `dist/game/data/scripts/quests/Q10337_SakumsImpact/`: the Adventurers'
//! Guildsman sends the player to Silvan, who wants fifteen Skeleton Warriors,
//! twenty Ruin Imps and twenty-five bats; Lef pays.
//!
//! Java gives both start conditions an empty page, so a player who doesn't
//! qualify isn't offered the quest at all. The bat counter shows in the
//! quest log under id 27458, as Java writes it ("Somehow quest log react on
//! bad ID, maybe client bug").

use crate::game_loop::quests::tables::{
    ANY, Button,
    Cond::{Levels, NotRace},
    Press::{AcceptWith, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, SetCondQuietly},
    TalkPage,
    When::{At, Between, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10337_SakumsImpact";

// NPCs
const ADVENTURE_GUILDSMAN: i32 = 31795;
const SILVAN: i32 = 33178;
const LEF: i32 = 33510;
const SKELETON_WARRIOR: i32 = 23022;
const RUIN_IMP: i32 = 20506;
const RUIN_IMP_ELDER: i32 = 20507;
const RUIN_BAT: i32 = 23023;
const SCAVENGER_BAT: i32 = 20411;
/// The id Java's quest log shows the bat counter under.
const BAT_LOG_ID: i32 = 27458;

const MIN_LEVEL: i32 = 28;
const MAX_LEVEL: i32 = 40;
const ERTHEIA: i32 = 6;

/// The counters (by the id each is stored under) and their caps.
const COUNTERS: [(i32, i32); 3] = [(SKELETON_WARRIOR, 15), (RUIN_IMP, 20), (SCAVENGER_BAT, 25)];

/// Who may take the quest.
const START: &[StartRule] = &[(NotRace(ERTHEIA), ""), (Levels(MIN_LEVEL, MAX_LEVEL), "")];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("31795-02.htm", Show),
    ("33178-02.html", Show),
    // arrow hack
    (
        "31795-03.html",
        AcceptWith(&[SetCondQuietly(2), SetCondQuietly(1)]),
    ),
    ("33178-03.html", Do(1, &[SetCondQuietly(2)])),
    ("33510-04.html", Do(3, &[ExpSp(1000000, 156), Finish])),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ADVENTURE_GUILDSMAN, Created, "31795-01.htm"),
    (ADVENTURE_GUILDSMAN, Between(1, 3), "31795-04.html"),
    (ADVENTURE_GUILDSMAN, Completed, "31795-05.html"),
    (SILVAN, At(1), "33178-01.html"),
    (SILVAN, At(2), "33178-04.html"),
    (SILVAN, At(3), "33178-05.html"),
    (SILVAN, Completed, "33178-06.html"),
    (LEF, At(1), "33510-01.html"),
    (LEF, At(2), "33510-02.html"),
    (LEF, At(3), "33510-03.html"),
    (ANY, Completed, "33510-05.html"),
];

pub struct Q10337SakumsImpact;

fn killed(npc: i32) -> String {
    format!("killed_{npc}")
}

impl QuestScript for Q10337SakumsImpact {
    fn id(&self) -> i32 {
        10337
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10337_SakumsImpact"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ADVENTURE_GUILDSMAN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ADVENTURE_GUILDSMAN, SILVAN, LEF]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[
            SKELETON_WARRIOR,
            RUIN_IMP,
            RUIN_IMP_ELDER,
            SCAVENGER_BAT,
            RUIN_BAT,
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
        let slot = match ctx.npc_id {
            RUIN_IMP_ELDER => RUIN_IMP,
            RUIN_BAT => SCAVENGER_BAT,
            id => id,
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
            return vec![
                (
                    SKELETON_WARRIOR,
                    false,
                    ctx.get_int(&killed(SKELETON_WARRIOR)),
                ),
                (RUIN_IMP, false, ctx.get_int(&killed(RUIN_IMP))),
                (BAT_LOG_ID, false, ctx.get_int(&killed(SCAVENGER_BAT))),
            ];
        }
        Vec::new()
    }
}
