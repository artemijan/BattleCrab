//! Divided Sakum, Poslof (10358) — port of
//! `dist/game/data/scripts/quests/Q10358_DividedSakumPoslof/`: Lef wants
//! twenty Zombie Warriors and twenty-three Veelan Bugbear Warriors, then
//! Poslof; Lef's Sakum Sketch goes to the Adventurers' Guildsman, who pays.
//!
//! F168: Java's kill handler sets cond 4 on any of the three monsters at
//! cond 3, and counts a Poslof as a Veelan at cond 1. Here only Poslof
//! finishes cond 3, and only the two hunts count at cond 1.

use crate::game_loop::quests::tables::{
    Button,
    Cond::{Finished, Levels},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, Give, SetCondQuietly},
    TalkPage, TalkSteps,
    When::{At, Between, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10358_DividedSakumPoslof";

// NPCs
const LEF: i32 = 33510;
const ADVENTURER_GUIDE: i32 = 31795;
const ZOMBIE_WARRIOR: i32 = 20458;
const VEELEAN: i32 = 20402; // Veelan Bugbear Warrior
const POSLOF: i32 = 27452;
// Items
const SAKUM_SKETCH: i32 = 17585;

const MIN_LEVEL: i32 = 33;
const MAX_LEVEL: i32 = 40;

/// Who may take the quest.
const START: &[StartRule] = &[
    (
        Finished(super::q10337_sakums_impact::QUEST_NAME),
        "33510-09.html",
    ),
    (Levels(MIN_LEVEL, MAX_LEVEL), "33510-09.html"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33510-02.htm", Show),
    ("31795-04.html", Show),
    ("33510-03.html", Accept),
    ("31795-05.html", Do(4, &[ExpSp(750000, 180), Finish])),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (LEF, Created, "33510-01.htm"),
    (LEF, At(1), "33510-04.html"),
    (LEF, At(2), "33510-05.html"),
    (LEF, At(3), "33510-06.html"),
    (LEF, At(4), "33510-07.html"),
    (LEF, Completed, "33510-08.html"),
    (ADVENTURER_GUIDE, Created, "31795-02.html"),
    (ADVENTURER_GUIDE, Between(1, 3), "31795-01.html"),
    (ADVENTURER_GUIDE, At(4), "31795-03.html"),
    (ADVENTURER_GUIDE, Completed, "31795-06.html"),
];

/// What else happens as a page of the talk is shown.
const TALK_STEPS: &[TalkSteps] = &[("33510-05.html", &[SetCondQuietly(3), Give(SAKUM_SKETCH, 1)])];

pub struct Q10358DividedSakumPoslof;

fn killed(npc: i32) -> String {
    format!("killed_{npc}")
}

impl QuestScript for Q10358DividedSakumPoslof {
    fn id(&self) -> i32 {
        10358
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10358_DividedSakumPoslof"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LEF]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LEF, ADVENTURER_GUIDE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[ZOMBIE_WARRIOR, VEELEAN, POSLOF]
    }
    fn quest_items(&self) -> &[i32] {
        &[SAKUM_SKETCH]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() {
            return;
        }
        if ctx.is_cond(1) && ctx.npc_id != POSLOF {
            let (slot, cap) = if ctx.npc_id == ZOMBIE_WARRIOR {
                (ZOMBIE_WARRIOR, 20)
            } else {
                (VEELEAN, 23)
            };
            let n = ctx.get_int(&killed(slot));
            if n < cap {
                ctx.set_var(&killed(slot), (n + 1).to_string());
                ctx.play_sound(quest_sounds::ITEMGET);
            }
            if ctx.get_int(&killed(ZOMBIE_WARRIOR)) == 20 && ctx.get_int(&killed(VEELEAN)) == 23 {
                ctx.set_cond(2, true);
            }
        } else if ctx.is_cond(3) && ctx.npc_id == POSLOF {
            ctx.set_var(&killed(POSLOF), "1");
            ctx.set_cond(4, false);
        }
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }
    fn talk_steps(&self) -> &[TalkSteps] {
        TALK_STEPS
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_started() {
            return Vec::new();
        }
        if ctx.is_cond(1) {
            return vec![
                (ZOMBIE_WARRIOR, false, ctx.get_int(&killed(ZOMBIE_WARRIOR))),
                (VEELEAN, false, ctx.get_int(&killed(VEELEAN))),
            ];
        }
        if ctx.is_cond(3) {
            return vec![(POSLOF, false, ctx.get_int(&killed(POSLOF)))];
        }
        Vec::new()
    }
}
