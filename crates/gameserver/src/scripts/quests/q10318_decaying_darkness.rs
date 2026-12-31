//! Decaying Darkness (10318) — port of
//! `dist/game/data/scripts/quests/Q10318_DecayingDarkness/`: Lydia wants
//! eight Curse Residues. One of the Orbis Temple's own, struck, now and then
//! gives way to its cursed self, which leaves them. F217.

use crate::game_loop::quests::tables::{
    ANY, Button,
    Cond::{Finished, MinLevel},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{AdenaExact, ExpSp, Finish},
    TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use crate::scripts::quests::q10317_orbis_witch::QUEST_NAME as ORBIS_WITCH;

pub const QUEST_NAME: &str = "Q10318_DecayingDarkness";

const LYDIA: i32 = 32892;
/// Victim, Guard, Thrower, Curator, Ancient Hero and Chief Curator; their
/// cursed selves follow in the same order from 18978.
const ORBIS: [i32; 6] = [22911, 22915, 22917, 22921, 22924, 22927];
const CURSED: [i32; 6] = [18978, 18979, 18980, 18981, 18982, 18983];
const CURSE_RESIDUE: i32 = 17733;
const RESIDUES_NEEDED: i64 = 8;
const MIN_LEVEL: i32 = 95;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "32892-09.html"),
    (Finished(ORBIS_WITCH), "32892-09.html"),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "32892-01.htm"),
    (ANY, At(1), "32892-06.html"),
    (ANY, Started, "32892-06a.html"),
    (ANY, Completed, "32892-08.html"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("32892-02.htm", Show),
    ("32892-03.htm", Show),
    ("32892-04.htm", Show),
    ("32892-05.htm", Accept),
    (
        "32892-07.html",
        Do(
            2,
            &[AdenaExact(5_427_900), ExpSp(79_260_650, 19_022), Finish],
        ),
    ),
];

pub struct Q10318DecayingDarkness;

impl QuestScript for Q10318DecayingDarkness {
    fn id(&self) -> i32 {
        10318
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10318_DecayingDarkness"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LYDIA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LYDIA]
    }
    fn attack_npcs(&self) -> &[i32] {
        &ORBIS
    }
    fn kill_npcs(&self) -> &[i32] {
        &CURSED
    }
    fn quest_items(&self) -> &[i32] {
        &[CURSE_RESIDUE]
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

    fn on_attack(&self, ctx: &mut QuestCtx) {
        if !ctx.is_cond(1) || ctx.roll(100) >= 5 {
            return;
        }
        let Some(kind) = ORBIS.iter().position(|&id| id == ctx.npc_id) else {
            return;
        };
        let Some((x, y, z, _)) = ctx.npc_location(ctx.npc) else {
            return;
        };
        if let Some(cursed) = ctx.add_spawn(CURSED[kind], (x, y, z, 0), false, 60_000, 0) {
            ctx.npc_attack_player_desire(cursed, ctx.player);
        }
        ctx.delete_npc();
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::collect_by_one(ctx, (1, 3), (CURSE_RESIDUE, RESIDUES_NEEDED, 0.7));
    }
}
