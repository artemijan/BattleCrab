//! `ai/others/Deton`: Archaeologist Deton's free teleports. Each of his three
//! posts (Field of Massacre, Plains of Glory, War-Torn Plains) shows the
//! page for its own field, whose buttons go to three spots in it. Talked to
//! anywhere else he opens nothing (Java's `super.onFirstTalk` is null).
//!
//! Java quirk kept: the events do not check where Deton stands, so any
//! Deton answers all nine destinations.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const DETON: i32 = 34143;
/// `Npc.INTERACTION_DISTANCE`.
const INTERACTION_DISTANCE: f64 = 250.0;

/// The nine `onEvent` destinations.
const DESTINATIONS: &[(&str, (i32, i32, i32))] = &[
    ("toMassacreSouth", (179446, -7811, -3528)),
    ("toMassacreNorth", (188337, -25395, -1472)),
    ("toMassacreWest", (163430, -10822, -3520)),
    ("toPlainsSouth", (131435, 24184, -3728)),
    ("toPlainsNorth", (139103, -575, -4240)),
    ("toPlainsWest", (132390, 12644, -4040)),
    ("toWartornSouth", (162516, 27401, -3712)),
    ("toWartornNorth", (164262, 1849, -3480)),
    ("toWartornWest", (153025, 10061, -3928)),
];

/// `onFirstTalk`'s posts: the spot `isInsideRadius2D(…, INTERACTION_DISTANCE)`
/// tests, and the page it opens.
const POSTS: &[((i32, i32), &str)] = &[
    ((183568, -16014), "34143-01.htm"), // Field of Massacre
    ((138736, 19622), "34143-02.htm"),  // Plains of Glory
    ((159860, 20769), "34143-03.htm"),  // War-Torn Plains
];

pub struct Deton;

impl QuestScript for Deton {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Deton"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/Deton"
    }
    fn start_npcs(&self) -> &[i32] {
        &[DETON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[DETON]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[DETON]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let (x, y, _, _) = ctx.npc_location(ctx.npc)?;
        POSTS
            .iter()
            .find(|((px, py), _)| {
                let (dx, dy) = (f64::from(x - px), f64::from(y - py));
                dx * dx + dy * dy <= INTERACTION_DISTANCE * INTERACTION_DISTANCE
            })
            .map(|(_, page)| page.to_string())
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let &(_, (x, y, z)) = DESTINATIONS.iter().find(|(name, _)| *name == event)?;
        if ctx.npc_id != DETON {
            return None;
        }
        ctx.teleport_to(x, y, z);
        None
    }
}
