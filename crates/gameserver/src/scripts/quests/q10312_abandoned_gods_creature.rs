//! Abandoned God's Creature (10312) — port of
//! `dist/game/data/scripts/quests/Q10312_AbandonedGodsCreature/`: Horpina
//! wants Apherus dead before its chains give way. F216.

use crate::game_loop::quests::tables::{
    ANY,
    Cond::{Finished, MinLevel},
    StartRule, TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use crate::scripts::quests::q10310_twisted_creation_tree::QUEST_NAME as CREATION_TREE;

pub const QUEST_NAME: &str = "Q10312_AbandonedGodsCreature";

const HORPINA: i32 = 33031;
const APHERUS: i32 = 25775;
/// The Corroded Giant's Warsmith's Holder, Reorin's Mold, Arcsmith's Anvil
/// and Warsmith's Mold.
const GIANTS_MATERIALS: [(i32, i64); 4] = [(19305, 1), (19306, 1), (19307, 1), (19308, 1)];
const ENCHANT_ARMOR_R: i32 = 17527;
const POUCH: i32 = 34861;
const MIN_LEVEL: i32 = 90;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "33031-00.htm"),
    (Finished(CREATION_TREE), "33031-00.htm"),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "33031-01.htm"),
    (ANY, At(1), "33031-05.html"),
    (ANY, Started, "33031-07.html"),
    (ANY, Completed, "Complete.html"),
];

pub struct Q10312AbandonedGodsCreature;

impl QuestScript for Q10312AbandonedGodsCreature {
    fn id(&self) -> i32 {
        10312
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10312_AbandonedGodsCreature"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HORPINA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HORPINA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[APHERUS]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33031-02.htm" | "33031-03.htm" | "33031-06.html" => {}
            "33031-04.htm" => {
                ctx.accept_quest()?;
            }
            "gift1" | "gift2" | "gift3" if ctx.is_cond(2) => {
                let gift: &[(i32, i64)] = match event {
                    "gift1" => &GIANTS_MATERIALS,
                    "gift2" => &[(ENCHANT_ARMOR_R, 2)],
                    _ => &[(POUCH, 2)],
                };
                for &(item, count) in gift {
                    ctx.give_items(item, count);
                }
                ctx.add_exp_and_sp(46_847_289, 11_243);
                ctx.exit_quest(false, true);
                return Some("33031-08.html".to_string());
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    /// Java's `actionForEachPlayer` credits every party member wherever they
    /// stand (J, fixed): only those within `AltPartyRange` (3D) of Apherus,
    /// as in the other party quests.
    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::advance_party_near_npc(ctx, false);
    }
}
