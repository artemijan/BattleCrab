//! The fortress prisons (instance templates 22–42) — port of
//! `dist/game/data/scripts/instances/FortressDungeon/`: a party of the clan
//! that holds an independent fortress against three gangs of prisoners, once a
//! day for each fortress, for the marks quest 511 asks for.
//!
//! F260: the fortress' day was forgotten with every restart.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::ai::others::fortress_services::fort_id;
use crate::scripts::quest_kinds::residence_dungeon::ResidenceDungeon;
use commons::number::ToNumber;
use data::model::fort::{STATE_CONTRACTED, STATE_UNDECIDED};

const FIRST_TEMPLATE: i32 = 22;
const TEMPLATES: [i32; 21] = [
    22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42,
];
/// Shanty's first, in fortress order; they also answer for the rune castles
/// ([`crate::scripts::instances::pailaka_rune_castle`]).
pub(in crate::scripts) const WARDENS: [i32; 21] = [
    35666, 35698, 35735, 35767, 35804, 35835, 35867, 35904, 35936, 35974, 36011, 36043, 36081,
    36118, 36149, 36181, 36219, 36257, 36294, 36326, 36364,
];

const DUNGEON: ResidenceDungeon = ResidenceDungeon {
    templates: &TEMPLATES,
    gangs: [
        &[25572, 25575, 25578],
        &[25579, 25582, 25585, 25588],
        &[25589, 25592, 25593],
    ],
    gang_at: (53319, 245_814, -6576, 0),
    refused,
    quest: "Q00511_AwlUnderFoot",
    mark: 9797,
};

const KILL_NPCS: &[i32] = &[
    25572, 25575, 25578, 25579, 25582, 25585, 25588, 25589, 25592, 25593,
];

pub struct FortressDungeon;

/// `validateConditions`' first half: only an independent fortress opens its
/// prison.
pub(in crate::scripts) fn refused(ctx: &QuestCtx) -> Option<&'static str> {
    let Some(fort) = fort_id(ctx).and_then(|id| ctx.world.forts.get(&id)) else {
        return Some("noProperPledge.html");
    };
    match fort.state {
        STATE_UNDECIDED => Some("noContractYet.html"),
        STATE_CONTRACTED => Some("noCastleContract.html"),
        _ => None,
    }
}

impl QuestScript for FortressDungeon {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "FortressDungeon"
    }
    fn html_dir(&self) -> &'static str {
        "instances/FortressDungeon"
    }
    fn instance_templates(&self) -> &[i32] {
        &TEMPLATES
    }
    fn start_npcs(&self) -> &[i32] {
        &WARDENS
    }
    fn talk_npcs(&self) -> &[i32] {
        &WARDENS
    }
    fn kill_npcs(&self) -> &[i32] {
        KILL_NPCS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let at = WARDENS.iter().position(|&id| id == ctx.npc_id)?;
        DUNGEON.on_talk(ctx, FIRST_TEMPLATE + at.to_i32())
    }

    /// `spawnTask`, named by its instance, whose status is the gangs beaten.
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        DUNGEON.on_timer_event(ctx, event);
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        DUNGEON.on_kill(ctx);
    }
}
