//! Disappeared Sakum (10333) — port of
//! `dist/game/data/scripts/quests/Q10333_DisappearedSakum/`: Bathis sends the
//! player to Vent at Windmill Hill, who wants seven Lizardmen, five Vaku Orcs
//! and five badges off the spiders; Schunain pays.

use crate::game_loop::quests::tables::{
    ANY, Button,
    Cond::{Levels, NotRace},
    Press::{AcceptWith, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, SetCond, SetCondQuietly},
    TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10333_DisappearedSakum";

// NPCs
const BATHIS: i32 = 30332;
const VENT: i32 = 33176;
const SCHUNAIN: i32 = 33508;
const LIZARDMEN: i32 = 20030;
const VAKU_ORC: i32 = 20017;
const SPIDERS: [i32; 3] = [
    23094, // Poisonous Spider
    23021, // Giant Venomous Spider
    23095, // Archnid Predator
];
// Items
const BADGE: i32 = 17583;

const MIN_LEVEL: i32 = 18;
const MAX_LEVEL: i32 = 40;
const ERTHEIA: i32 = 6;

/// Who may take the quest.
const START: &[StartRule] = &[
    (NotRace(ERTHEIA), "30332-09.html"),
    (Levels(MIN_LEVEL, MAX_LEVEL), "30332-10.html"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("30332-02.htm", Show),
    ("30332-03.htm", Show),
    ("30332-04.htm", Show),
    ("33176-02.html", Show),
    ("33508-02.html", Show),
    // arrow hack
    (
        "30332-05.html",
        AcceptWith(&[SetCondQuietly(2), SetCondQuietly(1)]),
    ),
    ("33176-03.html", Do(1, &[SetCond(2)])),
    ("33508-03.html", Do(3, &[ExpSp(180_000, 43), Finish])),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (BATHIS, Created, "30332-01.htm"),
    (BATHIS, Started, "30332-07.html"),
    (BATHIS, Completed, "30332-08.html"),
    (VENT, At(1), "33176-01.html"),
    (VENT, At(2), "33176-04.html"),
    (VENT, At(3), "33176-05.html"),
    (VENT, Completed, "33176-06.html"),
    (SCHUNAIN, At(3), "33508-01.html"),
    (ANY, Completed, "33508-04.html"),
];

pub struct Q10333DisappearedSakum;

fn killed(npc: i32) -> String {
    format!("killed_{npc}")
}

impl QuestScript for Q10333DisappearedSakum {
    fn id(&self) -> i32 {
        10333
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10333_DisappearedSakum"
    }
    fn start_npcs(&self) -> &[i32] {
        &[BATHIS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[BATHIS, VENT, SCHUNAIN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[LIZARDMEN, VAKU_ORC, SPIDERS[0], SPIDERS[1], SPIDERS[2]]
    }
    fn quest_items(&self) -> &[i32] {
        &[BADGE]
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
        let mut lizardmen = ctx.get_int(&killed(LIZARDMEN));
        let mut vaku = ctx.get_int(&killed(VAKU_ORC));
        match ctx.npc_id {
            LIZARDMEN => {
                if lizardmen < 7 {
                    lizardmen += 1;
                    ctx.set_var(&killed(LIZARDMEN), lizardmen.to_string());
                    ctx.play_sound(quest_sounds::ITEMGET);
                }
            }
            VAKU_ORC => {
                if vaku < 5 {
                    vaku += 1;
                    ctx.set_var(&killed(VAKU_ORC), vaku.to_string());
                    ctx.play_sound(quest_sounds::ITEMGET);
                }
            }
            _ => {
                if ctx.quest_items_count(BADGE) < 5 && ctx.roll(2) == 0 {
                    ctx.give_items(BADGE, 1);
                    ctx.play_sound(quest_sounds::ITEMGET);
                }
            }
        }
        if ctx.quest_items_count(BADGE) == 5 && lizardmen == 7 && vaku == 5 {
            ctx.set_cond(3, true);
        }
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log_counted(ctx, 2, "killed_", &[LIZARDMEN, VAKU_ORC])
    }
}
