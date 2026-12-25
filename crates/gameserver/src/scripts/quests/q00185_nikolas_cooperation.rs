//! Nikola's Cooperation (185) — port of `dist/game/data/scripts/quests/Q00185_NikolasCooperation/`, one of the
//! two choices at the end of Relic Exploration; see [`nikola_contract`].
//!
//! [`nikola_contract`]: crate::scripts::quests::nikola_contract

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::nikola_contract::{
    Contract, DESTROYED_DEVICE, MAESTRO_NIKOLA, RESEARCHER_LORAIN,
};

pub const QUEST_NAME: &str = "Q00185_NikolasCooperation";

const METALLOGRAPH: i32 = 10363;
const BROKEN_METAL_PIECES: i32 = 10364;
const NIKOLAS_MAP: i32 = 10365;

pub(in crate::scripts) const CONTRACT: Contract = Contract {
    name: QUEST_NAME,
    other: "Q00184_ArtOfPersuasion",
    metallograph: METALLOGRAPH,
    broken_metal_pieces: BROKEN_METAL_PIECES,
    nikolas_map: NIKOLAS_MAP,
};

pub struct Q00185NikolasCooperation;

impl QuestScript for Q00185NikolasCooperation {
    fn id(&self) -> i32 {
        185
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00185_NikolasCooperation"
    }
    fn start_npcs(&self) -> &[i32] {
        &[MAESTRO_NIKOLA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[MAESTRO_NIKOLA, RESEARCHER_LORAIN, DESTROYED_DEVICE]
    }
    fn quest_items(&self) -> &[i32] {
        &[METALLOGRAPH, BROKEN_METAL_PIECES, NIKOLAS_MAP]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        CONTRACT.on_event(ctx, event)
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        CONTRACT.on_talk(ctx)
    }
}
